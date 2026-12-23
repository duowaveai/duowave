//! «Управление экраном»'s hands in the app (docs/plans/touch.md, «Порт приложения»): what the gateway's touch module
//! cannot do by itself. «Запись экрана» is asked here — macOS knows the app, and Dexter's processes are its children,
//! so they see the screen by its right; Windows and Linux ask nothing of the app. While a work acts, the strip stays
//! folded into its line and lets every click through (strip.rs), a border lines the screen (border.rs), the guard holds
//! what cannot be undone (hands.rs), and Escape stops the work, also while it waits for the person's answer.
//! «Управление экраном»'s own key opens a thought said to «Управление экраном» on the computer's own voice channel
//! (`press_held_for`), as the talk key opens one said to the home (hotkey.rs). Typing and «Универсальный доступ» are
//! dictation's (dictation.rs).
//!
//! On Windows and Linux (docs/plans/touch-windows-linux.md) the app also says which program is in front, finds one by
//! its name and opens it (duowave-screen): a Mac's gateway asks macOS itself.

#[cfg(target_os = "macos")]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(not(target_os = "macos"))]
use duowave::computer::touch::front::App;
use duowave::computer::touch::port::{Acting, Border, TouchPort};
use duowave::talk::acts::ActBy;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::engine::Gateway;

/// The work that acts now, or asks: Escape calls its stop.
static ACTING: Mutex<Option<Acting>> = Mutex::new(None);
/// The work acts: the strip is folded.
static ACTS: AtomicBool = AtomicBool::new(false);
/// Escape is held for the work.
static HOLDS: AtomicBool = AtomicBool::new(false);
/// «Управление экраном»'s key as registered now, and why the last one asked for was not.
static KEY: Mutex<Option<String>> = Mutex::new(None);
static KEY_PROBLEM: Mutex<Option<&'static str>> = Mutex::new(None);
/// When the key went down: macOS repeats a held hot key's press, the hold is measured from the first (hotkey.rs).
static PRESSED_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// A key down longer than this without its release is taken as lost.
const HELD_AT_MOST: Duration = Duration::from_secs(120);
/// Escape stops a work when pressed twice within this (ScreenWave, docs/plans/screenwave-look.md, decision 8): one
/// press out of habit, to close a menu, does not.
const ESCAPE_TWICE: Duration = Duration::from_secs(1);
/// How often a work that holds Escape looks whether the guard's tap reads it: the tap comes up a moment after the work
/// begins, and a password field hides the keys from it.
#[cfg(target_os = "macos")]
const ESCAPE_LOOK: Duration = Duration::from_millis(100);
/// When Escape went down last while a work acted or asked.
static ESCAPED_AT: Mutex<Option<Instant>> = Mutex::new(None);

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct AppTouch(AppHandle);

impl AppTouch {
    pub fn new(app: AppHandle) -> Arc<AppTouch> {
        Arc::new(AppTouch(app))
    }
}

/// Whether a work acts now: the strip stays folded and takes no mouse (strip.rs).
pub fn acts() -> bool {
    ACTS.load(Ordering::SeqCst)
}

/// Whether a work acts or asks now: its island with «Стоп» shows whatever the island's setting says (strip.rs; fix 28
/// of docs/plans/continuous-talk-b9-fixes.md).
pub fn wants_island() -> bool {
    locked(&ACTING).is_some()
}

/// Whether the hot key lets Escape go now, so the work's own reaches the program (hands.rs). On a Mac the guard's tap
/// reads it for the work and knows who pressed it; elsewhere only the work's own press lets it go, for its moment.
pub fn lets_escape_go() -> bool {
    #[cfg(target_os = "macos")]
    return locked(&ACTING).is_some() && crate::hands::reads_keys();
    #[cfg(not(target_os = "macos"))]
    return crate::hands::escape_passes();
}

/// The person's Escape went down: the second press within `ESCAPE_TWICE` stops the work that acts or asks, the first only waits for
/// it. False — no work acts or asks, the Escape is the strip's or dictation's.
pub fn escape() -> bool {
    // A held work has no run, so nothing here: the person works with their own programs, and Escape is theirs (the
    // strip's open island folds by it).
    let Some(acting) = locked(&ACTING).clone() else {
        return false;
    };
    if twice(&mut locked(&ESCAPED_AT), Instant::now()) {
        (acting.stop)(ActBy::Escape);
    }
    true
}

/// Whether a press at `now` is the second within `ESCAPE_TWICE`; remembers it as the first otherwise.
fn twice(last: &mut Option<Instant>, now: Instant) -> bool {
    match last.take() {
        Some(at) if now.duration_since(at) <= ESCAPE_TWICE => true,
        _ => {
            *last = Some(now);
            false
        }
    }
}

