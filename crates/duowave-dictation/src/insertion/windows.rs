// Adapted from Handy (https://github.com/cjpais/Handy): src-tauri/src/paste_tx/windows.rs (the paste with read
// receipts through delayed rendering) and src-tauri/src/input.rs (Ctrl+V by the virtual key, held a moment). MIT
// License, Copyright (c) 2025 CJ Pais; the license text is in THIRD_PARTY.md.

//! Windows. The field through UI Automation, on a thread of its own: a program that does not answer costs a moment, not
//! the dictation. The paste: the text goes into the clipboard as a promise (delayed rendering) owned by a hidden
//! window; Windows asks that window for the data when a program reads it (`WM_RENDERFORMAT`, the read receipt), and the
//! old content comes back after that (see `receipt`). Ctrl+V and typing go through SendInput. A window whose process
//! has more rights than ours (an administrator's) takes no keys from us (User Interface Privilege Isolation): that is
//! checked before anything is pressed.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, Once, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GlobalFree, SetLastError, ERROR_SUCCESS, HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, SAFEARRAY,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData, CF_BITMAP,
    CF_UNICODETEXT,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::{VariantClear, VT_BOOL};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationValuePattern, UIA_IsReadOnlyAttributeId, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_CONTROL, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CopyImage, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetMessageW,
    GetWindowLongPtrW, GetWindowThreadProcessId, KillTimer, PostQuitMessage, RegisterClassW, SetTimer,
    SetWindowLongPtrW, GWLP_USERDATA, HWND_MESSAGE, IMAGE_BITMAP, LR_CREATEDIBSECTION, MSG, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_DESTROYCLIPBOARD, WM_RENDERALLFORMATS, WM_RENDERFORMAT, WM_TIMER, WNDCLASSW,
};

use super::receipt::{self, Transaction, Wait};
use super::{classify, CHORD_HOLD};
use crate::field::{Field, Outcome};

/// How long UI Automation waits for a program's answer (IUIAutomation2's connection and transaction timeouts).
const UIA_TIMEOUT_MS: u32 = 1000;
/// How long a look at the focus waits for the UI Automation thread before the field reads as unreadable.
const UIA_WAIT: Duration = Duration::from_millis(1500);
/// The hidden window that owns the promised text.
const CLASS_NAME: PCWSTR = w!("DuowaveDictationPaste");
const TIMER_ID: usize = 1;
/// How often the paste's window looks whether the clipboard may go back.
const TIMER_MS: u32 = 25;
/// Larger formats are not kept, and so not given back.
const MAX_FORMAT_BYTES: usize = 64 * 1024 * 1024;
/// Another program may hold the clipboard open for a moment.
const OPEN_TRIES: u32 = 10;
const OPEN_PAUSE: Duration = Duration::from_millis(10);
/// How long the paste waits for its window to read the old content and promise the text. Reading asks the program
/// that copied the old content to render each format, which takes a while for a large copy.
const PUBLISH_WAIT: Duration = Duration::from_secs(5);
/// How long a new paste waits for an old one whose window is giving the clipboard back at that very moment.
const FLUSH_WAIT: Duration = Duration::from_millis(500);
const POLL: Duration = Duration::from_millis(5);
/// UTF-16 units typed in one SendInput call, and the pause between calls, so that the program keeps up.
const TYPING_PIECE: usize = 32;
const TYPING_PAUSE: Duration = Duration::from_millis(4);
/// Integrity levels: the last part of a token's mandatory label.
const MEDIUM_INTEGRITY: u32 = 0x2000;
const HIGH_INTEGRITY: u32 = 0x3000;

// --- The focused element ---------------------------------------------------------------------------------------------

/// What had the focus: the element's UI Automation runtime id (an element keeps its id while it lives) and the
/// foreground window (its handle, only compared).
#[derive(Debug, Default)]
pub(super) struct Focus {
    element: Option<Vec<i32>>,
    window: Option<isize>,
}

/// What UI Automation said about the focused element.
struct Seen {
    field: Field,
    element: Option<Vec<i32>>,
}

