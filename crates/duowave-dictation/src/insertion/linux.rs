//! Linux. On X11 the paste keys go to the active window through the XTest extension, Ctrl+Shift+V in a terminal (where
//! Ctrl+V means something to the program inside). The field is not read on Linux yet (that is AT-SPI, a later step),
//! so the text is pasted and kept in the clipboard in case the paste missed. Wayland lets no program press keys for
//! another: the text goes to the clipboard for the person to paste. The clipboard is arboard's: served from its own
//! thread on X11, through the data-control protocol on Wayland where the compositor has it.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Keycode, Window, KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
use x11rb::protocol::xtest::{self, ConnectionExt as _};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{classify, CHORD_HOLD};
use crate::field::{Field, Outcome};

/// The keysyms of the paste keys.
const CONTROL_L: u32 = 0xffe3;
const SHIFT_L: u32 = 0xffe1;
const LOWER_V: u32 = 0x76;
/// X11's input focus when the keys go to the window under the pointer.
const POINTER_ROOT: Window = 1;
/// A moment for the clipboard's new owner before the keys: arboard takes the selection on a connection of its own.
const OWNER_WAIT: Duration = Duration::from_millis(30);
/// Between typed characters: each goes on a spare key first, and the program must read it with that mapping.
const TYPING_PAUSE: Duration = Duration::from_millis(12);
/// How far up the window tree WM_CLASS is looked for, from a focused child window.
const CLASS_DEPTH: usize = 8;

/// The clipboard, kept for the program's life: on X11 its thread serves the text to the programs that paste it.
static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

/// The window that had the keys, and whether it is a terminal.
#[derive(Debug, Default)]
pub(super) struct Focus {
    window: Option<Window>,
    terminal: bool,
}

pub(super) fn focus() -> (Field, Focus) {
    if wayland() {
        return (Field::Unreadable, Focus::default());
    }
    let Some(x) = X::connect() else {
        return (Field::Unreadable, Focus::default());
    };
    match x.active() {
        Active::Window(window) => (Field::Unreadable, Focus { window: Some(window), terminal: x.terminal(window) }),
        Active::Unknown => (Field::Unreadable, Focus::default()),
        Active::Nothing => (Field::Nothing, Focus::default()),
    }
}

/// Another window is another field; the same window may still have another field focused: cannot tell.
pub(super) fn same(before: &Focus, now: &Focus) -> Option<bool> {
    match (before.window, now.window) {
        (Some(before), Some(now)) if before != now => Some(false),
        _ => None,
    }
}

pub(super) fn secure_input() -> bool {
    false
}

pub(super) fn trusted() -> bool {
    !wayland()
}

pub(super) fn keys_refused() -> Option<Outcome> {
    wayland().then_some(Outcome::PasteByHand)
}

pub(super) fn window_refuses(_focus: &Focus) -> Option<Outcome> {
    None
}

/// Whether this is a Wayland session (see `classify::wayland`).
fn wayland() -> bool {
    let session = std::env::var("XDG_SESSION_TYPE").ok();
    let display = std::env::var_os("WAYLAND_DISPLAY").is_some();
    classify::wayland(session.as_deref(), display, || {
        X::connect().is_some_and(|x| matches!(x.active(), Active::Window(_)))
    })
}

/// The text in the clipboard, to stay there, and the paste keys. The field cannot be read on Linux, so the text is
/// always kept, whatever `keep` says.
pub(super) fn paste(text: &str, focus: &Focus, _keep: bool) -> Outcome {
    if let Err(error) = copy(text) {
        tracing::warn!(target: "dictation", "the clipboard cannot be used: {error}");
        return Outcome::Failed;
    }
    match press_paste(focus.terminal) {
        Ok(()) => Outcome::InsertedKept,
        Err(error) => {
            tracing::warn!(target: "dictation", "the paste keys cannot be pressed: {error}");
            Outcome::NoPermission
        }
    }
}

pub(super) fn copy(text: &str) -> Result<(), String> {
    let mut slot = lock(&CLIPBOARD);
    if slot.is_none() {
        *slot = Some(arboard::Clipboard::new().map_err(|error| error.to_string())?);
    }
    let Some(clipboard) = slot.as_mut() else {
        return Err("no clipboard".to_owned());
    };
    let written = clipboard.set_text(text).map_err(|error| error.to_string());
    if written.is_err() {
        // It may have lost its connection: a new one next time.
        *slot = None;
    }
    written
}

/// Ctrl+V, or Ctrl+Shift+V in a terminal, by the key codes that carry those keysyms; the modifiers stay down a moment
/// after V and are let go even if a press failed.
fn press_paste(terminal: bool) -> Result<(), String> {
    let x = X::connect().ok_or("the X server cannot be reached")?;
    x.xtest()?;
    let mapping = x.mapping()?;
    let mut modifiers = vec![mapping.keycode(CONTROL_L).ok_or("no Control key")?];
    if terminal {
        modifiers.push(mapping.keycode(SHIFT_L).ok_or("no Shift key")?);
    }
    let v = mapping.keycode(LOWER_V).ok_or("no V key")?;
    x.sync()?;
    thread::sleep(OWNER_WAIT);
    let pressed = modifiers
        .iter()
        .try_for_each(|key| x.key(*key, true))
        .and_then(|()| x.key(v, true))
        .and_then(|()| x.key(v, false))
        .and_then(|()| x.flush());
    thread::sleep(CHORD_HOLD);
    let released = modifiers.iter().rev().try_for_each(|key| x.key(*key, false)).and_then(|()| x.sync());
    pressed.and(released)
}