impl TouchPort for AppTouch {
    fn screen_recording(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            core_graphics::access::ScreenCaptureAccess.preflight()
        }
        // Windows and X11 let every program see the screen, and Wayland asks the person at the work's first look.
        #[cfg(not(target_os = "macos"))]
        {
            true
        }
    }

    fn ask_screen_recording(&self) {
        #[cfg(target_os = "macos")]
        let _ = self.0.run_on_main_thread(|| {
            // macOS asks once; after that the gateway opens System Settings' pane (touch/port.rs).
            let _ = core_graphics::access::ScreenCaptureAccess.request();
        });
    }

    fn acting(&self, acting: Option<Acting>) {
        // Escape is held for the work while it acts or asks; a held work has none (work.rs, `keep_held`).
        let on = acting.is_some();
        // A question keeps Escape but opens the strip: it shows the question and takes the mouse (work.rs, `ask`).
        ACTS.store(acting.as_ref().is_some_and(|acting| acting.folds), Ordering::SeqCst);
        *locked(&ACTING) = acting;
        if HOLDS.swap(on, Ordering::SeqCst) == on {
            return;
        }
        let app = self.0.clone();
        let _ = self
            .0
            .run_on_main_thread(move || crate::hotkey::hold_escape(&app, crate::hotkey::TOUCH, on));
        #[cfg(target_os = "macos")]
        if on {
            watch_escape(self.0.clone());
        }
    }

    fn border(&self, border: Option<Border>) {
        let app = self.0.clone();
        let _ = self.0.run_on_main_thread(move || crate::border::show(&app, border));
    }

    fn press_keys(&self, keys: &str) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        return crate::hands::press_keys(keys);
        #[cfg(not(target_os = "macos"))]
        return crate::hands::press_keys(&self.0, keys);
    }

    fn scroll(&self, notches: i32) -> Result<(), String> {
        crate::hands::scroll(notches)
    }

    fn layer(&self, layer: Option<duowave::computer::touch::port::Layer>) {
        let app = self.0.clone();
        let _ = self.0.run_on_main_thread(move || {
            crate::strip::touch_status(&app, layer.as_ref());
            crate::layer::show(&app, layer);
        });
    }

    fn guard(&self, guard: Option<bool>) {
        crate::hands::guard(guard);
        #[cfg(target_os = "windows")]
        crate::layer::out_of_frames(&self.0, guard.is_some());
    }

    #[cfg(not(target_os = "macos"))]
    fn press(&self, press: &duowave::computer::touch::door::Asked) -> Result<(), String> {
        crate::hands::press(&self.0, press)
    }

    #[cfg(not(target_os = "macos"))]
    fn planned(&self, instructions: Vec<String>) {
        crate::hands::planned(instructions);
    }

    #[cfg(not(target_os = "macos"))]
    fn pressed(&self) {
        crate::hands::pressed(&self.0);
    }

    #[cfg(not(target_os = "macos"))]
    fn front(&self) -> Option<App> {
        duowave_screen::front().map(app_of)
    }

    #[cfg(not(target_os = "macos"))]
    fn find_app(&self, name: &str) -> Option<App> {
        duowave_screen::find(name).map(app_of)
    }

    #[cfg(not(target_os = "macos"))]
    fn open_app(&self, app: &App) -> Result<(), String> {
        let program = duowave_screen::Program {
            id: app.bundle.clone(),
            name: app.name.clone(),
        };
        duowave_screen::open(&program, duowave::utils::process::quiet_std)
    }

    #[cfg(not(target_os = "macos"))]
    fn focused(&self) -> Option<duowave::computer::touch::guard::Element> {
        crate::hands::focused()
    }

    fn dexter_acts(&self, acts: bool) {
        // A window opened since the work began is left out of the frames too.
        #[cfg(target_os = "windows")]
        if acts {
            crate::layer::out_of_frames(&self.0, true);
        }
        crate::layer::dexter_acts(acts);
    }

    fn step_aside(&self, aside: bool) {
        #[cfg(target_os = "macos")]
        {
            let app = self.0.clone();
            let _ = self.0.run_on_main_thread(move || {
                // The app hides as a whole (⌘H): the app the person used before comes in front, and its windows are
                // where they were when DuoWave shows again.
                let _ = if aside { app.hide() } else { app.show() };
            });
        }
        // Elsewhere an app does not hide as a whole: its window does, and the one behind it comes in front.
        #[cfg(not(target_os = "macos"))]
        {
            let app = self.0.clone();
            let _ = self.0.run_on_main_thread(move || {
                if !aside {
                    if ASIDE.swap(false, Ordering::SeqCst) {
                        crate::show_window(&app);
                    }
                } else if let Some(window) = app.get_webview_window(crate::WINDOW) {
                    if window.is_visible().unwrap_or(false) && window.hide().is_ok() {
                        ASIDE.store(true, Ordering::SeqCst);
                    }
                }
            });
        }
    }

    fn held(&self) -> Vec<duowave::computer::touch::guard::Held> {
        crate::hands::held()
    }

    fn pointer_moved(&self) -> bool {
        crate::hands::pointer_moved()
    }

    fn keys_held(&self, keys: &str) -> Option<duowave::computer::touch::guard::Held> {
        crate::hands::keys_held(keys)
    }

    #[cfg(not(target_os = "macos"))]
    fn wayland(&self) -> bool {
        duowave_screen::wayland()
    }

    fn watch_key(&self, key: Option<&str>) {
        // Taken on Wayland, a key would work in the few programs that still draw for X11, and only there.
        #[cfg(not(target_os = "macos"))]
        let key = key.filter(|_| !duowave_screen::wayland());
        let (app, key) = (self.0.clone(), key.map(str::to_string));
        let _ = self.0.run_on_main_thread(move || register(&app, key.as_deref()));
    }

    fn key_problem(&self) -> Option<&'static str> {
        *locked(&KEY_PROBLEM)
    }
}