impl Seen {
    fn unreadable(element: Option<Vec<i32>>) -> Seen {
        Seen { field: Field::Unreadable, element }
    }
}

pub(super) fn focus() -> (Field, Focus) {
    // SAFETY: no arguments.
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return (Field::Nothing, Focus::default());
    }
    let seen = ask_automation().unwrap_or_else(|| Seen::unreadable(None));
    (seen.field, Focus { element: seen.element, window: Some(window.0 as isize) })
}

pub(super) fn same(before: &Focus, now: &Focus) -> Option<bool> {
    if let (Some(before), Some(now)) = (&before.element, &now.element) {
        return Some(before == now);
    }
    match (before.window, now.window) {
        (Some(before), Some(now)) if before != now => Some(false),
        _ => None,
    }
}

type Reply = mpsc::Sender<Seen>;

/// The UI Automation thread's inbox: started on the first look, kept for the program's life.
static AUTOMATION: Mutex<Option<mpsc::Sender<Reply>>> = Mutex::new(None);

/// Asks the UI Automation thread about the focused element; None when it does not answer in time.
fn ask_automation() -> Option<Seen> {
    let (reply, answer) = mpsc::channel();
    {
        let mut inbox = lock(&AUTOMATION);
        let delivered = inbox.as_ref().is_some_and(|inbox| inbox.send(reply.clone()).is_ok());
        if !delivered {
            *inbox = start_automation();
            inbox.as_ref()?.send(reply).ok()?;
        }
    }
    answer.recv_timeout(UIA_WAIT).ok()
}

fn start_automation() -> Option<mpsc::Sender<Reply>> {
    let (inbox, requests) = mpsc::channel::<Reply>();
    thread::Builder::new()
        .name("dictation-uia".to_owned())
        .spawn(move || automation_thread(requests))
        .map_err(|error| tracing::warn!(target: "dictation", "no thread for UI Automation: {error}"))
        .ok()?;
    Some(inbox)
}

/// UI Automation from a thread of its own, in the multithreaded apartment: the program's own threads may be in a
/// single-threaded one, where a call into the program's own window would wait for itself.
fn automation_thread(requests: mpsc::Receiver<Reply>) {
    // SAFETY: this thread's apartment, entered once and kept for the thread's life.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let automation = automation();
    for reply in requests {
        let seen = match &automation {
            Some(automation) => read_focused(automation),
            None => Seen::unreadable(None),
        };
        let _ = reply.send(seen);
    }
}

fn automation() -> Option<IUIAutomation> {
    // SAFETY: COM is entered on this thread; the class ids are UI Automation's.
    let automation = unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }
        .or_else(|_| unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) })
        .map_err(|error| tracing::warn!(target: "dictation", "UI Automation is not there: {error}"))
        .ok()?;
    if let Ok(timed) = automation.cast::<IUIAutomation2>() {
        // SAFETY: plain setters of the object above.
        unsafe {
            let _ = timed.SetConnectionTimeout(UIA_TIMEOUT_MS);
            let _ = timed.SetTransactionTimeout(UIA_TIMEOUT_MS);
        }
    }
    Some(automation)
}

/// The focused element, read as a field.
fn read_focused(automation: &IUIAutomation) -> Seen {
    // SAFETY: COM calls in this thread's apartment; the windows crate releases each object it returns.
    let Ok(element) = (unsafe { automation.GetFocusedElement() }) else {
        return Seen::unreadable(None);
    };
    let id = runtime_id(&element);
    // An element that cannot say whether it is a password field has gone, or does not answer.
    // SAFETY: as above.
    let Ok(password) = (unsafe { element.CurrentIsPassword() }) else {
        return Seen::unreadable(id);
    };
    // SAFETY: as above.
    let control = unsafe { element.CurrentControlType() }.map_or(0, |control| control.0);
    // SAFETY: as above.
    let value_read_only = unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        .and_then(|pattern| unsafe { pattern.CurrentIsReadOnly() })
        .ok()
        .map(|read_only| read_only.as_bool());
    let text_read_only = if value_read_only.is_none() { text_read_only(&element) } else { None };
    Seen { field: classify::windows_field(control, password.as_bool(), value_read_only, text_read_only), element: id }
}

