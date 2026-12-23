//! Desk widgets «на экране» (the 16.11 trial, brought back 20.12: docs/plans/floating-windows.md,
//! docs/plans/home-screen-widgets.md, variant А; the gateway's list is duowave::screen::floats).
//!
//! A desk widget the person put on the computer's desktop with «Установить на рабочий стол» lives in a window of its
//! own: no title bar, the widget in its desk frame on the system's glass, the window the box of the widget's size on
//! the desk (docs/plans/desk-widgets.md), on every desktop. It opens on the desktop under the windows, where DuoWave's own window leaves room. Its «···» or a right
//! click opens the system's menu (`menu`): «На рабочий стол (под окнами)» or «Поверх окон», «Закрепить» stops it from
//! being dragged, «Открыть в DuoWave» shows the main window, «Убрать с рабочего стола» takes it off (it stays
//! on DuoWave's desk).
//!
//! The list is this computer's: the app keeps it in `floats.json` beside desktop.json, with each widget's place on
//! each screen it stood on (spot.rs: the screen and the corner, so an external screen unplugged and plugged in again
//! gets its widgets back), and gives it back to the gateway at every start. The file is written whole or not at all. Each window is the panel's own page on this computer's gateway
//! (`/panel/?float=<widget>`, with `&via=<centre>` when the home's centre is a station or a server): the same origin as
//! the main window, so the same sign-in, and the widget read through the same pass. Its only rights on the app are to be
//! dragged and to fit its height (capabilities/floats.json).

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use duowave::screen::floats::{Float, FloatChange, Layer, MenuAsked};
use serde::{Deserialize, Serialize};
use tauri::menu::{CheckMenuItem, MenuBuilder, MenuItem};
use tauri::{AppHandle, LogicalSize, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};

use crate::engine::Gateway;
use crate::spot::{self, Screen, Spot};

pub(crate) const PREFIX: &str = "float-";
/// A widget's window at first when it has no size of the desk's, in points.
const WIDGET_SIZE: (f64, f64) = (340.0, 260.0);
/// From the screen's edges, in points.
const MARGIN: f64 = 24.0;
const SETTLE: Duration = Duration::from_secs(1);
/// How often the screens are looked at, to see one plugged in or out.
const WATCH: Duration = Duration::from_secs(2);
/// After the screens change, or after the app put a window somewhere, its moves are not the person's.
const NOT_THEIRS: Duration = Duration::from_secs(5);

/// What `floats.json` keeps: the widgets on the screen and where each window was left.
#[derive(Default, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    widgets: Vec<Float>,
    /// Each widget's spot on each screen it stood on: by `place_key`, then by the screen's key. (`places`, a place in
    /// the screens' common pixels before 20.12, is no longer read.)
    #[serde(default)]
    spots: HashMap<String, HashMap<String, Spot>>,
}

/// The screens as the watch saw them last (`spot::sign`); none before its first look.
static SEEN: Mutex<Option<String>> = Mutex::new(None);
/// When the watch saw the screens change.
static CHANGED: Mutex<Option<Instant>> = Mutex::new(None);
/// When the app last put each window somewhere itself, by the window's label.
static PLACED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
/// One writer of `floats.json` at a time: each reads it, changes its part and writes it whole.
static WRITING: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn lately(at: Option<Instant>) -> bool {
    at.is_some_and(|at| at.elapsed() < NOT_THEIRS)
}

/// The app is about to put this window somewhere: the move that follows is not the person's.
fn placed(label: &str) {
    lock(&PLACED)
        .get_or_insert_with(HashMap::new)
        .insert(label.to_string(), Instant::now());
}