/// DuoWave's window stepped aside for the try (`step_aside`), and comes back after it.
#[cfg(not(target_os = "macos"))]
static ASIDE: AtomicBool = AtomicBool::new(false);

#[cfg(not(target_os = "macos"))]
fn app_of(program: duowave_screen::Program) -> App {
    App {
        bundle: program.id,
        name: program.name,
    }
}

/// While the work holds Escape, passes it between the guard's tap and the hot key as the tap begins or stops reading
/// the keys. Ends with the work's hold; `hold_escape` settles the rest.
#[cfg(target_os = "macos")]
fn watch_escape(app: AppHandle) {
    static WATCH: AtomicUsize = AtomicUsize::new(0);
    let mine = WATCH.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let mut last = None;
        while HOLDS.load(Ordering::SeqCst) && WATCH.load(Ordering::SeqCst) == mine {
            let reads = lets_escape_go();
            if last.replace(reads) != Some(reads) {
                let on_main = app.clone();
                let _ = app.run_on_main_thread(move || crate::hotkey::settle_escape(&on_main));
            }
            std::thread::sleep(ESCAPE_LOOK);
        }
    });
}

/// Registers «Управление экраном»'s key, the old one goes; None — none is watched. On the main thread.
fn register(app: &AppHandle, key: Option<&str>) {
    let shortcuts = app.global_shortcut();
    let mut registered = locked(&KEY);
    if registered.as_deref() == key {
        return;
    }
    if let Some(old) = registered.take().and_then(|old| crate::hotkey::shortcut_of(&old)) {
        let _ = shortcuts.unregister(old);
    }
    let problem = match key.map(|key| (key, crate::hotkey::shortcut_of(key))) {
        None => None,
        Some((_, None)) => Some("unreadable"),
        Some((key, Some(shortcut))) => match shortcuts.register(shortcut) {
            Ok(()) => {
                *registered = Some(key.to_string());
                None
            }
            Err(error) => {
                app.state::<Arc<Gateway>>().note(&format!(
                    "Screen control (touch): the key «{key}» is not registered: {error}"
                ));
                Some("taken")
            }
        },
    };
    *locked(&KEY_PROBLEM) = problem;
}

/// The plugin's key is «Управление экраном»'s (hotkey.rs routes it here).
pub fn is_key(shortcut: &Shortcut) -> bool {
    let registered = locked(&KEY).clone();
    registered
        .as_deref()
        .and_then(crate::hotkey::shortcut_of)
        .is_some_and(|key| key.id() == shortcut.id())
}

/// «Управление экраном»'s key went down or up: a thought said to «Управление экраном» opens and ends on the computer's
/// voice channel — in either mode of the microphone, as the screen is this computer's.
pub fn key(app: &AppHandle, state: ShortcutState) {
    let Some(channel) = app
        .state::<Arc<Gateway>>()
        .app()
        .and_then(|core| core.pc.voice.get().cloned())
    else {
        return;
    };
    match state {
        ShortcutState::Pressed => {
            let now = Instant::now();
            {
                let mut pressed_at = locked(&PRESSED_AT);
                if pressed_at.is_some_and(|at| now.duration_since(at) < HELD_AT_MOST) {
                    return;
                }
                *pressed_at = Some(now);
            }
            channel.press_held_for(duowave::talk::touch::PART);
        }
        ShortcutState::Released => {
            let held = locked(&PRESSED_AT)
                .take()
                .map_or(0, |at| at.elapsed().as_millis() as u64);
            channel.release(held);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_stops_on_the_second_press_within_a_second() {
        let start = Instant::now();
        let mut last = None;
        assert!(!twice(&mut last, start), "one press waits");
        assert!(
            twice(&mut last, start + Duration::from_millis(600)),
            "the second within a second stops"
        );
        assert!(
            !twice(&mut last, start + Duration::from_millis(900)),
            "after a stop the count starts again"
        );
        assert!(
            !twice(&mut last, start + Duration::from_millis(2_500)),
            "too late: a first press again"
        );
        assert!(twice(&mut last, start + Duration::from_millis(3_000)));
    }
}
