//! The key «Сказать» from any program (docs/plans/audio-interface-3.md, «К4»): the key chosen in «Настройки» →
//! «Микрофон», kept in the gateway (`talk_key`), registered with the system here and again when it changes. Pressed
//! — the computer listens; let go after holding — the thought ends (a walkie-talkie); a short press is the call. A key
//! another program holds is told to the panel («занята»).
//!
//! Unless another one was chosen, the key on a Mac is the right ⌥ alone (the owner, 26.12). The system registers no
//! modifier alone, so it is watched as dictation's is (duowave-dictation), which needs Accessibility. While a lone key
//! is not heard yet ⌥Space stands in for it, so nobody is left without a key; once Accessibility is given, or dictation
//! is switched on with it, ⌥Space is let go (the owner, 28.12: it is dictation's usual key).
//!
//! In the mode «Микрофон», and on a Турбо of a station hub, the key goes to the gateway's voice channel: the computer
//! hears and speaks by itself. In the mode «Колонка» of a computer that is the hub — and wherever the channel is not —
//! it brings the window forward and calls the panel's own microphone, as the key does in the window (the page hears an
//! event; the panel needs no IPC for it).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use duowave::channel::KeyHeard;
use duowave::settings::definitions::{LONE_TALK_KEYS, SPARE_TALK_KEY};
use duowave_dictation::gesture::KeyInput;
use duowave_dictation::keyboard::{trusted, DictationKey, KeyError, KeyWatch};
use duowave_dictation::talk::{LoneKey, Talk, HOLD};

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::engine::Gateway;

/// When the key went down: the hold's length decides at its release.
static PRESSED_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// When a press last counted: one within `DEBOUNCE` of it is the same press (Handy's coordinator).
static COUNTED_AT: Mutex<Option<Instant>> = Mutex::new(None);
const DEBOUNCE: Duration = Duration::from_millis(30);
/// The key registered now, as the gateway names it.
static REGISTERED: Mutex<Option<String>> = Mutex::new(None);
/// The key registered now is ⌥Space standing in for a lone key, not one a person chose.
static STANDS_IN: AtomicBool = AtomicBool::new(false);
/// The modifier alone watched now, by its name.
static WATCHED: Mutex<Option<(String, KeyWatch)>> = Mutex::new(None);
/// Its presses.
static LONE: Mutex<Option<LoneKey>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The plugin with its handler: every registered key comes here.
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app: &AppHandle, shortcut: &Shortcut, event: ShortcutEvent| {
            // Escape while «Управление экраном» acts stops its work before anything else: the mouse is the person's
            // again (touch.rs).
            if crate::strip::is_escape(shortcut) && event.state() == ShortcutState::Pressed && crate::touch::escape() {
                return;
            }
            // Dictation's combination, and Escape while a dictation holds it (dictation.rs).
            if crate::dictation::shortcut(shortcut, event.state()) {
                return;
            }
            // The strip's Escape, registered only while its island is open (strip.rs).
            if crate::strip::is_escape(shortcut) {
                if event.state() == ShortcutState::Pressed {
                    crate::strip::escape(app);
                }
                return;
            }
            // «Управление экраном»'s own key, registered while it is on (touch.rs).
            if crate::touch::is_key(shortcut) {
                crate::touch::key(app, event.state());
                return;
            }
            match event.state() {
                ShortcutState::Pressed => pressed(app),
                ShortcutState::Released => released(app),
            }
        })
        .build()
}

/// Who holds Escape now: the strip's open island, a dictation by a combination, a work of «Управление экраном» that
/// acts. It is registered with the system while anyone holds it, so one letting go does not take it from the others.
/// Not while a work's own Escape has to reach the program (`touch::lets_escape_go`): a hot key does not say who pressed
/// it and would keep it (23.12). The work comes before the other holders in either case.
static ESCAPE_HOLDERS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Escape is registered with the system now.
static ESCAPE_REGISTERED: AtomicBool = AtomicBool::new(false);
pub const STRIP: u8 = 1;
pub const DICTATION: u8 = 2;
pub const TOUCH: u8 = 4;

