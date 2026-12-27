//! The dictated text put where the cursor is, in any program (feature `insert`; docs/plans/dictation.md, Д4). The main
//! path is the clipboard and the paste keys: a paragraph goes in at once, whatever the keyboard layout, in browsers,
//! Electron apps and terminals alike. Typing letter by letter ([`Options::typing`]) is the fallback.
//!
//! Never blind (principle 7): [`Target::now`] remembers the field when the key goes down, and [`insert`] looks again
//! when the text is ready and follows [`crate::field::plan`]. The clipboard is borrowed (principle 4): when the text
//! went into a field that could be read, what was in the clipboard comes back once the program under the cursor has
//! read the text; when in doubt, the text stays in the clipboard for the person to paste by hand.
//!
//! - **Mac:** the field through Accessibility, ⌘V as keyboard events, the clipboard given back after the program read
//!   the text (a read receipt).
//! - **Windows:** the field through UI Automation, Ctrl+V through SendInput, the same read receipts. A window that runs
//!   with more rights (an administrator's) takes no keys: [`Outcome::Elevated`].
//! - **Linux X11:** no field check yet, so the text is pasted and kept ([`Outcome::InsertedKept`]); a terminal gets
//!   Ctrl+Shift+V. **Wayland** lets no program press keys for another: the text goes to the clipboard
//!   ([`Outcome::PasteByHand`]).
//!
//! The paste with read receipts and the paste keys by key code are adapted from Handy (MIT; THIRD_PARTY.md).

use std::fmt;
use std::sync::{Mutex, PoisonError};

pub use crate::field::{Field, Outcome, Plan};

mod classify;
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
mod receipt;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use self::linux as system;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use self::macos as system;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use self::windows as system;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod elsewhere;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
use self::elsewhere as system;

/// How long the paste modifier stays down after V. Most programs read ⌘ or Ctrl from V's own event; some ask the
/// keyboard's state while handling it, and real systems dropped chords let go too quickly (Handy, #165).
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
const CHORD_HOLD: std::time::Duration = std::time::Duration::from_millis(100);

/// One insertion at a time: a second one must not take the first one's text for what the person had in the clipboard.
static INSERTING: Mutex<()> = Mutex::new(());

/// The field a dictation is for: what had the keyboard's focus when the key went down. [`insert`] compares it with
/// what has the focus when the text is ready.
pub struct Target {
    field: Field,
    focus: system::Focus,
}

impl Target {
    /// What has the focus now. It asks the system (Accessibility, UI Automation, the X server), which takes a moment,
    /// and a program that does not answer reads as [`Field::Unreadable`].
    pub fn now() -> Target {
        let (field, focus) = system::focus();
        Target { field, focus }
    }

    /// What the focused element is.
    pub fn field(&self) -> Field {
        self.field
    }

    /// Whether `now` has the same element: None when the system cannot tell.
    pub fn same(&self, now: &Target) -> Option<bool> {
        system::same(&self.focus, &now.focus)
    }
}

impl fmt::Debug for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Target").field("field", &self.field).finish_non_exhaustive()
    }
}

// A target is taken on the key's thread and used where the text is ready.
const _: fn() = || {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Target>();
};

/// Whether macOS Secure Input is on: a password field (or Terminal's «Secure Keyboard Entry») keeps the keys from
/// other programs. Always false elsewhere.
pub fn secure_input() -> bool {
    system::secure_input()
}

/// Whether the system lets the program read the focus and press keys: Accessibility on a Mac; always on Windows and
/// X11; never on Wayland.
pub fn trusted() -> bool {
    system::trusted()
}

/// How the text goes in.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Type the text letter by letter instead of pasting it: slower, and the clipboard is not touched (unless the
    /// field could not be read, where the text is also left there in case the typing missed).
    pub typing: bool,
}

/// Puts the text where the cursor is, if that is still `target`: follows [`crate::field::plan`] with the field when
/// the key went down and the field now. Returns soon after the paste keys were pressed; what was in the clipboard is
/// given back on a background thread, once the program under the cursor has read the text.
pub fn insert(text: &str, target: &Target, options: &Options) -> Outcome {
    if text.is_empty() {
        return Outcome::Inserted;
    }
    let _one_at_a_time = INSERTING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(outcome) = system::keys_refused() {
        return to_clipboard(text, outcome);
    }
    let now = Target::now();
    let plan = crate::field::plan(target.field, now.field, target.same(&now), trusted());
    tracing::debug!(target: "dictation", at_start = ?target.field, now = ?now.field, ?plan, "insertion");
    // Why the text stayed in the clipboard, in the gateway's log (the owner, 19.12: «Мы как-то это трекаем?»): what the
    // field read at the key and now, Accessibility, and on a Mac the program in front.
    if let Plan::Clipboard(outcome) = plan {
        #[cfg(target_os = "macos")]
        let front = system::front_name();
        #[cfg(not(target_os = "macos"))]
        let front: Option<String> = None;
        tracing::info!(
            target: "dictation",
            "text left in the clipboard: {outcome:?}, field at the key {:?}, now {:?}, accessibility {}, in front {}",
            target.field,
            now.field,
            trusted(),
            front.as_deref().unwrap_or("unknown"),
        );
    }
    match plan {
        Plan::Clipboard(outcome) => to_clipboard(text, outcome),
        Plan::Paste { keep } => {
            if let Some(outcome) = system::window_refuses(&now.focus) {
                return to_clipboard(text, outcome);
            }
            if options.typing {
                return typed(text, keep);
            }
            system::paste(text, &now.focus, keep)
        }
    }
}

/// The text in the clipboard, nothing pressed: the person's «Copy» of the last dictation. It stays there as any copied
/// text does (clipboard managers keep it).
pub fn copy(text: &str) -> Result<(), String> {
    let _one_at_a_time = INSERTING.lock().unwrap_or_else(PoisonError::into_inner);
    system::copy(text)
}

/// Puts the text in the clipboard when the outcome says it is there.
fn to_clipboard(text: &str, outcome: Outcome) -> Outcome {
    if !outcome.in_clipboard() {
        return outcome;
    }
    match system::copy(text) {
        Ok(()) => outcome,
        Err(error) => {
            tracing::warn!(target: "dictation", "the clipboard cannot be used: {error}");
            Outcome::Failed
        }
    }
}

/// Types the text; where the field could not be read, it is also left in the clipboard in case the typing missed.
fn typed(text: &str, keep: bool) -> Outcome {
    if let Err(error) = system::type_text(text) {
        tracing::warn!(target: "dictation", "the text cannot be typed: {error}");
        return to_clipboard(text, Outcome::NoPermission);
    }
    if keep && system::copy(text).is_ok() {
        Outcome::InsertedKept
    } else {
        Outcome::Inserted
    }
}
