//! Linux. On X11 a program may ask where the windows are and whose, and press keys (XTest). Wayland tells a program
//! nothing of the others and lets none press keys for them: there the desktop's accessibility layer alone knows what is
//! in front and what has the keys (atspi.rs).

use std::os::unix::process::CommandExt as _;
use std::process::Stdio;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, Window, BUTTON_PRESS_EVENT,
    BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
};
use x11rb::protocol::xtest::{self, ConnectionExt as _};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::keys::{Chord, Key};
use crate::names::{pick, Entry, Shelf};
use crate::process::Seen;
use crate::{atspi, entries, in_program, Element, Program, Starter};

/// How far up or down the tree of windows one is looked for, and how deep in a window manager's frame.
const DEPTH: usize = 12;
const FRAME_DEPTH: usize = 3;
/// How long the modifiers stay down after the key: a program reads them with it.
const CHORD_HOLD: Duration = Duration::from_millis(30);
/// How long a started program's window is waited for, and how often it is looked for.
const WINDOW_WAIT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(150);
/// How long the window manager may take to put a window in front.
const FORWARD_WAIT: Duration = Duration::from_secs(1);
const FORWARD_POLL: Duration = Duration::from_millis(40);
/// X11's buttons that are the wheel: a notch up, a notch down.
const WHEEL: (u8, u8) = (4, 5);
/// More of a property than any title or list of windows takes, in words of four bytes.
const PROPERTY_WORDS: u32 = 4096;

static SHELF: Mutex<Shelf> = Mutex::new(Shelf::new(installed));

pub(crate) fn element_at(x: i32, y: i32, pressed: fn(&str) -> bool) -> Option<Element> {
    if wayland() {
        return None;
    }
    let screen = X::connect()?;
    let window = screen.at(x, y)?;
    let program = screen.program(window).map(|program| program.id);
    in_program(atspi::element_at(screen.place(window), (x, y), pressed), program)
}

pub(crate) fn focused(pressed: fn(&str) -> bool) -> Option<Element> {
    if wayland() {
        let (process, read) = atspi::focused_in_front(pressed)?;
        return in_program(read, of_process(process).map(|program| program.id));
    }
    let screen = X::connect()?;
    let window = screen.active()?;
    let program = screen.program(window).map(|program| program.id);
    in_program(atspi::focused(screen.place(window), pressed), program)
}

pub(crate) fn front() -> Option<Program> {
    if wayland() {
        return of_process(atspi::process_in_front()?);
    }
    let screen = X::connect()?;
    screen.program(screen.active()?)
}

pub(crate) fn front_id() -> Option<String> {
    front().map(|program| program.id)
}

pub(crate) fn find(name: &str) -> Option<Program> {
    shelf().get(|entries| pick(entries, name)).map(|entry| Program { name: entry.name().into(), id: entry.id })
}

pub(crate) fn open(program: &Program, starter: Starter) -> Result<(), String> {
    let screen = if wayland() { None } else { X::connect() };
    if screen.as_ref().is_some_and(|screen| screen.bring_forward(&program.id)) {
        return Ok(());
    }
    let entry = shelf().get(|entries| entries::by_id(entries, &program.id)).ok_or("no .desktop file of it")?;
    let before = front();
    start(&entry, starter)?;
    // On Wayland a started program comes forward by itself or not at all: nobody else may bring it.
    let until = Instant::now() + WINDOW_WAIT;
    while Instant::now() < until {
        thread::sleep(POLL);
        // Something else in front than before is likely the program too, under another name.
        if screen.as_ref().is_some_and(|screen| screen.bring_forward(&program.id)) || front() != before {
            break;
        }
    }
    Ok(())
}

/// The program of a process, where no window tells of it.
fn of_process(process: u32) -> Option<Program> {
    if process == std::process::id() {
        return Some(Program::own());
    }
    Seen::read(process).program(shelf().all())
}

pub(crate) fn press_keys(chord: &Chord) -> Result<(), String> {
    let screen = hands()?;
    let codes = screen.keycodes()?;
    let code = |key: &Key| codes.of(key.keysym).ok_or_else(|| format!("no key of this keyboard has {:#x}", key.keysym));
    let key = code(&chord.key)?;
    let modifiers = chord.modifiers.iter().map(code).collect::<Result<Vec<u8>, String>>()?;
    let press = |code: u8, down: bool| screen.fake(if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT }, code);
    let pressed = modifiers
        .iter()
        .try_for_each(|code| press(*code, true))
        .and_then(|()| press(key, true))
        .and_then(|()| press(key, false))
        .and_then(|()| screen.sync());
    thread::sleep(CHORD_HOLD);
    // Let go even if a press failed.
    let released = modifiers.iter().rev().try_for_each(|code| press(*code, false)).and_then(|()| screen.sync());
    pressed.and(released)
}