/// Holds Escape for one of its holders, or lets it go. Called on the main thread.
pub fn hold_escape(app: &AppHandle, holder: u8, on: bool) {
    if on {
        ESCAPE_HOLDERS.fetch_or(holder, Ordering::SeqCst);
    } else {
        ESCAPE_HOLDERS.fetch_and(!holder, Ordering::SeqCst);
    }
    settle_escape(app);
}

/// Registers Escape or lets it go, by its holders and by whether a work's own has to pass now. Called on the main
/// thread.
pub fn settle_escape(app: &AppHandle) {
    let wanted = ESCAPE_HOLDERS.load(Ordering::SeqCst) != 0 && !crate::touch::lets_escape_go();
    if ESCAPE_REGISTERED.swap(wanted, Ordering::SeqCst) == wanted {
        return;
    }
    let shortcuts = app.global_shortcut();
    let escape = crate::strip::escape_key();
    let done = if wanted {
        shortcuts.register(escape)
    } else {
        // On X11 a key let go stays taken until the library speaks to the server the next time (global-hotkey 0.8.0
        // does not send what waits), and the second call does: it asks for the keyboard first.
        #[cfg(target_os = "linux")]
        let _ = shortcuts.unregister(escape);
        shortcuts.unregister(escape)
    };
    if let Err(error) = done {
        app.state::<Arc<Gateway>>().note(&format!("Escape: {error}"));
    }
}

/// The channel of the gateway running now, where the computer hears by itself: the mode «Микрофон», or a Турбо of a
/// station hub (`key_to_ear`).
fn channel(app: &AppHandle) -> Option<Arc<duowave::channel::VoiceChannel>> {
    let core = app.state::<Arc<Gateway>>().app()?;
    let channel = core.pc.voice.get()?.clone();
    duowave::computer::voice::key_to_ear(&core).then_some(channel)
}

/// A key down longer than this without its release is taken as lost: the next press is a new one.
const HELD_AT_MOST: Duration = Duration::from_secs(120);

fn pressed(app: &AppHandle) {
    let now = Instant::now();
    {
        let mut counted = COUNTED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if counted.is_some_and(|at| now.duration_since(at) < DEBOUNCE) {
            return;
        }
        *counted = Some(now);
    }
    {
        // macOS repeats a hot key's press while it is held (27.11, the trial of main: each repeat set the press's
        // time anew, so a hold of seconds came up as a tap). A press while the key is down is that repeat (Handy's
        // coordinator too): the hold is measured from the first one.
        let mut pressed_at = PRESSED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if pressed_at.is_some_and(|at| now.duration_since(at) < HELD_AT_MOST) {
            return;
        }
        *pressed_at = Some(now);
    }
    down(app);
}

/// The key is down: the computer listens.
fn down(app: &AppHandle) {
    match channel(app) {
        Some(channel) => channel.press_held(),
        None => panel_key(app, "press", 0),
    }
}

/// The key came up after `held` ms.
fn up(app: &AppHandle, held: u64) {
    match channel(app) {
        Some(channel) => channel.release(held),
        None => panel_key(app, "release", held),
    }
}

fn released(app: &AppHandle) {
    let held = PRESSED_AT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
        .map_or(0, |at| at.elapsed().as_millis() as u64);
    up(app, held);
}

/// A press of the modifier alone. What it means is done while its state is held, so a release never overtakes the
/// opening it ends.
fn lone_input(app: &AppHandle, input: KeyInput) {
    let mut lone = lock(&LONE);
    let lone = lone.get_or_insert_default();
    match lone.key(input, Instant::now()) {
        Some(Talk::Wait(press)) => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(HOLD).await;
                let mut lone = lock(&LONE);
                if lone.as_mut().and_then(|lone| lone.waited(press)).is_some() {
                    down(&app);
                }
            });
        }
        Some(Talk::Close(held)) => up(app, held.as_millis() as u64),
        Some(Talk::Tap(held)) => {
            down(app);
            up(app, held.as_millis() as u64);
        }
        Some(Talk::Drop) => match channel(app) {
            Some(channel) => channel.drop_held(),
            None => panel_key(app, "drop", 0),
        },
        Some(Talk::Open) | None => {}
    }
}