/// Whether the text of the element's Text pattern is read-only: None without the pattern, or for mixed text.
fn text_read_only(element: &IUIAutomationElement) -> Option<bool> {
    // SAFETY: COM calls as in `read_focused`; the VARIANT is read by its type tag and cleared after.
    unsafe {
        let pattern = element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
        let mut value = pattern.DocumentRange().ok()?.GetAttributeValue(UIA_IsReadOnlyAttributeId).ok()?;
        let inner = &value.Anonymous.Anonymous;
        let read_only = (inner.vt == VT_BOOL).then(|| inner.Anonymous.boolVal.0 != 0);
        let _ = VariantClear(&mut value);
        read_only
    }
}

/// The element's runtime id; None when it has none.
fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
    // SAFETY: the array is ours to destroy; a runtime id is an array of i32.
    unsafe {
        let array = element.GetRuntimeId().ok()?;
        if array.is_null() {
            return None;
        }
        let ids = read_ids(array);
        let _ = SafeArrayDestroy(array);
        ids.filter(|ids| !ids.is_empty())
    }
}

/// The i32 elements of a one-dimensional SAFEARRAY.
///
/// # Safety
/// `array` is a valid one-dimensional SAFEARRAY of i32.
unsafe fn read_ids(array: *const SAFEARRAY) -> Option<Vec<i32>> {
    let lower = SafeArrayGetLBound(array, 1).ok()?;
    let upper = SafeArrayGetUBound(array, 1).ok()?;
    let count = usize::try_from(i64::from(upper) - i64::from(lower) + 1).ok()?;
    let mut data: *mut c_void = ptr::null_mut();
    SafeArrayAccessData(array, &mut data).ok()?;
    let ids = if data.is_null() { Vec::new() } else { std::slice::from_raw_parts(data.cast::<i32>(), count).to_vec() };
    let _ = SafeArrayUnaccessData(array);
    Some(ids)
}

pub(super) fn secure_input() -> bool {
    false
}

pub(super) fn trusted() -> bool {
    true
}

pub(super) fn keys_refused() -> Option<Outcome> {
    None
}

/// A window whose process has more rights than ours drops the keys we send it.
pub(super) fn window_refuses(focus: &Focus) -> Option<Outcome> {
    let window = focus.window?;
    more_rights(window).then_some(Outcome::Elevated)
}

/// Whether the window's process runs with a higher integrity level than ours.
fn more_rights(window: isize) -> bool {
    let mut process = 0u32;
    // SAFETY: only looks the window up; `process` is a local.
    unsafe { GetWindowThreadProcessId(HWND(window as *mut c_void), Some(&raw mut process)) };
    // SAFETY: no arguments.
    if process == 0 || process == unsafe { GetCurrentProcessId() } {
        return false;
    }
    let ours = our_integrity();
    match process_integrity(process) {
        Some(theirs) => theirs > ours.unwrap_or(MEDIUM_INTEGRITY),
        // A process whose rights cannot even be read is an administrator's or the system's, unless we are one too.
        None => ours.is_none_or(|ours| ours < HIGH_INTEGRITY),
    }
}

fn our_integrity() -> Option<u32> {
    static OURS: OnceLock<Option<u32>> = OnceLock::new();
    // SAFETY: the pseudo-handle of this process needs no closing.
    *OURS.get_or_init(|| token_integrity(unsafe { GetCurrentProcess() }))
}

fn process_integrity(process: u32) -> Option<u32> {
    // SAFETY: the handle is closed below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }.ok()?;
    let level = token_integrity(handle);
    // SAFETY: opened above.
    let _ = unsafe { CloseHandle(handle) };
    level
}

/// The integrity level of a process's token.
fn token_integrity(process: HANDLE) -> Option<u32> {
    let mut token = HANDLE::default();
    // SAFETY: `token` is a local, closed below.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let level = label_level(token);
    // SAFETY: opened above.
    let _ = unsafe { CloseHandle(token) };
    level
}

