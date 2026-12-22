//! Windows' microphone switches as they concern a desktop program (not one from the Store): «Доступ к микрофону» for the
//! whole computer (HKLM) and for this person (HKCU), and «Разрешить классическим приложениям доступ к микрофону»
//! (`NonPackaged`). Windows asks no desktop program by a window of its own today: when one of them is off, the capture
//! gives silence or fails, and nothing says why.
//!
//! The keys are not documented by Microsoft; Handy reads the same ones. `NonPackaged` is read first: tools that strip
//! Windows down may deny the Store apps' key and leave the desktop programs' one open. A key that is missing or cannot
//! be read counts as allowed — a wrong read must never stop anyone. No rights needed.

use super::State;
use crate::platform::windows_registry::{text, Tree};

const CONSENT: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

/// The microphone for desktop programs now; off Windows, unknown.
pub fn state() -> State {
    let machine = text(Tree::Machine, CONSENT, "Value");
    let person = text(Tree::Person, CONSENT, "Value");
    let desktop = text(Tree::Person, &format!(r"{CONSENT}\NonPackaged"), "Value");
    judge(machine.as_deref(), person.as_deref(), desktop.as_deref())
}

/// The three switches together: any `Deny` on the way — denied; an `Allow` for desktop programs, or nothing denied —
/// allowed; nothing read at all — unknown.
fn judge(machine: Option<&str>, person: Option<&str>, desktop: Option<&str>) -> State {
    let denied = |value: Option<&str>| value.is_some_and(|value| value.eq_ignore_ascii_case("deny"));
    if denied(machine) || denied(desktop) {
        return State::Denied;
    }
    // The person's own switch counts only when the desktop programs' one says nothing (Handy's order).
    if desktop.is_none() && denied(person) {
        return State::Denied;
    }
    if machine.is_none() && person.is_none() && desktop.is_none() {
        return State::Unknown;
    }
    State::Granted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_deny_on_the_way_denies() {
        assert_eq!(judge(Some("Allow"), Some("Allow"), Some("Deny")), State::Denied);
        assert_eq!(judge(Some("Deny"), Some("Allow"), Some("Allow")), State::Denied);
        assert_eq!(judge(Some("Allow"), Some("Deny"), None), State::Denied);
    }

    #[test]
    fn the_desktop_switch_wins_over_the_store_apps_one() {
        // A debloater denied the Store apps' key; desktop programs are still allowed.
        assert_eq!(judge(Some("Allow"), Some("Deny"), Some("Allow")), State::Granted);
    }

    #[test]
    fn nothing_read_is_unknown_and_never_blocks() {
        assert_eq!(judge(None, None, None), State::Unknown);
        assert_eq!(judge(Some("Allow"), None, None), State::Granted);
    }
}