pub(crate) fn scroll(notches: i32) -> Result<(), String> {
    let screen = hands()?;
    let button = if notches < 0 { WHEEL.0 } else { WHEEL.1 };
    for _ in 0..notches.unsigned_abs() {
        screen.fake(BUTTON_PRESS_EVENT, button)?;
        screen.fake(BUTTON_RELEASE_EVENT, button)?;
    }
    screen.sync()
}

pub(crate) fn watch(on: bool) {
    atspi::watch(on);
}

pub(crate) fn leave() {
    atspi::leave();
}

/// The X server asks for no rights: whoever reaches it presses anywhere.
pub(crate) fn out_of_reach(_at: Option<(i32, i32)>) -> bool {
    false
}

/// What composes the windows holds a selection of its own on each screen of the X server.
pub(crate) fn see_through() -> bool {
    let composed = |screen: &X| {
        let atom = screen.atom(&format!("_NET_WM_CM_S{}", screen.number))?;
        Some(screen.connection.get_selection_owner(atom).ok()?.reply().ok()?.owner != x11rb::NONE)
    };
    !wayland() && X::connect().as_ref().and_then(composed).unwrap_or(false)
}

pub(crate) fn can_hide_from_capture() -> bool {
    false
}

/// Whether this is a Wayland session, as Dexter's client decides it (its `linux_kind`).
pub(crate) fn wayland() -> bool {
    match std::env::var("XDG_SESSION_TYPE").as_deref() {
        Ok("wayland") => true,
        Ok("x11") => false,
        _ => std::env::var_os("WAYLAND_DISPLAY").is_some(),
    }
}

/// The X server, when it lets this program press keys.
fn hands() -> Result<X, String> {
    if wayland() {
        return Err("Wayland lets no program press keys for another".into());
    }
    let screen = X::connect().ok_or("the X server cannot be reached")?;
    match screen.connection.extension_information(xtest::X11_EXTENSION_NAME) {
        Ok(Some(_)) => Ok(screen),
        Ok(None) => Err("the X server has no XTest extension".into()),
        Err(error) => Err(error.to_string()),
    }
}

fn shelf() -> MutexGuard<'static, Shelf> {
    SHELF.lock().unwrap_or_else(PoisonError::into_inner)
}

fn installed() -> Vec<Entry> {
    let variable = |name: &str| std::env::var_os(name);
    entries::read(&entries::folders(variable), &entries::languages(variable))
}

/// Starts a program apart from DuoWave: it outlives it.
fn start(entry: &Entry, starter: Starter) -> Result<(), String> {
    let mut words = entries::words(&entry.start).into_iter();
    let mut command = starter(words.next().ok_or("its .desktop file starts nothing")?);
    command.args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    if let Some(home) = std::env::var_os("HOME") {
        command.current_dir(home);
    }
    let mut started = command.spawn().map_err(|error| error.to_string())?;
    // Its end is waited for, or it would stay as a dead process while DuoWave runs.
    let _ = thread::Builder::new().name("screen-started".into()).spawn(move || started.wait());
    Ok(())
}

/// What the X server knows of a window, for the one who asks the accessibility layer about it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Place {
    /// The process that draws it.
    pub process: Option<u32>,
    pub title: String,
    /// Where it stands on the desktop, in pixels, with the shadow a program may draw around itself.
    pub at: Rect,
    /// How wide that shadow is: left, right, top, bottom.
    pub shadow: [i32; 4],
    /// A menu or a list its program puts over its windows by itself, past the window manager.
    pub popup: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub(crate) fn holds(self, x: i32, y: i32) -> bool {
        let within = |at: i32, from: i32, size: i32| at >= from && i64::from(at) < i64::from(from) + i64::from(size);
        within(x, self.left, self.width) && within(y, self.top, self.height)
    }
}

/// A connection to the X server (pure Rust, no Xlib).
struct X {
    connection: RustConnection,
    /// The X server's screen: nearly always the only one, with every monitor on it.
    number: usize,
    root: Window,
}

impl X {
    fn connect() -> Option<X> {
        let (connection, number) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(number)?.root;
        Some(X { connection, number, root })
    }

    /// The window at a point of the desktop, the innermost one: the program's own, not the frame around it. A window
    /// that lets clicks through is not in the way: the server leaves out what its input shape leaves out.
    fn at(&self, x: i32, y: i32) -> Option<Window> {
        let (x, y) = (i16::try_from(x).ok()?, i16::try_from(y).ok()?);
        let mut window = self.root;
        for _ in 0..DEPTH {
            let inner = self.connection.translate_coordinates(self.root, window, x, y).ok()?.reply().ok()?.child;
            if inner == x11rb::NONE {
                break;
            }
            window = inner;
        }
        (window != self.root).then_some(window)
    }