/// The last sub-authority of the token's mandatory label: its integrity level.
fn label_level(token: HANDLE) -> Option<u32> {
    let mut needed = 0u32;
    // SAFETY: asks only for the size.
    let _ = unsafe { GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed) };
    let bytes = usize::try_from(needed).ok()?;
    if bytes < size_of::<TOKEN_MANDATORY_LABEL>() {
        return None;
    }
    // Whole u64s keep the label aligned.
    let mut buffer = vec![0u64; bytes.div_ceil(size_of::<u64>())];
    // SAFETY: the buffer holds `needed` bytes; the label's SID points inside it and is read while it lives.
    unsafe {
        GetTokenInformation(token, TokenIntegrityLevel, Some(buffer.as_mut_ptr().cast()), needed, &mut needed).ok()?;
        let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let count = GetSidSubAuthorityCount(label.Label.Sid);
        if count.is_null() || *count == 0 {
            return None;
        }
        let level = GetSidSubAuthority(label.Label.Sid, u32::from(*count - 1));
        (!level.is_null()).then(|| *level)
    }
}

// --- The paste with read receipts (Handy's paste_tx/windows.rs) ------------------------------------------------------

/// One format of what was in the clipboard.
struct Saved {
    format: u32,
    data: Vec<u8>,
}

/// One paste through the clipboard, shared by the caller, the paste's window and a newer paste that settles it early.
struct Shared {
    transaction: Mutex<Transaction>,
    text: String,
    /// What was in the clipboard, format by format.
    saved: Mutex<Vec<Saved>>,
    /// A copy of the bitmap that was in the clipboard (its handle, as a number): given back, or deleted.
    bitmap: Mutex<Option<isize>>,
    /// The clipboard's sequence number right after the promise went in.
    sequence: AtomicU32,
    /// The keys failed: the text stays in the clipboard, plainly, for the person to paste.
    keep_text: AtomicBool,
    /// Someone is settling the paste: it happens once.
    settled: AtomicBool,
    /// The settling is over.
    finished: AtomicBool,
}

/// The paste whose window holds the clipboard, if any: a newer paste settles it before reading the clipboard, so that
/// what it keeps is the person's content, not the previous text.
static PENDING: Mutex<Option<Arc<Shared>>> = Mutex::new(None);

pub(super) fn paste(text: &str, _focus: &Focus, keep: bool) -> Outcome {
    if keep {
        return pasted_and_kept(text);
    }
    let shared = Arc::new(Shared {
        transaction: Mutex::new(Transaction::new()),
        text: text.to_owned(),
        saved: Mutex::new(Vec::new()),
        bitmap: Mutex::new(None),
        sequence: AtomicU32::new(0),
        keep_text: AtomicBool::new(false),
        settled: AtomicBool::new(false),
        finished: AtomicBool::new(false),
    });
    let (ready, published) = mpsc::channel();
    let for_window = Arc::clone(&shared);
    let started =
        thread::Builder::new().name("dictation-paste".to_owned()).spawn(move || run_window(for_window, ready));
    if let Err(error) = started {
        tracing::warn!(target: "dictation", "no thread for the paste: {error}");
        return pasted_and_kept(text);
    }
    match published.recv_timeout(PUBLISH_WAIT) {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            tracing::debug!(target: "dictation", "the clipboard cannot be borrowed ({error}): the text stays in it");
            return pasted_and_kept(text);
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => return pasted_and_kept(text),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            // If the window promises the text later, it gives the clipboard back at once.
            lock(&shared.transaction).cancelled = true;
            tracing::warn!(target: "dictation", "the clipboard did not take the text in time");
            return Outcome::Failed;
        }
    }
    // Marked before pressing: a fast program reads while Ctrl is still down.
    lock(&shared.transaction).pressed = Some(Instant::now());
    match press_paste() {
        Ok(()) => Outcome::Inserted,
        Err(error) => {
            tracing::warn!(target: "dictation", "the paste keys cannot be pressed: {error}");
            shared.keep_text.store(true, Ordering::SeqCst);
            lock(&shared.transaction).keys_failed = true;
            Outcome::NoPermission
        }
    }
}

