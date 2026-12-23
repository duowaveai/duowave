//! What is on the screen of a Windows or Linux computer, for «Управление экраном» (docs/plans/touch-windows-linux.md,
//! «Reading the screen»): the button under a press, the field that has the keys, the program in front, a program by the
//! name a person says, opened or brought forward; the few keys and the wheel of instant commands; and the line around
//! the screens while a work holds them. On a Mac the app does all this itself (desktop/src-tauri/src/hands.rs,
//! border.rs), and here nothing is known.
//!
//! A press of Dexter's waits at DuoWave's door for half a second (touch/door.rs), so nothing here takes longer: a
//! program that does not say in `WAIT` what it shows is not read. The calls block: not for an async thread.
//!
//! - windows.rs — UI Automation, the folder of programs, SendInput; own_windows.rs — DuoWave's own windows there;
//! - linux.rs — X11 and the keys; atspi.rs — the elements, and on Wayland the program in front; entries.rs and
//!   process.rs — which program a window or a process is of;
//! - names.rs — a program by its name; keys.rs — keys as the rules write them; outline.rs — the line; reader.rs — a
//!   thread that is asked and waited for no longer than its time.

// The parts every system shares are built and tested on a Mac too, where only the tests use them.
#![cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]

use std::time::Duration;

#[cfg(target_os = "linux")]
mod atspi;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod entries;
mod keys;
#[cfg(target_os = "linux")]
mod linux;
mod names;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod nowhere;
mod outline;
#[cfg(target_os = "windows")]
pub mod own_windows;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod process;
mod reader;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
use self::linux as system;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
use self::nowhere as system;
#[cfg(target_os = "windows")]
use self::windows as system;
pub use outline::{Outline, Screen};

/// DuoWave itself, as its rules name it (touch/programs.rs).
pub const OWN: &str = "app.duowave.desktop";

/// How long a program may take to say what is on it.
pub(crate) const WAIT: Duration = Duration::from_millis(300);

/// A program: what the rules know it by, and its name as people see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// On Windows its file's name in small letters (`chrome.exe`), or a Store program's own id; on Linux the name of
    /// its .desktop file.
    pub id: String,
    pub name: String,
}

impl Program {
    pub(crate) fn own() -> Program {
        Program { id: OWN.into(), name: "DuoWave".into() }
    }
}

/// A button, a field or another thing on the screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    /// The accessibility layer's own word for what it is: `Button`, `Edit` on Windows, `push button`, `entry` on Linux.
    /// Empty: only the program is known, it did not say what is there.
    pub role: String,
    /// What a person reads on it.
    pub name: String,
    /// The id of the program it is in; empty: not known.
    pub program: String,
    /// The button a Return presses while this has the keys, when it is another one: its dialog's default.
    pub default_button: Option<String>,
}

/// What is at a point when its program is known too: a program that does not say what it shows is still that program.
pub(crate) fn in_program(read: Option<Element>, program: Option<String>) -> Option<Element> {
    if read.is_none() && program.is_none() {
        return None;
    }
    Some(Element { program: program.unwrap_or_default(), ..read.unwrap_or_default() })
}

/// What is at a point of the desktop, in its pixels: the button when the point is on its label, by `pressed`, which knows
/// the roles a person presses. None on Wayland, which tells no program where the others are.
pub fn element_at(x: i32, y: i32, pressed: fn(&str) -> bool) -> Option<Element> {
    system::element_at(x, y, pressed)
}

/// What has the keys, in the program in front; None: not even the program is known.
pub fn focused(pressed: fn(&str) -> bool) -> Option<Element> {
    system::focused(pressed)
}

/// The program in front.
pub fn front() -> Option<Program> {
    system::front()
}

/// The id of the program in front, when its name may not be waited for.
pub fn front_id() -> Option<String> {
    system::front_id()
}

/// The program of this name on this computer.
pub fn find(name: &str) -> Option<Program> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return None;
    }
    system::find(name)
}

/// How whoever asks starts a program: the app has its own way, which gives it nothing of the AppImage the app may run
/// from (utils/process.rs, `quiet_std`).
pub type Starter = fn(String) -> std::process::Command;

/// Brings the program forward, starting it when it has no window: up to some seconds. Windows' shell starts it there, not
/// the `starter`.
pub fn open(program: &Program, starter: Starter) -> Result<(), String> {
    system::open(program, starter)
}

/// Presses keys for the program in front: `ctrl+shift+tab`, `return`.
pub fn press_keys(keys: &str) -> Result<(), String> {
    let chord = keys::chord(keys).ok_or_else(|| format!("no key for {keys}"))?;
    system::press_keys(&chord)
}

/// Turns the wheel at the pointer: notches, positive down.
pub fn scroll(notches: i32) -> Result<(), String> {
    system::scroll(notches)
}

/// Whether a press at the point (None: of the keys, in the program in front) reaches nobody: the program has more rights
/// than DuoWave, an administrator's, and Windows drops the press without a word.
pub fn out_of_reach(at: Option<(i32, i32)>) -> bool {
    system::out_of_reach(at)
}

/// Draws the line around the screens, or takes it away. On Wayland there is none: no program places its windows there, and
/// the desktop itself shows that the screen is shared.
pub fn outline(line: Option<Outline>) {
    outline::show(line);
}

/// Whether a see-through window may lie over the whole screen: on X11 only where something composes the windows, without
/// it such a window is black; on Wayland no program places its windows.
pub fn see_through() -> bool {
    system::see_through()
}

/// Whether a window of DuoWave's can be left out of every capture of the screen: Windows 10 2004 and later. Before it the
/// same mark makes the window a black box in them.
pub fn can_hide_from_capture() -> bool {
    system::can_hide_from_capture()
}

/// Whether this is a Wayland desktop: no program there knows where the others are, presses keys for them, has keys of its
/// own in all of them or places its windows. The screen and the hands are Dexter's, by the person's answer to the
/// desktop's own question.
pub fn wayland() -> bool {
    system::wayland()
}

/// Reading begins (true) or is over: on Linux programs show what they have only while somebody reads the desktop's
/// accessibility layer, so it is switched on for that time and put back as it was. Nobody waits for it.
pub fn watch(on: bool) {
    system::watch(on);
}

/// DuoWave ends: the line goes and the accessibility layer is put back as it was, waited for a moment.
pub fn leave() {
    outline(None);
    system::leave();
}
