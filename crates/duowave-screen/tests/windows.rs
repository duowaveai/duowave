//! A real button of a real desktop, read as a press of Dexter's is, and the line around a screen. The repository's checks
//! run them on Windows; where there is no desktop to show a window on, they say so and pass.

#![cfg(target_os = "windows")]

use std::sync::{mpsc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{w, BOOL};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, FindWindowExW, GetForegroundWindow, GetMessageW,
    GetWindowDisplayAffinity, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, PostThreadMessageW,
    SetForegroundWindow, ShowWindow, WindowFromPoint, GWL_EXSTYLE, MSG, SW_SHOW, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_QUIT, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP, WS_VISIBLE,
};

/// One test at a time has the desktop: a window another one shows takes the keys, or stands over a point.
fn desktop() -> MutexGuard<'static, ()> {
    static DESKTOP: Mutex<()> = Mutex::new(());
    DESKTOP.lock().unwrap_or_else(PoisonError::into_inner)
}

const AT: POINT = POINT { x: 350, y: 260 };

/// A button that is a window by itself, over everything, on a thread that answers for it.
fn show(shown: &mpsc::Sender<Option<(isize, u32)>>) {
    let (style, over) = (WS_POPUP | WS_VISIBLE, WS_EX_TOPMOST | WS_EX_NOACTIVATE);
    // SAFETY: a window of the system's own class, made, served and destroyed on this thread.
    unsafe {
        let made =
            CreateWindowExW(over, w!("BUTTON"), w!("Send now"), style, 200, 200, 300, 120, None, None, None, None);
        let Ok(window) = made else {
            let _ = shown.send(None);
            return;
        };
        let _ = shown.send(Some((window.0 as isize, GetCurrentThreadId())));
        let mut message = MSG::default();
        while GetMessageW(&raw mut message, None, 0, 0) == BOOL(1) {
            DispatchMessageW(&raw const message);
        }
        let _ = DestroyWindow(window);
    }
}

#[test]
fn a_button_is_read_with_its_words_and_its_program() {
    let _desktop = desktop();
    // In true pixels, as DuoWave's app is and as UI Automation counts.
    // SAFETY: the setting of this process, before its first window.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let (shown, window) = mpsc::channel();
    let owner = thread::spawn(move || show(&shown));
    let Some((window, thread)) = window.recv().unwrap() else {
        eprintln!("no window can be shown here, nothing is read");
        return;
    };
    let until = Instant::now() + Duration::from_secs(10);
    let mut read = None;
    let mut there = false;
    while Instant::now() < until && read.is_none() {
        thread::sleep(Duration::from_millis(200));
        // SAFETY: a plain lookup.
        there |= unsafe { WindowFromPoint(AT) }.0 as isize == window;
        read = duowave_screen::element_at(AT.x, AT.y, |role| role == "Button").filter(|read| !read.role.is_empty());
    }
    // SAFETY: the thread started above.
    let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, Default::default(), Default::default()) };
    owner.join().unwrap();
    if !there {
        eprintln!("the desktop does not show the window, nothing is read: {read:?}");
        return;
    }
    let read = read.expect("UI Automation says what is at the point");
    assert_eq!((read.role.as_str(), read.name.as_str()), ("Button", "Send now"));
    assert_eq!(read.program, duowave_screen::OWN, "a window of this very process");
}

/// A window of the system's own class, over everything, gone at its end.
struct Small(HWND);

impl Small {
    fn new(over: WINDOW_EX_STYLE, style: WINDOW_STYLE) -> Option<Self> {
        let (over, style) = (over | WS_EX_TOPMOST, style | WS_POPUP);
        // SAFETY: made and destroyed on this thread.
        let made =
            unsafe { CreateWindowExW(over, w!("BUTTON"), w!("Keys"), style, 20, 20, 90, 60, None, None, None, None) };
        made.ok().map(Self)
    }

    fn handle(&self) -> isize {
        self.0 .0 as isize
    }
}

