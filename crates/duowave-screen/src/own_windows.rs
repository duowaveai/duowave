//! DuoWave's own small windows on Windows (the ring by the pointer, the island, the pill), each by its handle: left out of
//! captures of the screen, and shown without the keys going to them. Every call is made on the window's own thread.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowDisplayAffinity, GetWindowLongPtrW, SetForegroundWindow, SetWindowDisplayAffinity,
    SetWindowLongPtrW, GWL_EXSTYLE, SWP_NOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WINDOWPOS, WM_WINDOWPOSCHANGING,
    WS_EX_LAYERED,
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

/// Has the window never come in front when it is shown: `SW_SHOW` gives a window the keys even when its style forbids it
/// (`WS_EX_NOACTIVATE`), and tao shows its windows so. Once for a window.
pub fn never_in_front(window: isize) {
    unsafe extern "system" fn stay(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        // SAFETY: this message carries the window's place to come, which its receiver may change; the rest is for the
        // window's own procedure.
        unsafe {
            if message == WM_WINDOWPOSCHANGING {
                if let Some(place) = (lparam.0 as *mut WINDOWPOS).as_mut() {
                    place.flags |= SWP_NOACTIVATE;
                }
            }
            DefSubclassProc(window, message, wparam, lparam)
        }
    }
    // SAFETY: a window of this thread; `stay` is a constant of this program.
    if !unsafe { SetWindowSubclass(HWND(window as _), Some(stay), 1, 0) }.as_bool() {
        tracing::warn!(target: "screen", "a window of DuoWave's may take the keys when it is shown");
    }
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