fn placed_lately(label: &str) -> bool {
    lately(lock(&PLACED).as_ref().and_then(|placed| placed.get(label).copied()))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

fn label(id: &str) -> String {
    format!("{PREFIX}{id}")
}

/// A widget's place is kept by its home and key: the same widget of two homes stands in two places.
fn place_key(float: &Float) -> String {
    match &float.via {
        Some(via) => format!("{via}|{}", float.widget),
        None => float.widget.clone(),
    }
}

fn page(port: u16, float: &Float) -> Option<Url> {
    let mut url = Url::parse(&format!("http://127.0.0.1:{port}/panel/")).ok()?;
    {
        let mut query = url.query_pairs_mut();
        if let Some(via) = &float.via {
            query.append_pair("via", via);
        }
        query.append_pair("float", &float.widget);
    }
    Some(url)
}

/// The list the app kept, for the gateway at its start.
pub fn saved(app: &AppHandle) -> Vec<Float> {
    kept(app).widgets
}

/// The windows as the gateway's list says: a widget it lost goes back to the desk only, a new one opens, each stands
/// where its layer and pin say. `keep`: the list is the gateway's own and is written down; an empty list when the gateway
/// stops is not.
pub fn show(app: &AppHandle, floats: &[Float], port: u16, keep: bool) {
    if keep {
        write_widgets(app, floats);
    }
    let wanted: HashSet<String> = floats.iter().map(|float| label(&float.id)).collect();
    for (name, open) in app.webview_windows() {
        if name.starts_with(PREFIX) && !wanted.contains(&name) {
            note(app, &format!("a widget's window closed: {name}"));
            let _ = open.destroy();
        }
    }
    let spots = kept(app).spots;
    let screens = spot::screens(&app.available_monitors().unwrap_or_default());
    for (index, float) in floats.iter().enumerate() {
        let name = label(&float.id);
        if let Some(window) = app.get_webview_window(&name) {
            stand(&window, float);
            continue;
        }
        let Some(url) = page(port, float) else { continue };
        // Nothing under the widget: the window is the box of the widget's size on the desk, and the page keeps it so
        // when the size changes there (panel/src/float, docs/plans/desk-widgets.md).
        let (width, height) = box_of(float);
        let built = native::glass(frameless(app, &name, url))
            .always_on_top(float.layer == Layer::Top)
            .title(&float.title)
            .inner_size(width, height)
            .min_inner_size(width.min(200.0), height.min(60.0))
            .resizable(false)
            .build();
        let window = match built {
            Ok(window) => window,
            Err(error) => {
                note(app, &format!("a widget's window did not open: {error}"));
                continue;
            }
        };
        note(app, &format!("a widget's window opened: {name} {}", float.widget));
        stand_at(app, &window, float, index, &screens, &spots, true);
        stand(&window, float);
        let _ = window.show();
        remember(&window, place_key(float));
        let (closing, id) = (app.clone(), float.id.clone());
        window.on_window_event(move |event| {
            // Closed another way than its menu (Cmd+W): back onto the desk only, in the list too.
            if let WindowEvent::CloseRequested { .. } = event {
                if let Some(core) = closing.state::<Arc<Gateway>>().app() {
                    for float in core.screen.unpin(&id) {
                        core.screen
                            .note(duowave::course::HOUSEHOLD.to_string(), "off_screen", &float);
                    }
                }
            }
        });
    }
}

/// Puts the window at its spot on the newest of its screens there are. None there: a new window goes to a free place
/// on the screen of DuoWave's window; one that was open stays where the system left it, if a screen shows it.
fn stand_at(
    app: &AppHandle,
    window: &WebviewWindow,
    float: &Float,
    index: usize,
    screens: &[Screen],
    spots: &HashMap<String, HashMap<String, Spot>>,
    new: bool,
) {
    match spots
        .get(&place_key(float))
        .and_then(|spots| spot::pick(spots, screens))
    {
        Some((at, spot)) => {
            placed(window.label());
            if new {
                let (width, height) = box_of(float);
                let _ = window.set_size(LogicalSize::new(width, height));
            }
            spot::put(window, spot::top_left(&screens[at], &spot));
        }
        None => {
            let shown = spot::rect_of(window)
                .and_then(|rect| spot::screen_of(screens, rect))
                .is_some();
            if new || !shown {
                if let Some(at) = home_screen(app, screens) {
                    placed(window.label());
                    spot::put(window, free_place(app, window, &screens[at], index));
                }
            }
        }
    }
}

/// Looks at the screens every [`WATCH`]: one plugged in or out, each widget goes to its spot on the screens there are
/// now. Started once with the app.
pub fn watch_screens(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || loop {
        let sign = spot::sign(&spot::screens(&app.available_monitors().unwrap_or_default()));
        let changed = {
            let mut seen = lock(&SEEN);
            let changed = seen.as_ref().is_some_and(|seen| *seen != sign);
            *seen = Some(sign);
            changed
        };
        if changed {
            *lock(&CHANGED) = Some(Instant::now());
            note(&app, "the screens changed: the widgets go to their places");
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || settle(&handle));
        }
        std::thread::sleep(WATCH);
    });
}