/// Watches the modifier alone `key`, or stops watching (none).
fn watch_lone(app: &AppHandle, key: Option<&str>) -> Result<(), KeyError> {
    let mut watched = lock(&WATCHED);
    if let (Some((now, _)), Some(key)) = (watched.as_ref(), key) {
        if now == key {
            return Ok(());
        }
    }
    *watched = None;
    let Some(key) = key else { return Ok(()) };
    let presses = app.clone();
    let watch = KeyWatch::start(DictationKey::parse(key)?, move |input| lone_input(&presses, input))?;
    *watched = Some((key.to_string(), watch));
    Ok(())
}

/// Without the computer's own ear: the window comes forward and the panel's key handler hears the key.
fn panel_key(app: &AppHandle, what: &'static str, held: u64) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if what == "press" {
            crate::show_window(&app);
        }
        if let Some(window) = app.get_webview_window(crate::WINDOW) {
            let script = format!(
                "window.dispatchEvent(new CustomEvent('duowave:talk-key', {{ detail: {{ what: '{what}', heldMs: {held} }} }}))"
            );
            let _ = window.eval(script);
        }
    });
}

/// The key as the gateway names it (`Alt+Space`), as the plugin reads it.
pub(crate) fn shortcut_of(key: &str) -> Option<Shortcut> {
    key.replace("Option", "Alt")
        .replace("Ctrl", "Control")
        .parse::<Shortcut>()
        .ok()
}

/// Keys as the rules write them (`alt+space`, `ctrl+page_up`; touch/guard.rs), as the plugin reads them.
#[cfg(any(not(target_os = "macos"), test))]
fn shortcut_of_rules(keys: &str) -> Option<Shortcut> {
    shortcut_of(&keys.replace("return", "enter").replace('_', ""))
}

/// Whether these keys, as the rules write them, are DuoWave's own on this computer: «Сказать», ScreenWave's or
/// Dictation's. The system gives them to DuoWave, whoever pressed them.
#[cfg(not(target_os = "macos"))]
pub fn is_own(keys: &str) -> bool {
    let Some(pressed) = shortcut_of_rules(keys) else {
        return false;
    };
    let talk = REGISTERED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    talk.as_deref()
        .and_then(shortcut_of)
        .is_some_and(|key| key.id() == pressed.id())
        || crate::touch::is_key(&pressed)
        || crate::dictation::is_key(&pressed)
}

/// Lets ⌥Space go when it only stands in for the talk key and `wanted` is that very combination. Called on the main
/// thread.
pub fn yield_spare(app: &AppHandle, wanted: &Shortcut) {
    let same = shortcut_of(SPARE_TALK_KEY).is_some_and(|spare| spare.id() == wanted.id());
    if !same || !STANDS_IN.swap(false, Ordering::SeqCst) {
        return;
    }
    unregister(app);
    if let Some(channel) = app
        .state::<Arc<Gateway>>()
        .app()
        .and_then(|core| core.pc.voice.get().cloned())
    {
        channel.set_key_heard(KeyHeard {
            spare: None,
            ..channel.key_heard()
        });
    }
}

/// Lets the registered combination go.
fn unregister(app: &AppHandle) {
    if let Some(old) = lock(&REGISTERED).take().and_then(|old| shortcut_of(&old)) {
        let _ = app.global_shortcut().unregister(old);
    }
}

/// Listens to the key; the old one goes. Called off the main thread; the answer comes through `told` from it.
fn listen(app: &AppHandle, key: String, told: impl FnOnce(KeyHeard) + Send + 'static) {
    let lone = LONE_TALK_KEYS.contains(&key.as_str());
    let watched = watch_lone(app, lone.then_some(key.as_str()));
    if let Err(error) = &watched {
        app.state::<Arc<Gateway>>()
            .note(&format!("the key «{key}» alone is not heard yet: {error}"));
    }
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if !lone {
            STANDS_IN.store(false, Ordering::SeqCst);
            let ok = register(&app, &key);
            return told(KeyHeard {
                taken: !ok,
                everywhere: ok,
                ..KeyHeard::default()
            });
        }
        let spare = (watched.is_err() && register(&app, SPARE_TALK_KEY)).then_some(SPARE_TALK_KEY);
        STANDS_IN.store(spare.is_some(), Ordering::SeqCst);
        if spare.is_none() {
            unregister(&app);
        }
        told(KeyHeard {
            taken: false,
            everywhere: watched.is_ok(),
            needs_access: matches!(watched, Err(KeyError::NoPermission)),
            spare,
        });
    });
}