/// The text in the clipboard plainly, to stay there, and the paste keys.
fn pasted_and_kept(text: &str) -> Outcome {
    if let Err(error) = write_text(text) {
        tracing::warn!(target: "dictation", "the clipboard cannot be used: {error}");
        return Outcome::Failed;
    }
    match press_paste() {
        Ok(()) => Outcome::InsertedKept,
        Err(error) => {
            tracing::warn!(target: "dictation", "the paste keys cannot be pressed: {error}");
            Outcome::NoPermission
        }
    }
}

pub(super) fn copy(text: &str) -> Result<(), String> {
    write_text(text)
}

/// The paste's own thread: its hidden window reads what is in the clipboard, promises the text, answers the reads and
/// gives the clipboard back. Clipboard ownership and delayed rendering belong to a window and need its messages.
fn run_window(shared: Arc<Shared>, ready: mpsc::Sender<Result<(), String>>) {
    flush_pending();
    let window = match create_window() {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    // SAFETY: our window; `close` takes the reference back after the window is gone.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, Arc::into_raw(Arc::clone(&shared)) as isize) };
    // SAFETY: our window, on this thread.
    if unsafe { SetTimer(Some(window), TIMER_ID, TIMER_MS, None) } == 0 {
        close(window);
        let _ = ready.send(Err("no timer for the paste".to_owned()));
        return;
    }
    // The promise may have emptied the clipboard before it failed: the old content goes back then.
    let published = snapshot(window, &shared).and_then(|()| publish(window).inspect_err(|_| restore(&shared)));
    let sequence = match published {
        Ok(sequence) => sequence,
        Err(error) => {
            drop_bitmap(&shared);
            close(window);
            let _ = ready.send(Err(error));
            return;
        }
    };
    shared.sequence.store(sequence, Ordering::SeqCst);
    lock(&shared.transaction).published = Instant::now();
    *lock(&PENDING) = Some(Arc::clone(&shared));
    let _ = ready.send(Ok(()));
    let mut message = MSG::default();
    // SAFETY: this thread's message loop; PostQuitMessage in `on_timer` ends it.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: a message just taken from this thread's queue.
        let _ = unsafe { DispatchMessageW(&message) };
    }
    close(window);
}

fn create_window() -> Result<HWND, String> {
    static CLASS: Once = Once::new();
    // SAFETY: the program's own module.
    let module = unsafe { GetModuleHandleW(PCWSTR::null()) }.map_err(|error| format!("no module handle: {error}"))?;
    let instance = HINSTANCE(module.0);
    CLASS.call_once(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        // SAFETY: the class name is a static string; registered once for the program's life.
        unsafe { RegisterClassW(&class) };
    });
    // SAFETY: a message-only window of the class above, owned by this thread.
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS_NAME,
            w!("Dictation paste"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )
    }
    .map_err(|error| format!("no window for the clipboard: {error}"))
}

/// Ends the paste's window and takes back the reference it held.
fn close(window: HWND) {
    // SAFETY: our window, on its own thread. The user data is the reference given in `run_window`, taken back once,
    // after the window's last message (WM_RENDERALLFORMATS comes while the window is destroyed).
    unsafe {
        let _ = KillTimer(Some(window), TIMER_ID);
        let shared = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Shared;
        let _ = DestroyWindow(window);
        if !shared.is_null() {
            drop(Arc::from_raw(shared));
        }
    }
}