    /// The window that has the keys, as the window manager says.
    fn active(&self) -> Option<Window> {
        let told = self.words(self.root, "_NET_ACTIVE_WINDOW").first().copied().filter(|window| *window != x11rb::NONE);
        told.or_else(|| {
            let focus = self.connection.get_input_focus().ok()?.reply().ok()?.focus;
            // 1: the window under the pointer has them.
            (focus != x11rb::NONE && focus != 1 && focus != self.root).then_some(focus)
        })
    }

    /// The whole window this one is a part of, and whether the window manager keeps it: a program's own window carries
    /// `WM_STATE`, whatever is around it (the manager's frame with the title) or in it. A window without one is a
    /// popup, whole as it stands on the desktop.
    fn whole(&self, window: Window) -> (Window, bool) {
        let mut top = window;
        for _ in 0..DEPTH {
            if self.kept(top) {
                return (top, true);
            }
            match self.connection.query_tree(top).ok().and_then(|asked| asked.reply().ok()) {
                Some(tree) if tree.parent != x11rb::NONE && tree.parent != tree.root => top = tree.parent,
                _ => break,
            }
        }
        // The point is on the frame: the program's window is inside it.
        let mut around = vec![top];
        for _ in 0..FRAME_DEPTH {
            let inside =
                |window: &Window| self.connection.query_tree(*window).ok()?.reply().ok().map(|tree| tree.children);
            around = around.iter().filter_map(inside).flatten().collect();
            if let Some(own) = around.iter().find(|window| self.kept(**window)) {
                return (*own, true);
            }
        }
        (top, false)
    }

    fn kept(&self, window: Window) -> bool {
        !self.words(window, "WM_STATE").is_empty()
    }

    fn place(&self, window: Window) -> Place {
        let (whole, kept) = self.whole(window);
        let corner = self.connection.translate_coordinates(whole, self.root, 0, 0).ok().and_then(|at| at.reply().ok());
        let size = self.connection.get_geometry(whole).ok().and_then(|size| size.reply().ok());
        let shadow = self.words(whole, "_GTK_FRAME_EXTENTS");
        Place {
            process: self.process(whole),
            title: self.text(whole, "_NET_WM_NAME").unwrap_or_default(),
            at: Rect {
                left: corner.as_ref().map_or(0, |at| i32::from(at.dst_x)),
                top: corner.as_ref().map_or(0, |at| i32::from(at.dst_y)),
                width: size.as_ref().map_or(0, |size| i32::from(size.width)),
                height: size.as_ref().map_or(0, |size| i32::from(size.height)),
            },
            shadow: std::array::from_fn(|side| {
                shadow.get(side).and_then(|width| i32::try_from(*width).ok()).unwrap_or(0)
            }),
            popup: !kept,
        }
    }

    /// The program of a window: by the mark its toolkit leaves, by its class, by the process that draws it.
    fn program(&self, window: Window) -> Option<Program> {
        let (whole, _) = self.whole(window);
        let process = self.process(whole);
        if process == Some(std::process::id()) {
            return Some(Program::own());
        }
        let marks: Vec<String> = ["_GTK_APPLICATION_ID", "_KDE_NET_WM_DESKTOP_FILE"]
            .iter()
            .filter_map(|mark| self.text(whole, mark))
            .map(|mark| mark.rsplit('/').next().unwrap_or(&mark).trim_end_matches(".desktop").to_owned())
            .collect();
        let class = self.class(whole);
        let mut shelf = shelf();
        let entries = shelf.all();
        let entry = marks.iter().find_map(|mark| entries::by_id(entries, mark));
        if let Some(entry) = entry.or_else(|| entries::by_class(entries, &class)) {
            return Some(Program { id: entry.id.clone(), name: entry.name().into() });
        }
        process.and_then(|process| Seen::read(process).program(entries)).or_else(|| {
            let class = class.last()?;
            Some(Program { id: class.to_lowercase(), name: class.clone() })
        })
    }

    /// The process that draws the window, by the extension XRes: the server knows it, also for a program in a box
    /// (Flatpak), which tells its own number in the box.
    fn process(&self, window: Window) -> Option<u32> {
        let wanted = [ClientIdSpec { client: window, mask: ClientIdMask::LOCAL_CLIENT_PID }];
        self.connection.res_query_version(1, 2).ok()?.reply().ok()?;
        let told = self.connection.res_query_client_ids(&wanted).ok()?.reply().ok()?;
        told.ids.iter().find_map(|id| id.value.first().copied()).filter(|process| *process != 0)
    }