fn settle(app: &AppHandle) {
    let Some(core) = app.state::<Arc<Gateway>>().app() else {
        return;
    };
    let spots = kept(app).spots;
    let screens = spot::screens(&app.available_monitors().unwrap_or_default());
    for (index, float) in core.screen.floats().iter().enumerate() {
        if let Some(window) = app.get_webview_window(&label(&float.id)) {
            stand_at(app, &window, float, index, &screens, &spots, false);
        }
    }
}

/// The system's menu of a widget on the screen, asked by its «···» or a right click (the gateway's `ask_menu`): where
/// it stands, whether it moves, the main window, off the screen. A check mark says what is on. Being the system's, it is
/// never cut by the widget's small window. Its words come from the gateway in the language of the panel that asked, so
/// the language packs reach this menu too.
pub fn menu(app: &AppHandle, asked: &MenuAsked) {
    let (id, words) = (asked.id.as_str(), &asked.words);
    let Some(core) = app.state::<Arc<Gateway>>().app() else {
        return;
    };
    let Some(float) = core.screen.floats().into_iter().find(|float| float.id == id) else {
        return;
    };
    let Some(window) = app.get_webview_window(&label(id)) else {
        return;
    };
    let item = |what: &str| format!("{PREFIX}{id}:{what}");
    let built = (|| -> tauri::Result<_> {
        let desktop = CheckMenuItem::with_id(
            app,
            item("desktop"),
            &words.on_desktop,
            true,
            float.layer == Layer::Desktop,
            None::<&str>,
        )?;
        let top = CheckMenuItem::with_id(
            app,
            item("top"),
            &words.over_windows,
            true,
            float.layer == Layer::Top,
            None::<&str>,
        )?;
        let still = CheckMenuItem::with_id(app, item("still"), &words.lock, true, float.locked, None::<&str>)?;
        let open = MenuItem::with_id(app, item("open"), &words.open, true, None::<&str>)?;
        let off = MenuItem::with_id(app, item("off"), &words.off, true, None::<&str>)?;
        MenuBuilder::new(app)
            .items(&[&desktop, &top])
            .separator()
            .item(&still)
            .separator()
            .items(&[&open, &off])
            .build()
    })();
    match built {
        Ok(menu) => {
            if let Err(error) = window.popup_menu(&menu) {
                note(app, &format!("a widget's menu did not open: {error}"));
            }
        }
        Err(error) => note(app, &format!("a widget's menu was not built: {error}")),
    }
}

/// The choices of `menu`, heard once for the app: every menu's choice comes here, the tray's too, whose ids go by.
pub fn listen(app: &AppHandle) {
    app.on_menu_event(|app, event| {
        let Some((id, what)) = event
            .id()
            .as_ref()
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.split_once(':'))
        else {
            return;
        };
        chosen(app, id, what);
    });
}