/// The paste window's messages (Handy's paste_wnd_proc).
unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let shared = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Shared;
    if shared.is_null() {
        return DefWindowProcW(window, message, wparam, lparam);
    }
    // SAFETY: the window holds a reference to the shared state until `close` takes it back after DestroyWindow.
    let shared = &*shared;
    match message {
        WM_RENDERFORMAT => {
            // A program reads the text: the read receipt. Windows has opened the clipboard for us.
            lock(&shared.transaction).read(Instant::now());
            if wparam.0 == usize::from(CF_UNICODETEXT.0) {
                let _ = set_text(&shared.text);
            }
            LRESULT(0)
        }
        WM_RENDERALLFORMATS => {
            // The window goes while its promise is still in the clipboard (not a read): the text goes in for good, if
            // the clipboard is still ours.
            if open(Some(window)).is_ok() {
                if GetClipboardOwner().is_ok_and(|owner| owner == window) {
                    let _ = set_text(&shared.text);
                }
                close_clipboard();
            }
            LRESULT(0)
        }
        WM_DESTROYCLIPBOARD => {
            lock(&shared.transaction).lost = true;
            LRESULT(0)
        }
        WM_TIMER => {
            on_timer(shared);
            LRESULT(0)
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

/// Settles the paste once the program read the text and went quiet, or the wait is over; then the window closes.
fn on_timer(shared: &Shared) {
    let done = shared.settled.load(Ordering::SeqCst)
        || receipt::evaluate(&lock(&shared.transaction), Instant::now()) == Wait::Done;
    if !done {
        return;
    }
    settle(shared);
    {
        let mut pending = lock(&PENDING);
        if pending.as_ref().is_some_and(|pending| ptr::eq(Arc::as_ptr(pending), shared)) {
            *pending = None;
        }
    }
    // SAFETY: ends this thread's message loop.
    unsafe { PostQuitMessage(0) };
}

/// Gives the old content back if the clipboard is still ours, or leaves the text there when the keys failed. Once: the
/// paste's window and a newer paste may both get here. No lock is held while the clipboard is used: emptying it sends
/// WM_DESTROYCLIPBOARD to the paste's window, whose thread may be waiting for that lock.
fn settle(shared: &Shared) {
    if shared.settled.swap(true, Ordering::SeqCst) {
        return;
    }
    let (ours, read) = {
        let transaction = lock(&shared.transaction);
        // SAFETY: no arguments.
        let now = unsafe { GetClipboardSequenceNumber() };
        (receipt::give_back(&transaction, shared.sequence.load(Ordering::SeqCst), now), transaction.read_after_keys())
    };
    tracing::debug!(target: "dictation", read, ours, "the paste settles");
    if !ours {
        tracing::debug!(target: "dictation", "the clipboard changed after the paste: left as it is");
    } else if shared.keep_text.load(Ordering::SeqCst) {
        if let Err(error) = write_text(&shared.text) {
            tracing::warn!(target: "dictation", "the text cannot stay in the clipboard: {error}");
        }
    } else {
        restore(shared);
    }
    drop_bitmap(shared);
    shared.finished.store(true, Ordering::SeqCst);
}

/// Settles the paste still holding the clipboard (Handy's flush_pending); its window sees `settled` on its next tick
/// and closes.
fn flush_pending() {
    let Some(previous) = lock(&PENDING).take() else {
        return;
    };
    lock(&previous.transaction).cancelled = true;
    settle(&previous);
    // Its own window may be the one giving the clipboard back right now.
    let start = Instant::now();
    while !previous.finished.load(Ordering::SeqCst) && start.elapsed() < FLUSH_WAIT {
        thread::sleep(POLL);
    }
}

/// Reads every format of what is in the clipboard (Handy's snapshot_clipboard). An error when it holds something none
/// of which can be read: giving back «nothing» would empty the person's clipboard.
fn snapshot(window: HWND, shared: &Shared) -> Result<(), String> {
    open(Some(window))?;
    let mut saved = Vec::new();
    let mut bitmap = None;
    let mut listed = 0usize;
    let mut format = 0u32;
    loop {
        // SAFETY: the clipboard is open.
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        listed += 1;
        if format == u32::from(CF_BITMAP.0) {
            bitmap = copy_bitmap();
        } else if classify::windows_format_copyable(format) {
            if let Some(data) = read_global(format) {
                saved.push(Saved { format, data });
            }
        }
    }
    close_clipboard();
    let unread = listed > 0 && saved.is_empty() && bitmap.is_none();
    *lock(&shared.saved) = saved;
    *lock(&shared.bitmap) = bitmap;
    if unread {
        return Err("what is in the clipboard cannot be read".to_owned());
    }
    Ok(())
}

/// One format's bytes from the open clipboard.
fn read_global(format: u32) -> Option<Vec<u8>> {
    // SAFETY: the clipboard is open; the handle stays the clipboard's and is only read, while locked.
    unsafe {
        let handle = GetClipboardData(format).ok()?;
        let memory = HGLOBAL(handle.0);
        let size = GlobalSize(memory);
        if size == 0 || size > MAX_FORMAT_BYTES {
            return None;
        }
        let data = GlobalLock(memory).cast::<u8>();
        if data.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(data, size).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

/// A copy of the open clipboard's bitmap: a GDI object, not memory.
fn copy_bitmap() -> Option<isize> {
    // SAFETY: the clipboard is open; the copy is ours, given back or deleted.
    unsafe {
        let handle = GetClipboardData(u32::from(CF_BITMAP.0)).ok()?;
        let copy = CopyImage(handle, IMAGE_BITMAP, 0, 0, LR_CREATEDIBSECTION).ok()?;
        Some(copy.0 as isize)
    }
}

/// Puts the promise in the clipboard and returns the clipboard's new sequence number.
fn publish(window: HWND) -> Result<u32, String> {
    open(Some(window))?;
    let promised = promise();
    // SAFETY: opened above.
    let closed = unsafe { CloseClipboard() };
    promised?;
    closed.map_err(|error| format!("the clipboard does not close: {error}"))?;
    // SAFETY: no arguments.
    Ok(unsafe { GetClipboardSequenceNumber() })
}

/// The text promised (delayed rendering) with the formats that keep it out of the clipboard history, the cloud
/// clipboard and clipboard monitors: it is only borrowing the clipboard (Chrome marks its Incognito copies the same).
fn promise() -> Result<(), String> {
    // SAFETY: the clipboard is open by our window, which becomes its owner.
    unsafe { EmptyClipboard() }.map_err(|error| format!("the clipboard cannot be emptied: {error}"))?;
    for (name, value) in [
        ("ExcludeClipboardContentFromMonitorProcessing", 1u32),
        ("CanIncludeInClipboardHistory", 0),
        ("CanUploadToCloudClipboard", 0),
    ] {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: a zero-terminated name.
        let format = unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) };
        if format != 0 {
            let _ = set_global(format, &value.to_ne_bytes());
        }
    }
    // A null handle is delayed rendering. SetClipboardData returns the handle it got, so success is null too and reads
    // as an error: only an error the thread recorded is one.
    // SAFETY: the clipboard is open by our window.
    unsafe {
        SetLastError(ERROR_SUCCESS);
        if let Err(error) = SetClipboardData(u32::from(CF_UNICODETEXT.0), None) {
            if error.code().is_err() {
                return Err(format!("the clipboard does not take the promise: {error}"));
            }
        }
    }
    Ok(())
}

/// Puts back what was in the clipboard; an empty clipboard is emptied again.
fn restore(shared: &Shared) {
    if let Err(error) = open(None) {
        tracing::warn!(target: "dictation", "the clipboard's old content cannot go back: {error}");
        return;
    }
    // SAFETY: the clipboard is open; it takes each memory block and the bitmap that goes in.
    unsafe {
        let _ = EmptyClipboard();
        for saved in lock(&shared.saved).iter() {
            let _ = set_global(saved.format, &saved.data);
        }
        if let Some(bitmap) = lock(&shared.bitmap).take() {
            if SetClipboardData(u32::from(CF_BITMAP.0), Some(HANDLE(bitmap as *mut c_void))).is_err() {
                let _ = DeleteObject(HGDIOBJ(bitmap as *mut c_void));
            }
        }
    }
    close_clipboard();
}

/// Deletes the bitmap copy if it did not go back.
fn drop_bitmap(shared: &Shared) {
    if let Some(bitmap) = lock(&shared.bitmap).take() {
        // SAFETY: our own copy from CopyImage, given to nobody.
        let _ = unsafe { DeleteObject(HGDIOBJ(bitmap as *mut c_void)) };
    }
}

/// The text in the clipboard plainly, as any copy: it stays.
fn write_text(text: &str) -> Result<(), String> {
    open(None)?;
    // SAFETY: the clipboard is open.
    let written = unsafe { EmptyClipboard() }
        .map_err(|error| format!("the clipboard cannot be emptied: {error}"))
        .and_then(|()| set_text(text));
    close_clipboard();
    written
}

/// The text as CF_UNICODETEXT, zero-terminated, into the open clipboard.
fn set_text(text: &str) -> Result<(), String> {
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_ne_bytes).collect();
    set_global(u32::from(CF_UNICODETEXT.0), &bytes)
}

/// Bytes into the open clipboard as one format; the clipboard takes the memory.
fn set_global(format: u32, bytes: &[u8]) -> Result<(), String> {
    // SAFETY: fresh movable memory of the right size, filled while locked; freed only if the clipboard did not take it.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|error| format!("no memory: {error}"))?;
        let target = GlobalLock(memory).cast::<u8>();
        if target.is_null() {
            let _ = GlobalFree(Some(memory));
            return Err("the memory cannot be locked".to_owned());
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
        let _ = GlobalUnlock(memory);
        if let Err(error) = SetClipboardData(format, Some(HANDLE(memory.0))) {
            let _ = GlobalFree(Some(memory));
            return Err(format!("the clipboard does not take it: {error}"));
        }
    }
    Ok(())
}

/// Opens the clipboard, trying again for a moment while another program holds it.
fn open(owner: Option<HWND>) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..OPEN_TRIES {
        // SAFETY: the caller closes it.
        match unsafe { OpenClipboard(owner) } {
            Ok(()) => return Ok(()),
            Err(error) => last = error.to_string(),
        }
        thread::sleep(OPEN_PAUSE);
    }
    Err(format!("another program holds the clipboard: {last}"))
}