    /// `WM_CLASS`: the instance and the class.
    fn class(&self, window: Window) -> Vec<String> {
        let read = self.property(window, AtomEnum::WM_CLASS.into());
        read.split(|byte| *byte == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect()
    }

    fn text(&self, window: Window, name: &str) -> Option<String> {
        let read = self.property(window, self.atom(name)?);
        let text = String::from_utf8_lossy(read.split(|byte| *byte == 0).next()?).trim().to_owned();
        (!text.is_empty()).then_some(text)
    }

    fn words(&self, window: Window, name: &str) -> Vec<u32> {
        let Some(atom) = self.atom(name) else { return Vec::new() };
        let read = self.property(window, atom);
        read.as_chunks().0.iter().map(|word| u32::from_ne_bytes(*word)).collect()
    }

    fn property(&self, window: Window, property: Atom) -> Vec<u8> {
        self.connection
            .get_property(false, window, property, AtomEnum::ANY, 0, PROPERTY_WORDS)
            .ok()
            .and_then(|asked| asked.reply().ok())
            .map(|read| read.value)
            .unwrap_or_default()
    }

    /// None: no program of this desktop has used the name.
    fn atom(&self, name: &str) -> Option<Atom> {
        let atom = self.connection.intern_atom(true, name.as_bytes()).ok()?.reply().ok()?.atom;
        (atom != x11rb::NONE).then_some(atom)
    }

    /// Puts the program's topmost window in front; false when it has none.
    fn bring_forward(&self, id: &str) -> bool {
        let of_it = |window: &Window| self.program(*window).is_some_and(|program| program.id == id);
        if self.active().as_ref().is_some_and(of_it) {
            return true;
        }
        let mut windows = self.words(self.root, "_NET_CLIENT_LIST_STACKING");
        if windows.is_empty() {
            windows = self.words(self.root, "_NET_CLIENT_LIST");
        }
        // The topmost is the last.
        let window = windows.into_iter().rev().find(|window| self.switchable(*window) && of_it(window));
        if window.and_then(|window| self.activate(window)).is_none() {
            return false;
        }
        // The window manager does it a moment later.
        let until = Instant::now() + FORWARD_WAIT;
        while !self.active().as_ref().is_some_and(of_it) && Instant::now() < until {
            thread::sleep(FORWARD_POLL);
        }
        true
    }

    /// Not the desktop itself (a file manager draws it), a panel, or a window its program keeps out of the list.
    fn switchable(&self, window: Window) -> bool {
        let has = |property: &str, value: &str| {
            self.atom(value).is_some_and(|value| self.words(window, property).contains(&value))
        };
        !has("_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DESKTOP")
            && !has("_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DOCK")
            && !has("_NET_WM_STATE", "_NET_WM_STATE_SKIP_TASKBAR")
    }

    fn activate(&self, window: Window) -> Option<()> {
        // 2: the person's own wish, as from a list of windows, so the window manager follows it to another desktop too.
        let wish = ClientMessageEvent::new(32, window, self.atom("_NET_ACTIVE_WINDOW")?, [2, 0, 0, 0, 0]);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection.send_event(false, self.root, to, wish).ok()?.check().ok()
    }

    fn fake(&self, kind: u8, code: u8) -> Result<(), String> {
        self.connection
            .xtest_fake_input(kind, code, x11rb::CURRENT_TIME, self.root, 0, 0, 0)
            .map_err(|error| error.to_string())?
            .ignore_error();
        Ok(())
    }

    /// A round trip: the server has done everything sent before.
    fn sync(&self) -> Result<(), String> {
        self.connection.sync().map_err(|error| error.to_string())
    }

    fn keycodes(&self) -> Result<Keycodes, String> {
        let (first, last) = (self.connection.setup().min_keycode, self.connection.setup().max_keycode);
        let asked = self.connection.get_keyboard_mapping(first, last.saturating_sub(first).saturating_add(1));
        let read = asked.map_err(|error| error.to_string())?.reply().map_err(|error| error.to_string())?;
        Ok(Keycodes { first, per: usize::from(read.keysyms_per_keycode), keysyms: read.keysyms })
    }
}

/// The keyboard: `per` keysyms for every key from `first`.
struct Keycodes {
    first: u8,
    per: usize,
    keysyms: Vec<u32>,
}

impl Keycodes {
    /// The key that has this keysym by itself, else with something held, or in another layout.
    fn of(&self, keysym: u32) -> Option<u8> {
        let keys = || self.keysyms.chunks(self.per.max(1)).enumerate();
        let plain = keys().find(|(_, key)| key.first() == Some(&keysym));
        let (place, _) = plain.or_else(|| keys().find(|(_, key)| key.contains(&keysym)))?;
        self.first.checked_add(u8::try_from(place).ok()?)
    }
}