fn chosen(app: &AppHandle, id: &str, what: &str) {
    if what == "open" {
        crate::show_window(app);
        return;
    }
    let Some(core) = app.state::<Arc<Gateway>>().app() else {
        return;
    };
    let Some(float) = core.screen.floats().into_iter().find(|float| float.id == id) else {
        return;
    };
    let who = || duowave::course::HOUSEHOLD.to_string();
    let change = |change: FloatChange, what: &str| match core.screen.set_float(id, change) {
        Ok(changed) => core.screen.note(who(), what, &changed),
        Err(error) => note(app, &format!("a widget's menu choice was not taken: {error}")),
    };
    match what {
        "top" => change(
            FloatChange {
                layer: Some(Layer::Top),
                locked: None,
            },
            "layer",
        ),
        "desktop" => change(
            FloatChange {
                layer: Some(Layer::Desktop),
                locked: None,
            },
            "layer",
        ),
        "still" => change(
            FloatChange {
                layer: None,
                locked: Some(!float.locked),
            },
            "lock",
        ),
        "off" => {
            for gone in core.screen.unpin(id) {
                core.screen.note(who(), "off_screen", &gone);
            }
        }
        _ => {}
    }
}

/// Over the windows or on the desktop under them, pinned in place or free: set again at every change of the list.
fn stand(window: &WebviewWindow, float: &Float) {
    let on_desktop = float.layer == Layer::Desktop;
    // The «off» call first: on macOS each of the two sets the window's level, and turning one off puts the window back
    // to the normal level (tao), which undid «Поверх окон» when it came second.
    if on_desktop {
        let _ = window.set_always_on_top(false);
        let _ = window.set_always_on_bottom(true);
    } else {
        let _ = window.set_always_on_bottom(false);
        let _ = window.set_always_on_top(true);
    }
    let _ = window.set_visible_on_all_workspaces(true);
    // Its size is the desk's, never stretched by its edge.
    let _ = window.set_resizable(false);
    native::collect(window, on_desktop);
    // The page drags the window by the widget's head only while it may move (float/page.tsx); a page still loading
    // misses this and reads the list itself.
    let _ = window.eval(format!(
        "window.dispatchEvent(new CustomEvent('duowave:float', {{ detail: {{ locked: {} }} }}))",
        float.locked
    ));
}

/// A widget's window, in points: the box of its size on the desk (`Float::window_points`), or the old box for one put on
/// the screen before the desk's sizes.
fn box_of(float: &Float) -> (f64, f64) {
    float
        .window_points()
        .map_or(WIDGET_SIZE, |(width, height)| (f64::from(width), f64::from(height)))
}

/// A widget on the screen asked for a place of the panel («Играть»): the main window comes forward and goes there —
/// its address's `#/…` only, the panel follows it without reloading.
pub fn go(app: &AppHandle, place: &str) {
    crate::show_window(app);
    let Some(window) = app.get_webview_window(crate::WINDOW) else {
        return;
    };
    if let Ok(place) = serde_json::to_string(place) {
        let _ = window.eval(format!("location.hash = {place}"));
    }
}

/// What every such window is: no frame, see-through, on every desktop, not in the Dock's list of windows, not taking
/// the focus from what the person works in. Hidden until it stands where it should.
/// A widget's window never becomes the active one, as the system's own widgets: a click on it leaves the person's app in
/// front, and macOS draws no square «active window» backing behind the widget's round corners (the owner's hand check
/// 20.12). The first click still reaches the widget's buttons and its head (`accept_first_mouse`). A widget that needs
/// the keyboard is played in DuoWave's own window.
fn frameless<'a>(app: &'a AppHandle, name: &str, url: Url) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    WebviewWindowBuilder::new(app, name, WebviewUrl::External(url))
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .accept_first_mouse(true)
        .visible(false)
}

#[cfg(target_os = "macos")]
mod native {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use tauri::window::{Effect, EffectState, EffectsBuilder};
    use tauri::{AppHandle, WebviewWindow, WebviewWindowBuilder, Wry};

    /// The corner of a widget's frame (panel/src/ui/desk.css, `.widget`): the glass is cut to it.
    const CORNER: f64 = 22.0;