fn close_clipboard() {
    // SAFETY: opened by `open`.
    let _ = unsafe { CloseClipboard() };
}

// --- The keys --------------------------------------------------------------------------------------------------------

/// Ctrl+V by the virtual key, which every layout has (Handy's input.rs); Ctrl stays down a moment after V.
fn press_paste() -> Result<(), String> {
    let pressed = send(&[key(VK_CONTROL, false), key(VK_V, false), key(VK_V, true)]);
    thread::sleep(CHORD_HOLD);
    let released = send(&[key(VK_CONTROL, true)]);
    pressed.and(released)
}

/// Types the text as Unicode characters, whatever the layout; a new line is Enter's character.
pub(super) fn type_text(text: &str) -> Result<(), String> {
    let text = text.replace("\r\n", "\n");
    for piece in classify::utf16_pieces(&text, TYPING_PIECE) {
        let inputs: Vec<INPUT> = piece
            .iter()
            .map(|unit| if *unit == u16::from(b'\n') { u16::from(b'\r') } else { *unit })
            .flat_map(|unit| [unicode(unit, false), unicode(unit, true)])
            .collect();
        send(&inputs)?;
        thread::sleep(TYPING_PAUSE);
    }
    Ok(())
}

fn key(key: VIRTUAL_KEY, up: bool) -> INPUT {
    // SAFETY: a plain lookup.
    let scan = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) };
    keyboard(KEYBDINPUT {
        wVk: key,
        wScan: u16::try_from(scan).unwrap_or(0),
        dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
        time: 0,
        dwExtraInfo: 0,
    })
}

fn unicode(unit: u16, up: bool) -> INPUT {
    let flags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
    keyboard(KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: 0 })
}

fn keyboard(ki: KEYBDINPUT) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// Sends the inputs; an error when Windows took fewer (another desktop is in front, or a window with more rights).
fn send(inputs: &[INPUT]) -> Result<(), String> {
    // SAFETY: keyboard inputs, with their size.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if usize::try_from(sent).is_ok_and(|sent| sent == inputs.len()) {
        Ok(())
    } else {
        Err(format!("Windows took {sent} of {} key events", inputs.len()))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
