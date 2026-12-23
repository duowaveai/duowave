//! DuoWave's own small windows on Windows (the ring by the pointer, the island, the pill), each by its handle: left out of
//! captures of the screen, and shown without the keys going to them. Every call is made on the window's own thread.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowDisplayAffinity, GetWindowLongPtrW, SetForegroundWindow, SetWindowDisplayAffinity,
    SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, SW_SHOWNA, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_LAYERED,
};

use crate::windows::process_of;

/// Leaves the window out of every capture of the screen, or takes it back; whether it is so now. An older Windows (10,
/// the first 11) refuses this to a layered window, as one that lets the mouse through is, but keeps it for a window that
/// became layered after.
pub fn hide_from_capture(window: isize, hide: bool) -> bool {
    let window = HWND(window as _);
    let wanted = if hide { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    let done = || {
        let mut now = 0u32;
        // SAFETY: a plain question about a window; `now` is a local.
        unsafe { GetWindowDisplayAffinity(window, &raw mut now) }.is_ok() && now == wanted.0
    };
    // SAFETY: a window of this thread; its style is as it was before anything else happens to it.
    unsafe {
        if !done() && SetWindowDisplayAffinity(window, wanted).is_err() {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            SetWindowLongPtrW(window, GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as isize));
            let _ = SetWindowDisplayAffinity(window, wanted);
            SetWindowLongPtrW(window, GWL_EXSTYLE, style);
        }
    }
    done()
}

/// Shows the window without the keys going to it, then does `show`, the window library's own way, which then finds the
/// window shown and changes nothing: tao shows its windows by `SW_SHOW`, and that gives a window the keys even when its
/// style forbids it (`WS_EX_NOACTIVATE`) and when `WM_WINDOWPOSCHANGING` is told not to (tried on Windows, 23.12.2026).
pub fn show_without_keys(window: isize, show: impl FnOnce()) {
    stay_in_front(|| {
        // SAFETY: a window of this program.
        let _ = unsafe { ShowWindow(HWND(window as _), SW_SHOWNA) };
        show();
    });
}

/// Does `show`. What was in front stays there, also when Windows brought the shown window forward after all.
pub fn stay_in_front(show: impl FnOnce()) {
    // SAFETY: no arguments.
    let before = unsafe { GetForegroundWindow() };
    show();
    // SAFETY: as above; `before` was in front a moment ago, and a window that is gone is only refused.
    unsafe {
        let now = GetForegroundWindow();
        if now != before && !before.is_invalid() && process_of(now) == Some(GetCurrentProcessId()) {
            let _ = SetForegroundWindow(before);
        }
    }
}