/// Registers the key; the old one goes. False — another program holds it, or it does not read.
fn register(app: &AppHandle, key: &str) -> bool {
    let shortcuts = app.global_shortcut();
    let mut registered = REGISTERED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if registered.as_deref() == Some(key) {
        return true;
    }
    if let Some(old) = registered.take().and_then(|old| shortcut_of(&old)) {
        let _ = shortcuts.unregister(old);
    }
    let Some(shortcut) = shortcut_of(key) else { return false };
    match shortcuts.register(shortcut) {
        Ok(()) => {
            *registered = Some(key.to_string());
            true
        }
        Err(error) => {
            app.state::<Arc<Gateway>>()
                .note(&format!("the key «{key}» is not registered: {error}"));
            false
        }
    }
}

/// How often a key that waits for Accessibility looks whether it is given.
const ACCESS_EVERY: Duration = Duration::from_secs(1);

/// Follows the engine: the key it keeps is registered at every start and again when it changes.
pub fn follow(app: &AppHandle) {
    let app = app.clone();
    let generation = Arc::new(AtomicUsize::new(0));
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
            let Some(core) = core else { continue };
            // The key the gateway keeps; without the channel, the one its settings name.
            let Some(channel) = core.pc.voice.get().cloned() else {
                // A modifier alone would be heard by the panel's window too, and nobody could tell it so.
                let key = duowave::settings::definitions::talk_key(&core.settings);
                let key = if LONE_TALK_KEYS.contains(&key.as_str()) {
                    SPARE_TALK_KEY.to_string()
                } else {
                    key
                };
                listen(&app, key, |_| {});
                continue;
            };
            let mut keys = channel.key();
            let (app, generation) = (app.clone(), generation.clone());
            tauri::async_runtime::spawn(async move {
                loop {
                    let key = keys.borrow_and_update().clone();
                    let (listening, told) = (app.clone(), channel.clone());
                    let waits = LONE_TALK_KEYS.contains(&key.as_str()) && !trusted();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        listen(&listening, key, move |heard| told.set_key_heard(heard));
                    })
                    .await;
                    // A new key, or Accessibility given to the one that waits for it.
                    loop {
                        tokio::select! {
                            changed = keys.changed() => {
                                if changed.is_err() {
                                    return;
                                }
                                break;
                            }
                            () = tokio::time::sleep(ACCESS_EVERY), if waits => {
                                if trusted() {
                                    break;
                                }
                            }
                        }
                        if generation.load(Ordering::SeqCst) != mine {
                            return;
                        }
                    }
                    if generation.load(Ordering::SeqCst) != mine {
                        return;
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gateway_s_key_names_read_as_shortcuts() {
        for key in [
            "Alt+Space",
            "Control+Alt+K",
            "Option+Space",
            "Ctrl+Shift+1",
            "CommandOrControl+Shift+Space",
        ] {
            assert!(shortcut_of(key).is_some(), "{key}");
        }
        assert!(shortcut_of("Space+Alt+").is_none());
    }

    #[test]
    fn a_right_modifier_alone_is_read_by_the_watcher_and_not_by_the_plugin() {
        for key in LONE_TALK_KEYS {
            assert!(DictationKey::parse(key).is_ok(), "{key}");
            assert!(shortcut_of(key).is_none(), "{key}");
        }
        assert!(shortcut_of(SPARE_TALK_KEY).is_some());
    }

    #[test]
    fn the_rules_names_read_as_the_same_shortcuts() {
        for (rules, key) in [
            ("alt+space", "Alt+Space"),
            ("ctrl+shift+1", "Ctrl+Shift+1"),
            ("alt+shift+space", "Option+Shift+Space"),
            ("ctrl+alt+return", "Control+Alt+Enter"),
            ("ctrl+page_up", "Control+PageUp"),
            ("cmd+f13", "Super+F13"),
        ] {
            let read = shortcut_of_rules(rules).map(|shortcut| shortcut.id());
            assert!(read.is_some(), "{rules}");
            assert_eq!(read, shortcut_of(key).map(|shortcut| shortcut.id()), "{rules}");
        }
        assert!(
            shortcut_of_rules("alt").is_none(),
            "a modifier alone is no key of the plugin's"
        );
    }
}