/// Types the text on X11: each character goes on a spare key code in every group and level, whatever the layout, and
/// that key is pressed (as xdotool does for characters the layout lacks); the key is emptied again at the end.
pub(super) fn type_text(text: &str) -> Result<(), String> {
    if wayland() {
        return Err("Wayland lets no program type for another".to_owned());
    }
    let x = X::connect().ok_or("the X server cannot be reached")?;
    x.xtest()?;
    let mapping = x.mapping()?;
    let spare = classify::spare_keycode(mapping.first, mapping.per, &mapping.keysyms).ok_or("no spare key code")?;
    let per = mapping.per.max(1);
    let typed = text.replace("\r\n", "\n").chars().try_for_each(|character| {
        x.remap(spare, per, classify::keysym(character))?;
        x.key(spare, true)?;
        x.key(spare, false)?;
        x.sync()?;
        thread::sleep(TYPING_PAUSE);
        Ok::<(), String>(())
    });
    let emptied = x.remap(spare, per, 0).and_then(|()| x.sync());
    typed.and(emptied)
}

/// Who has the keys on X11.
enum Active {
    Window(Window),
    /// The keys go to the window under the pointer, or the X server did not answer.
    Unknown,
    /// No window has them.
    Nothing,
}

/// The keyboard mapping: `per` keysyms for each key code from `first`.
struct Mapping {
    first: Keycode,
    per: u8,
    keysyms: Vec<u32>,
}

impl Mapping {
    fn keycode(&self, keysym: u32) -> Option<Keycode> {
        classify::keycode(self.first, self.per, &self.keysyms, keysym)
    }
}

/// A connection to the X server (pure Rust, no Xlib).
struct X {
    connection: RustConnection,
    root: Window,
}

impl X {
    fn connect() -> Option<X> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        Some(X { connection, root })
    }

    /// The window manager's active window (_NET_ACTIVE_WINDOW), or the input focus.
    fn active(&self) -> Active {
        if let Some(window) = self.net_active().filter(|window| *window != x11rb::NONE) {
            return Active::Window(window);
        }
        match self.connection.get_input_focus().ok().and_then(|cookie| cookie.reply().ok()) {
            Some(focus) if focus.focus == x11rb::NONE || focus.focus == self.root => Active::Nothing,
            Some(focus) if focus.focus == POINTER_ROOT => Active::Unknown,
            Some(focus) => Active::Window(focus.focus),
            None => Active::Unknown,
        }
    }

    fn net_active(&self) -> Option<Window> {
        let atom = self.connection.intern_atom(true, b"_NET_ACTIVE_WINDOW").ok()?.reply().ok()?.atom;
        if atom == x11rb::NONE {
            return None;
        }
        let reply = self.connection.get_property(false, self.root, atom, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?;
        reply.value32().and_then(|mut windows| windows.next())
    }

    /// Whether the window, or the first window up its tree that has a class, is a terminal.
    fn terminal(&self, window: Window) -> bool {
        let mut window = window;
        for _ in 0..CLASS_DEPTH {
            if let Some(class) = self.class(window) {
                return classify::terminal(&class);
            }
            match self.connection.query_tree(window).ok().and_then(|cookie| cookie.reply().ok()) {
                Some(tree) if tree.parent != x11rb::NONE && tree.parent != tree.root => window = tree.parent,
                _ => return false,
            }
        }
        false
    }

    /// The window's WM_CLASS: its instance and class, each ending in a zero byte.
    fn class(&self, window: Window) -> Option<Vec<u8>> {
        let reply = self
            .connection
            .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()?
            .reply()
            .ok()?;
        (!reply.value.is_empty()).then_some(reply.value)
    }

    /// The XTest extension, which lets a program press keys.
    fn xtest(&self) -> Result<(), String> {
        match self.connection.extension_information(xtest::X11_EXTENSION_NAME) {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err("the X server has no XTest extension".to_owned()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn mapping(&self) -> Result<Mapping, String> {
        let setup = self.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let count = last.saturating_sub(first).saturating_add(1);
        let reply = self.connection.get_keyboard_mapping(first, count).map_err(text)?.reply().map_err(text)?;
        Ok(Mapping { first, per: reply.keysyms_per_keycode, keysyms: reply.keysyms })
    }

    fn key(&self, keycode: Keycode, down: bool) -> Result<(), String> {
        let kind = if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT };
        self.connection
            .xtest_fake_input(kind, keycode, x11rb::CURRENT_TIME, self.root, 0, 0, 0)
            .map_err(text)?
            .ignore_error();
        Ok(())
    }

    /// Puts one keysym on the key code in every group and level (0: nothing).
    fn remap(&self, keycode: Keycode, per: u8, keysym: u32) -> Result<(), String> {
        let keysyms = vec![keysym; usize::from(per)];
        self.connection.change_keyboard_mapping(1, keycode, per, &keysyms).map_err(text)?.ignore_error();
        Ok(())
    }

    fn flush(&self) -> Result<(), String> {
        self.connection.flush().map_err(text)
    }

    /// A round trip: everything sent before has been handled by the X server.
    fn sync(&self) -> Result<(), String> {
        self.connection.sync().map_err(text)
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