impl Drop for Small {
    fn drop(&mut self) {
        // SAFETY: a window of this thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn in_front() -> isize {
    // SAFETY: no arguments.
    unsafe { GetForegroundWindow() }.0 as isize
}

#[test]
fn a_shown_window_leaves_the_keys_where_they_are() {
    let _desktop = desktop();
    let Some(front) = Small::new(WINDOW_EX_STYLE(0), WS_VISIBLE) else {
        return eprintln!("no window can be made here");
    };
    // SAFETY: windows of this thread, here and below.
    let _ = unsafe { SetForegroundWindow(front.0) };
    if in_front() != front.handle() {
        return eprintln!("this desktop lets no window come in front, nothing is checked");
    }
    let show = |window: &Small| {
        let _ = unsafe { ShowWindow(window.0, SW_SHOW) };
    };
    let calm = Small::new(WS_EX_NOACTIVATE, WINDOW_STYLE(0)).unwrap();
    let mut on_the_way = 0;
    duowave_screen::own_windows::show_without_keys(calm.handle(), || {
        show(&calm);
        on_the_way = in_front();
    });
    let calm_shown = unsafe { IsWindowVisible(calm.0) }.as_bool();
    let after_calm = in_front();
    let greedy = Small::new(WS_EX_NOACTIVATE, WINDOW_STYLE(0)).unwrap();
    duowave_screen::own_windows::stay_in_front(|| {
        show(&greedy);
        println!("shown by itself, it takes the keys: {}", in_front() == greedy.handle());
    });
    let after_greedy = in_front();
    println!("front {}, calm {}, greedy {}", front.handle(), calm.handle(), greedy.handle());
    println!("on the way {on_the_way}, after calm {after_calm}, after greedy {after_greedy}");
    assert!(calm_shown);
    assert_eq!(on_the_way, front.handle(), "the keys never leave");
    assert_eq!(after_calm, front.handle(), "nor after");
    assert_eq!(after_greedy, front.handle(), "given back");
}

#[test]
fn a_window_that_lets_the_mouse_through_is_left_out_of_captures() {
    let _desktop = desktop();
    let Some(plain) = Small::new(WINDOW_EX_STYLE(0), WS_VISIBLE) else {
        return eprintln!("no window can be made here");
    };
    let hide = |window: &Small, hide| duowave_screen::own_windows::hide_from_capture(window.handle(), hide);
    if !duowave_screen::can_hide_from_capture() || !hide(&plain, true) {
        return eprintln!("this Windows leaves no window out, nothing is checked");
    }
    let through = Small::new(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE, WS_VISIBLE).unwrap();
    for (out, wanted) in [(true, WDA_EXCLUDEFROMCAPTURE), (false, WDA_NONE)] {
        assert!(hide(&through, out), "{out}");
        let mut now = 0u32;
        // SAFETY: plain questions about a window; `now` is a local.
        let style = unsafe {
            GetWindowDisplayAffinity(through.0, &raw mut now).unwrap();
            GetWindowLongPtrW(through.0, GWL_EXSTYLE)
        };
        assert_eq!(now, wanted.0);
        assert_ne!(style & WS_EX_LAYERED.0 as isize, 0, "it still lets the mouse through");
    }
}

/// The line's windows, topmost first.
fn line() -> Vec<HWND> {
    let mut windows = Vec::new();
    // SAFETY: only looks the windows up.
    while let Ok(next) = unsafe { FindWindowExW(None, windows.last().copied(), w!("DuoWaveOutline"), None) } {
        windows.push(next);
    }
    windows
}

fn wait_for(done: impl Fn() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(10);
    while !done() {
        if Instant::now() > until {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
    true
}

#[test]
fn the_line_stands_along_the_edges_and_no_click_stops_at_it() {
    let _desktop = desktop();
    // SAFETY: the setting of this process, before its first window.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // Beside the other test's button.
    let screen = duowave_screen::Screen { left: 550, top: 350, width: 400, height: 300, scale: 1.0 };
    let wanted = |colour| duowave_screen::Outline { colour, screens: vec![screen] };
    duowave_screen::outline(Some(wanted([92, 120, 255])));
    // SAFETY: a plain question about a window.
    let shown = |windows: &[HWND]| windows.iter().all(|window| unsafe { IsWindowVisible(*window) }.as_bool());
    if !wait_for(|| line().len() == 4 && shown(&line())) {
        // SAFETY: a window of the system's own class, made and destroyed on this thread.
        let made =
            unsafe { CreateWindowExW(WS_EX_TOPMOST, w!("BUTTON"), None, WS_POPUP, 0, 0, 9, 9, None, None, None, None) };
        assert!(made.is_err(), "windows can be made here, and the line is not there: {}", line().len());
        eprintln!("no window can be made here, no line is drawn");
        return;
    }
    let first = line();
    for window in &first {
        let mut place = RECT::default();
        // SAFETY: plain questions about a window; `place` is a local.
        let under = unsafe {
            GetWindowRect(*window, &raw mut place).unwrap();
            WindowFromPoint(POINT {
                x: i32::midpoint(place.left, place.right),
                y: i32::midpoint(place.top, place.bottom),
            })
        };
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        assert!(place.left >= 550 && place.top >= 350 && place.right <= 950 && place.bottom <= 650, "{place:?}");
        assert_eq!(width.min(height), 25, "the line and its glow: {place:?}");
        assert_ne!(under, *window, "a click goes to what is under the line");
    }
    duowave_screen::outline(Some(wanted([255, 178, 41])));
    assert!(wait_for(|| line().len() == 4 && !line().iter().any(|window| first.contains(window))), "another colour");
    duowave_screen::outline(None);
    assert!(wait_for(|| line().is_empty()), "and it is gone");
}