    /// The system's own glass under the widget: it blurs what is under the window, as the system's widgets do — the
    /// page's own blur has nothing under it in a see-through window. Liquid Glass on macOS 26 and later, the HUD material
    /// before; always active, not grey while another app is in front.
    pub fn glass<'a>(builder: WebviewWindowBuilder<'a, Wry, AppHandle>) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
        builder.effects(
            EffectsBuilder::new()
                .effects([Effect::LiquidGlassRegular, Effect::HudWindow])
                .state(EffectState::Active)
                .radius(CORNER)
                .build(),
        )
    }

    /// NSWindowCollectionBehavior: on every Space, left in place by Mission Control and «Show Desktop», not in the
    /// window cycle; over the windows also next to a full-screen app.
    const ALL_SPACES: usize = 1 << 0;
    const STATIONARY: usize = 1 << 4;
    const IGNORES_CYCLE: usize = 1 << 6;
    const FULL_SCREEN_AUXILIARY: usize = 1 << 8;

    pub fn collect(window: &WebviewWindow, on_desktop: bool) {
        let behavior = ALL_SPACES | STATIONARY | IGNORES_CYCLE | if on_desktop { 0 } else { FULL_SCREEN_AUXILIARY };
        let target = window.clone();
        let _ = window.run_on_main_thread(move || {
            let Ok(ns_window) = target.ns_window() else { return };
            if ns_window.is_null() {
                return;
            }
            // SAFETY: the widget's own NSWindow, alive while the Tauri window is; called on the main thread.
            unsafe {
                let ns_window = &*(ns_window as *const AnyObject);
                let _: () = msg_send![ns_window, setCollectionBehavior: behavior];
            }
        });
    }
}

#[cfg(not(target_os = "macos"))]
mod native {
    use tauri::{AppHandle, WebviewWindow, WebviewWindowBuilder, Wry};

    /// Windows and Linux: no glass yet (a system blur there fills the window's square, not the widget's rounded frame).
    pub fn glass<'a>(builder: WebviewWindowBuilder<'a, Wry, AppHandle>) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
        builder
    }

    /// Windows and Linux: «always on top / on bottom» and «on all workspaces» are all there is.
    pub fn collect(_window: &WebviewWindow, _on_desktop: bool) {}
}

/// The screen of DuoWave's window, where the person put the widget from; else the main screen.
fn home_screen(app: &AppHandle, screens: &[Screen]) -> Option<usize> {
    let main = app.get_webview_window(crate::WINDOW);
    if let Some(at) = main
        .as_ref()
        .and_then(spot::rect_of)
        .and_then(|rect| spot::screen_of(screens, rect))
    {
        return Some(at);
    }
    let primary = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| spot::screens(&[monitor]));
    primary
        .and_then(|primary| {
            primary
                .first()
                .and_then(|primary| screens.iter().position(|screen| screen == primary))
        })
        .or((!screens.is_empty()).then_some(0))
}

/// Where a new widget opens on `screen`: its right edge from the top, one under the other, then the left edge; the
/// first place that DuoWave's own window (when shown) and the other widgets leave free. None free: the top right, in
/// turn. In the system's unit (spot.rs).
fn free_place(app: &AppHandle, window: &WebviewWindow, screen: &Screen, index: usize) -> (f64, f64) {
    let unit = screen.unit;
    let (width, height) = spot::rect_of(window).map_or(
        (WIDGET_SIZE.0 * unit, WIDGET_SIZE.1 * unit),
        |(left, top, right, bottom)| ((right - left).max(1.0), (bottom - top).max(1.0)),
    );
    let margin = MARGIN * unit;
    let step = height + 12.0 * unit;
    let right = screen.left + screen.width - width - margin;
    let left = screen.left + margin;
    let top = screen.top + margin;
    let rows = (((screen.height - margin) / step).floor() as usize).clamp(1, 4);
    let mut taken: Vec<spot::Rect> = app
        .webview_windows()
        .into_iter()
        .filter(|(name, _)| name.starts_with(PREFIX) && name != window.label())
        .filter_map(|(_, other)| spot::rect_of(&other))
        .collect();
    if let Some(main) = app.get_webview_window(crate::WINDOW) {
        if main.is_visible().unwrap_or(false) && !main.is_minimized().unwrap_or(false) {
            taken.extend(spot::rect_of(&main));
        }
    }
    [right, left]
        .into_iter()
        .flat_map(|x| (0..rows).map(move |row| (x, top + row as f64 * step)))
        .find(|&(x, y)| {
            !taken
                .iter()
                .any(|&other| spot::overlap((x, y, x + width, y + height), other))
        })
        .unwrap_or((right, top + (index % rows) as f64 * step))
}

fn note(app: &AppHandle, line: &str) {
    app.state::<Arc<Gateway>>().note(line);
}

/// Beside desktop.json in the data folder: the list names widgets of this data's home, so a trial run on another
/// folder (DUOWAVE_DATA_DIR) keeps its own.
fn kept_file(app: &AppHandle) -> Option<PathBuf> {
    Some(app.state::<Arc<Gateway>>().paths().data.join("floats.json"))
}

fn kept(app: &AppHandle) -> Kept {
    kept_file(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write(app: &AppHandle, change: impl FnOnce(&mut Kept)) {
    let Some(path) = kept_file(app) else { return };
    let _one = lock(&WRITING);
    let mut all = kept(app);
    change(&mut all);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(&all) {
        if let Err(error) = write_whole(&path, &text) {
            note(app, &format!("floats.json was not written: {error}"));
        }
    }
}

/// Written whole or not at all: the text goes to a file beside it, onto the disk, and then takes the old one's name, so
/// a crash or a power cut midway leaves the old list, not half of the new one.
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let fresh = path.with_extension("json.new");
    let mut file = std::fs::File::create(&fresh)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&fresh, path)
}

fn write_widgets(app: &AppHandle, floats: &[Float]) {
    let floats = floats.to_vec();
    write(app, move |all| {
        // A widget taken off forgets its places: put on the screen again, it starts at a free place.
        let still: HashSet<String> = floats.iter().map(place_key).collect();
        all.spots.retain(|key, _| still.contains(key));
        all.widgets = floats;
    });
}

/// Writes the window's spot on its screen down a second after it stops moving or changing size: where the person left
/// it, as the newest of its spots. A move the app made (its start, a screen that came or went) or the system made (a
/// screen unplugged takes its windows to another) is not written, so the screen it came from keeps its spot. A width
/// changed with no move writes the spot of a screen it has one on; the page fitting the height writes nothing.
fn remember(window: &WebviewWindow, key: String) {
    let moves = Arc::new(AtomicU64::new(0));
    let moved = Arc::new(AtomicBool::new(false));
    let watched = window.clone();
    window.on_window_event(move |event| {
        let is_move = matches!(event, WindowEvent::Moved(_));
        if !is_move && !matches!(event, WindowEvent::Resized(_)) {
            return;
        }
        if is_move && !placed_lately(watched.label()) {
            moved.store(true, Ordering::SeqCst);
        }
        let this = moves.fetch_add(1, Ordering::SeqCst) + 1;
        let (moves, moved, window, key) = (moves.clone(), moved.clone(), watched.clone(), key.clone());
        std::thread::spawn(move || {
            std::thread::sleep(SETTLE);
            if moves.load(Ordering::SeqCst) != this || !window.is_visible().unwrap_or(false) {
                return;
            }
            let was_moved = moved.swap(false, Ordering::SeqCst);
            let screens = spot::screens(&window.available_monitors().unwrap_or_default());
            // The screens changed lately, or just now and the watch has not seen it yet.
            if lately(*lock(&CHANGED)) || lock(&SEEN).as_deref() != Some(spot::sign(&screens).as_str()) {
                return;
            }
            let Some(rect) = spot::rect_of(&window) else { return };
            let Some(at) = spot::screen_of(&screens, rect) else {
                return;
            };
            let screen = screens[at].clone();
            let spot = spot::spot_of(&screen, rect, now_ms());
            write(window.app_handle(), move |all| {
                let spots = all.spots.entry(key).or_default();
                let wider = spots
                    .get(&screen.key)
                    .is_some_and(|there| (there.width - spot.width).abs() >= 1.0);
                if was_moved || wider {
                    spots.insert(screen.key, spot);
                }
            });
        });
    });
}
