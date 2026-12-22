// Adapted from Handy (https://github.com/cjpais/Handy): src-tauri/src/paste_tx/macos.rs (the paste with read receipts),
// src-tauri/src/input.rs (⌘V by the key that types V in the current layout) and src-tauri/src/secure_input.rs (Secure
// Input). MIT License, Copyright (c) 2025 CJ Pais; the license text is in THIRD_PARTY.md.

//! A Mac: the field through Accessibility, the clipboard (NSPasteboard) with read receipts, ⌘V and typing as keyboard
//! events.
//!
//! The text goes into the clipboard as a promise (`declareTypes:owner:`): when a program reads it, the pasteboard asks
//! the owner object for the data, and that is the read receipt. What was in the clipboard, every item with every type,
//! comes back once the reads go quiet ([`super::receipt`]). The pasteboard asks on the main thread's run loop, so the
//! promise is made there: the work is sent to the main thread (any AppKit program runs its loop), the paste keys are
//! pressed from the calling thread, and the giving back is sent to the main thread again. A program whose main loop
//! does not run gets the text written at once and the old content back after a fixed wait.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker};
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting, NSWorkspace};
use objc2_core_foundation::{CFRetained, CFRunLoop, CFString, CFType};
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGKeyCode};
use objc2_foundation::{NSArray, NSData, NSInteger, NSString};

use super::receipt::{self, Transaction, Wait};
use super::{classify, CHORD_HOLD};
use crate::field::{Field, Outcome};

/// Markers that ask clipboard managers (Maccy, Paste, Raycast) not to keep the text: it is borrowed for a paste
/// (nspasteboard.org). Only on a text that is given back: a text meant to stay goes in plainly, so it is found there.
const TRANSIENT: &str = "org.nspasteboard.TransientType";
const CONCEALED: &str = "org.nspasteboard.ConcealedType";

/// kVK_Command and kVK_ANSI_V: ⌘ and the key that is V on a US keyboard.
const KEY_COMMAND: CGKeyCode = 55;
const KEY_ANSI_V: CGKeyCode = 9;

/// How long an Accessibility call waits for the program under the cursor: one that does not answer reads as
/// unreadable rather than holding the dictation.
const AX_WAIT: f32 = 0.5;

/// How long the main thread may take to pick up the clipboard work before the text is written at once instead.
const MAIN_WAIT: Duration = Duration::from_secs(2);
/// How long to wait for the work the main thread has already begun.
const MAIN_FINISH: Duration = Duration::from_secs(5);
/// How long the paste key's lookup may wait for the main thread.
const KEY_WAIT: Duration = Duration::from_millis(300);
/// How often the waiting thread looks at the receipts.
const POLL: Duration = Duration::from_millis(15);
/// The fixed wait before the old content comes back when no main loop serves the promise (docs/plans/dictation.md:
/// 0.8 s, after Saydrift; 0.5 s let a slow Electron app read the old content).
const PLAIN_WAIT: Duration = Duration::from_millis(800);
/// Types bigger than this are not kept for giving back.
const MAX_TYPE_BYTES: usize = 64 * 1024 * 1024;
/// UTF-16 units in one typing event: many programs read no more than 20.
const TYPING_PIECE: usize = 20;
/// A pause between typing events, so that slow programs keep up.
const TYPING_PAUSE: Duration = Duration::from_millis(4);

// --- The field under the cursor -----------------------------------------------------------------------------------

/// AXError: 0 is success.
type AxError = i32;
const AX_SUCCESS: AxError = 0;
/// kAXErrorNoValue: nothing there (no program has the focus).
const AX_NO_VALUE: AxError = -25212;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateSystemWide() -> Option<NonNull<CFType>>;
    fn AXUIElementCreateApplication(pid: i32) -> Option<NonNull<CFType>>;
    fn AXUIElementCopyAttributeValue(element: &CFType, attribute: &CFString, value: *mut *const CFType) -> AxError;
    fn AXUIElementIsAttributeSettable(element: &CFType, attribute: &CFString, settable: *mut u8) -> AxError;
    fn AXUIElementSetMessagingTimeout(element: &CFType, seconds: f32) -> AxError;
    fn AXUIElementGetPid(element: &CFType, pid: *mut i32) -> AxError;
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *const c_void;
    fn TISGetInputSourceProperty(source: *const c_void, key: *const c_void) -> *const c_void;
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    #[allow(clippy::too_many_arguments)]
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_key_state: *mut u32,
        max_length: usize,
        length: *mut usize,
        characters: *mut u16,
    ) -> i32;
    fn LMGetKbdType() -> u8;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
    fn CFRelease(object: *const c_void);
}

/// An Accessibility element.
struct Element(CFRetained<CFType>);

// SAFETY: an AXUIElement is an immutable Core Foundation object with an atomic retain count; the Accessibility calls on
// it are messages to the program that owns the element and may be made from any thread.
unsafe impl Send for Element {}
// SAFETY: as above.
unsafe impl Sync for Element {}

/// What had the focus: the element, and the program it belongs to.
#[derive(Default)]
pub(super) struct Focus {
    element: Option<Element>,
    process: Option<i32>,
}

pub(super) fn focus() -> (Field, Focus) {
    // SAFETY: returns a new (+1) reference, or null.
    let Some(system) = unsafe { AXUIElementCreateSystemWide() }.map(|raw| unsafe { CFRetained::from_raw(raw) }) else {
        return (unseen(), Focus::default());
    };
    let program = match copy_attribute(&system, "AXFocusedApplication") {
        Ok(program) => program,
        // The system-wide element names no program now and then while one is in front (the owner's «Поля нет» in a
        // chat, 19.12): the program in front is asked by its process instead, and only with none is there nothing.
        Err(AX_NO_VALUE) => match front_program() {
            Some(program) => program,
            None => return (Field::Nothing, Focus::default()),
        },
        Err(_) => return (unseen(), Focus::default()),
    };
    // Per element: a timeout set on the system-wide element would change it for the whole program.
    // SAFETY: a valid element.
    unsafe { AXUIElementSetMessagingTimeout(&program, AX_WAIT) };
    let process = process_of(&program);
    // Our own program answers Accessibility on its main thread: asked from there, it would wait for itself.
    if process == i32::try_from(std::process::id()).ok() && MainThreadMarker::new().is_some() {
        return (unseen(), Focus { element: None, process });
    }
    let Ok(element) = copy_attribute(&program, "AXFocusedUIElement") else {
        return (unseen(), Focus { element: None, process });
    };
    // SAFETY: a valid element.
    unsafe { AXUIElementSetMessagingTimeout(&element, AX_WAIT) };
    let role = string_attribute(&element, "AXRole");
    let subrole = string_attribute(&element, "AXSubrole");
    let settable = !role.as_deref().is_some_and(classify::mac_text_role)
        && (settable(&element, "AXValue") || settable(&element, "AXSelectedTextRange"));
    let field = classify::mac_field(role.as_deref(), subrole.as_deref(), settable, secure_input());
    (field, Focus { element: Some(Element(element)), process })
}

/// The program in front as AppKit knows it, as an Accessibility element.
fn front_program() -> Option<CFRetained<CFType>> {
    let pid = NSWorkspace::sharedWorkspace().frontmostApplication()?.processIdentifier();
    // SAFETY: returns a new (+1) reference, or null.
    unsafe { AXUIElementCreateApplication(pid) }.map(|raw| unsafe { CFRetained::from_raw(raw) })
}

/// The program in front by its bundle id (`com.apple.Notes`), for the dictation's log when the text stays in the
/// clipboard: which program would not show its field.
pub(super) fn front_name() -> Option<String> {
    let front = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    front.bundleIdentifier().or_else(|| front.localizedName()).map(|name| name.to_string())
}

/// An element that cannot be seen: a password field when Secure Input is on, otherwise unreadable.
fn unseen() -> Field {
    classify::mac_field(None, None, false, secure_input())
}

pub(super) fn same(at_start: &Focus, now: &Focus) -> Option<bool> {
    if let (Some(at_start), Some(now)) = (&at_start.element, &now.element) {
        return Some(*at_start.0 == *now.0);
    }
    match (at_start.process, now.process) {
        (Some(at_start), Some(now)) if at_start != now => Some(false),
        _ => None,
    }
}

fn copy_attribute(element: &CFType, name: &'static str) -> Result<CFRetained<CFType>, AxError> {
    let name = CFString::from_static_str(name);
    let mut value: *const CFType = ptr::null();
    // SAFETY: on success `value` holds a new (+1) reference, which the CFRetained below takes over.
    let error = unsafe { AXUIElementCopyAttributeValue(element, &name, &mut value) };
    if error != AX_SUCCESS {
        return Err(error);
    }
    NonNull::new(value.cast_mut()).map(|value| unsafe { CFRetained::from_raw(value) }).ok_or(AX_NO_VALUE)
}

fn string_attribute(element: &CFType, name: &'static str) -> Option<String> {
    let value = copy_attribute(element, name).ok()?;
    value.downcast_ref::<CFString>().map(|text| text.to_string())
}

fn settable(element: &CFType, name: &'static str) -> bool {
    let mut settable = 0u8;
    // SAFETY: a valid element and attribute name; `settable` is a local.
    let error = unsafe { AXUIElementIsAttributeSettable(element, &CFString::from_static_str(name), &mut settable) };
    error == AX_SUCCESS && settable != 0
}

fn process_of(element: &CFType) -> Option<i32> {
    let mut process = 0;
    // SAFETY: a valid element; `process` is a local.
    (unsafe { AXUIElementGetPid(element, &mut process) } == AX_SUCCESS).then_some(process)
}

pub(super) fn secure_input() -> bool {
    // SAFETY: no arguments; a Boolean back.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

pub(super) fn trusted() -> bool {
    // SAFETY: no arguments; a Boolean back.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// A Mac lets a trusted program press keys anywhere.
pub(super) fn keys_refused() -> Option<Outcome> {
    None
}

/// Every window takes the keys of a trusted program.
pub(super) fn window_refuses(_focus: &Focus) -> Option<Outcome> {
    None
}

// --- The clipboard -------------------------------------------------------------------------------------------------

pub(super) fn copy(text: &str) -> Result<(), String> {
    // A paste still waiting to give the old content back sees the clipboard change and leaves it.
    write_plain(&NSPasteboard::generalPasteboard(), text)
}

fn write_plain(pasteboard: &NSPasteboard, text: &str) -> Result<(), String> {
    pasteboard.clearContents();
    // SAFETY: a constant of AppKit.
    let kind = unsafe { NSPasteboardTypeString };
    if pasteboard.setString_forType(&NSString::from_str(text), kind) {
        Ok(())
    } else {
        Err("the clipboard took no text".into())
    }
}

pub(super) fn paste(text: &str, _focus: &Focus, keep: bool) -> Outcome {
    if keep {
        return pasted_and_kept(text, paste_key());
    }
    let owned = text.to_owned();
    match on_main(MAIN_WAIT, move || promise(owned)) {
        Main::Done(Ok(Promised::Receipts { pending, key })) => {
            lock(&lock(&pending).transaction).pressed = Some(Instant::now());
            match press_paste(key) {
                Ok(()) => Outcome::Inserted,
                Err(error) => {
                    tracing::warn!(target: "dictation", "the paste keys cannot be pressed: {error}");
                    let mut pending = lock(&pending);
                    pending.keep_text = true;
                    lock(&pending.transaction).keys_failed = true;
                    Outcome::NoPermission
                }
            }
        }
        Main::Done(Ok(Promised::Plain { key })) => press_kept(key),
        Main::Done(Err(error)) => {
            tracing::warn!(target: "dictation", "the text cannot be promised to the clipboard: {error}");
            pasted_and_kept(text, KEY_ANSI_V)
        }
        Main::Absent => pasted_plainly(text),
        Main::Late => Outcome::Failed,
    }
}

/// The text written plainly, pasted, and left in the clipboard.
fn pasted_and_kept(text: &str, key: CGKeyCode) -> Outcome {
    if let Err(error) = copy(text) {
        tracing::warn!(target: "dictation", "the clipboard cannot be used: {error}");
        return Outcome::Failed;
    }
    press_kept(key)
}

fn press_kept(key: CGKeyCode) -> Outcome {
    match press_paste(key) {
        Ok(()) => Outcome::InsertedKept,
        Err(error) => {
            tracing::warn!(target: "dictation", "the paste keys cannot be pressed: {error}");
            Outcome::NoPermission
        }
    }
}

/// What the main thread made of the clipboard.
enum Promised {
    /// The text is promised; the old content comes back after the program read it.
    Receipts { pending: Arc<Mutex<Pending>>, key: CGKeyCode },
    /// The old content could not be read: the text is in the clipboard plainly and stays.
    Plain { key: CGKeyCode },
}

/// What was in the clipboard: every item, with every type it had.
struct Saved {
    items: Vec<Vec<(String, Vec<u8>)>>,
}

/// A paste waiting for its read receipts.
struct Pending {
    transaction: Arc<Mutex<Transaction>>,
    saved: Saved,
    /// The clipboard's change count right after the promise.
    count: NSInteger,
    /// The promise's owner, released when the paste settles.
    owner: Option<Retained<PasteOwner>>,
    text: String,
    /// The keys failed: the text stays in the clipboard instead of the old content.
    keep_text: bool,
    settled: bool,
}

/// The paste waiting to give the old content back, if any: a new paste settles it first, so that its own snapshot
/// sees what the person had, not the last dictation.
static PENDING: Mutex<Option<Arc<Mutex<Pending>>>> = Mutex::new(None);

struct OwnerIvars {
    transaction: Arc<Mutex<Transaction>>,
    text: String,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the ivars are plain Rust values behind a Mutex.
    #[unsafe(super(NSObject))]
    #[name = "DuowaveDictationPasteOwner"]
    #[ivars = OwnerIvars]
    struct PasteOwner;

    impl PasteOwner {
        // The pasteboard's owner protocol: a program asks for the promised data, the read receipt.
        #[unsafe(method(pasteboard:provideDataForType:))]
        fn provide(&self, pasteboard: &NSPasteboard, kind: &NSString) {
            let ivars = self.ivars();
            // SAFETY: a constant of AppKit.
            let text = kind.isEqualToString(unsafe { NSPasteboardTypeString });
            // Only the text counts: a request for a marker is a clipboard manager looking at the markers.
            if text {
                lock(&ivars.transaction).read(Instant::now());
            }
            let data = if text { NSString::from_str(&ivars.text) } else { NSString::new() };
            pasteboard.setString_forType(&data, kind);
        }

        #[unsafe(method(pasteboardChangedOwner:))]
        fn changed_owner(&self, _pasteboard: &NSPasteboard) {
            lock(&self.ivars().transaction).lost = true;
        }
    }
);

impl PasteOwner {
    fn new(transaction: Arc<Mutex<Transaction>>, text: String) -> Retained<PasteOwner> {
        let this = PasteOwner::alloc().set_ivars(OwnerIvars { transaction, text });
        // SAFETY: NSObject's init on a freshly allocated object.
        unsafe { msg_send![super(this), init] }
    }
}

/// Promises the text to the clipboard, on the main thread.
fn promise(text: String) -> Result<Promised, String> {
    settle_pending();
    let key = key_typing_v();
    let pasteboard = NSPasteboard::generalPasteboard();
    let Some(saved) = snapshot(&pasteboard) else {
        write_plain(&pasteboard, &text)?;
        return Ok(Promised::Plain { key });
    };
    let transaction = Arc::new(Mutex::new(Transaction::new()));
    let owner = PasteOwner::new(transaction.clone(), text.clone());
    let markers = [NSString::from_str(TRANSIENT), NSString::from_str(CONCEALED)];
    // SAFETY: a constant of AppKit.
    let types = NSArray::from_slice(&[unsafe { NSPasteboardTypeString }, &*markers[0], &*markers[1]]);
    let owner_object: &AnyObject = &owner;
    // SAFETY: the owner answers the pasteboard's owner protocol (above); it is kept until the paste settles.
    let count = unsafe { pasteboard.declareTypes_owner(&types, Some(owner_object)) };
    if count <= 0 {
        // The clipboard may be empty by now: the text goes in plainly.
        write_plain(&pasteboard, &text)?;
        return Ok(Promised::Plain { key });
    }
    let pending = Arc::new(Mutex::new(Pending {
        transaction,
        saved,
        count,
        owner: Some(owner),
        text,
        keep_text: false,
        settled: false,
    }));
    *lock(&PENDING) = Some(pending.clone());
    wait_for_reads(pending.clone());
    Ok(Promised::Receipts { pending, key })
}

/// Reads everything in the clipboard. None when it cannot be read (the system keeps it from the program, or no type of
/// it gave its data): then nothing could come back, and the text stays instead.
fn snapshot(pasteboard: &NSPasteboard) -> Option<Saved> {
    let items = pasteboard.pasteboardItems()?;
    let mut saved = Vec::new();
    let mut listed = 0usize;
    for item in items.iter() {
        let mut types = Vec::new();
        for kind in item.types().iter() {
            listed += 1;
            let Some(data) = item.dataForType(&kind) else { continue };
            if data.len() <= MAX_TYPE_BYTES {
                types.push((kind.to_string(), data.to_vec()));
            }
        }
        if !types.is_empty() {
            saved.push(types);
        }
    }
    (listed == 0 || !saved.is_empty()).then_some(Saved { items: saved })
}

/// Puts back what was in the clipboard; an empty clipboard is emptied again.
fn restore(pasteboard: &NSPasteboard, saved: &Saved) {
    pasteboard.clearContents();
    if saved.items.is_empty() {
        return;
    }
    let items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = saved
        .items
        .iter()
        .map(|types| {
            let item = NSPasteboardItem::new();
            for (kind, bytes) in types {
                item.setData_forType(&NSData::with_bytes(bytes), &NSString::from_str(kind));
            }
            ProtocolObject::from_retained(item)
        })
        .collect();
    if !pasteboard.writeObjects(&NSArray::from_retained_slice(&items)) {
        tracing::warn!(target: "dictation", "the clipboard's old content could not be put back");
    }
}

/// Waits on a thread of its own for the program to read the text, then has the paste settled on the main thread.
fn wait_for_reads(pending: Arc<Mutex<Pending>>) {
    let waiting = pending.clone();
    let spawned = thread::Builder::new().name("dictation-clipboard".into()).spawn(move || loop {
        thread::sleep(POLL);
        let done = {
            let pending = lock(&waiting);
            if pending.settled {
                return;
            }
            let transaction = lock(&pending.transaction);
            receipt::evaluate(&transaction, Instant::now()) == Wait::Done
        };
        if done {
            let settling = waiting.clone();
            on_main_later(move || settle(&settling));
            return;
        }
    });
    if let Err(error) = spawned {
        tracing::warn!(target: "dictation", "no thread to wait for the paste ({error}): the clipboard comes back now");
        on_main_later(move || settle(&pending));
    }
}

/// Gives the old content back if the clipboard is still ours, once. On the main thread when its loop runs: the
/// promise's owner lives there.
fn settle(pending: &Arc<Mutex<Pending>>) {
    {
        let mut pending = lock(pending);
        if pending.settled {
            return;
        }
        pending.settled = true;
        let pasteboard = NSPasteboard::generalPasteboard();
        let (ours, read) = {
            let transaction = lock(&pending.transaction);
            (receipt::give_back(&transaction, pending.count, pasteboard.changeCount()), transaction.read_after_keys())
        };
        tracing::debug!(target: "dictation", read, ours, "the paste settles");
        if !ours {
            tracing::debug!(target: "dictation", "the clipboard changed meanwhile: it is left as it is");
        } else if pending.keep_text {
            let _ = write_plain(&pasteboard, &pending.text);
        } else {
            restore(&pasteboard, &pending.saved);
        }
        pending.owner = None;
    }
    let mut slot = lock(&PENDING);
    if slot.as_ref().is_some_and(|current| Arc::ptr_eq(current, pending)) {
        *slot = None;
    }
}

/// Settles the paste still waiting, if any.
fn settle_pending() {
    let previous = lock(&PENDING).take();
    if let Some(previous) = previous {
        settle(&previous);
    }
}

/// Without a main loop to serve the promise: the text is written at once, with the markers, and the old content comes
/// back after a fixed wait, unless the clipboard changed meanwhile.
fn pasted_plainly(text: &str) -> Outcome {
    settle_pending();
    let pasteboard = NSPasteboard::generalPasteboard();
    let Some(saved) = snapshot(&pasteboard) else {
        return pasted_and_kept(text, KEY_ANSI_V);
    };
    pasteboard.clearContents();
    let item = NSPasteboardItem::new();
    // SAFETY: a constant of AppKit.
    item.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    for marker in [TRANSIENT, CONCEALED] {
        item.setData_forType(&NSData::new(), &NSString::from_str(marker));
    }
    if !pasteboard.writeObjects(&NSArray::from_retained_slice(&[ProtocolObject::from_retained(item)])) {
        restore(&pasteboard, &saved);
        return Outcome::Failed;
    }
    let count = pasteboard.changeCount();
    if let Err(error) = press_paste(KEY_ANSI_V) {
        tracing::warn!(target: "dictation", "the paste keys cannot be pressed: {error}");
        // The text stays for the person to paste: plainly, as any copy.
        let _ = write_plain(&pasteboard, text);
        return Outcome::NoPermission;
    }
    let spawned = thread::Builder::new().name("dictation-clipboard".into()).spawn(move || {
        thread::sleep(PLAIN_WAIT);
        let pasteboard = NSPasteboard::generalPasteboard();
        if pasteboard.changeCount() == count {
            restore(&pasteboard, &saved);
        }
    });
    if spawned.is_err() {
        tracing::warn!(target: "dictation", "no thread to give the clipboard back: the text stays in it");
        return Outcome::InsertedKept;
    }
    Outcome::Inserted
}

// --- The main thread -----------------------------------------------------------------------------------------------

/// What came of work sent to the main thread.
enum Main<R> {
    Done(R),
    /// The main thread did not take it (no loop runs, or it is busy): nothing of it ran.
    Absent,
    /// It began but did not finish in time.
    Late,
}

const WAITING: u8 = 0;
const RUNNING: u8 = 1;
const GIVEN_UP: u8 = 2;

/// Runs `work` on the main thread and waits for it: at once when already there.
fn on_main<R: Send + 'static>(wait: Duration, work: impl FnOnce() -> R + Send + 'static) -> Main<R> {
    if MainThreadMarker::new().is_some() {
        return Main::Done(work());
    }
    if !main_loop_runs() {
        return Main::Absent;
    }
    let (sender, receiver) = mpsc::sync_channel(1);
    let claim = Arc::new(AtomicU8::new(WAITING));
    let claimed = claim.clone();
    DispatchQueue::main().exec_async(move || {
        if claimed.compare_exchange(WAITING, RUNNING, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            let _ = sender.send(work());
        }
    });
    if let Ok(result) = receiver.recv_timeout(wait) {
        return Main::Done(result);
    }
    if claim.compare_exchange(WAITING, GIVEN_UP, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        return Main::Absent;
    }
    // It began just now: it finishes soon.
    receiver.recv_timeout(MAIN_FINISH).map(Main::Done).unwrap_or(Main::Late)
}

/// Runs `work` on the main thread later, or here when no main loop runs.
fn on_main_later(work: impl FnOnce() + Send + 'static) {
    if main_loop_runs() {
        DispatchQueue::main().exec_async(work);
    } else {
        work();
    }
}

/// Whether the main thread runs its loop: the promise is served there, and work sent there gets done.
fn main_loop_runs() -> bool {
    CFRunLoop::main().is_some_and(|main| main.current_mode().is_some())
}

// --- The keys -------------------------------------------------------------------------------------------------------

/// The key for ⌘V, looked up on the main thread when it answers in time.
fn paste_key() -> CGKeyCode {
    match on_main(KEY_WAIT, key_typing_v) {
        Main::Done(key) => key,
        Main::Absent | Main::Late => KEY_ANSI_V,
    }
}

/// The key that types V while ⌘ is held in the current layout: the V of a US keyboard in most layouts (Russian
/// included), another key in Dvorak; the US V when the layout says nothing. Carbon's input sources answer only on the
/// main thread, which is where this runs.
fn key_typing_v() -> CGKeyCode {
    // kUCKeyActionDisplay, kUCKeyTranslateNoDeadKeysMask, and cmdKey >> 8 as UCKeyTranslate takes the modifiers.
    const DISPLAY: u16 = 3;
    const NO_DEAD_KEYS: u32 = 1;
    const COMMAND: u32 = 1;
    // SAFETY: returns a new (+1) reference or null; released below.
    let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource() };
    if source.is_null() {
        return KEY_ANSI_V;
    }
    // SAFETY: the source is retained; the property key is Carbon's constant. The layout data belongs to the source.
    let layout_data = unsafe { TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) };
    let layout = if layout_data.is_null() {
        ptr::null()
    } else {
        // SAFETY: a CFData owned by the retained source.
        unsafe { CFDataGetBytePtr(layout_data) }
    };
    let found = (!layout.is_null()).then(|| {
        // SAFETY: no arguments.
        let keyboard = u32::from(unsafe { LMGetKbdType() });
        (0..128u16).find(|&key| {
            let mut dead_key_state = 0u32;
            let mut characters = [0u16; 4];
            let mut length = 0usize;
            // SAFETY: the layout stays valid while the source is retained; the outputs are locals of the given sizes.
            let status = unsafe {
                UCKeyTranslate(
                    layout,
                    key,
                    DISPLAY,
                    COMMAND,
                    keyboard,
                    NO_DEAD_KEYS,
                    &mut dead_key_state,
                    characters.len(),
                    &mut length,
                    characters.as_mut_ptr(),
                )
            };
            status == 0 && length == 1 && characters[0] == u16::from(b'v')
        })
    });
    // SAFETY: balances the Copy above.
    unsafe { CFRelease(source) };
    found.flatten().unwrap_or(KEY_ANSI_V)
}

/// ⌘V as keyboard events: ⌘ down, V down and up, ⌘ held a moment, ⌘ up.
fn press_paste(v: CGKeyCode) -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
    let source = source.as_deref();
    post_key(source, KEY_COMMAND, true, CGEventFlags::MaskCommand)?;
    let pressed = post_key(source, v, true, CGEventFlags::MaskCommand)
        .and_then(|()| post_key(source, v, false, CGEventFlags::MaskCommand));
    thread::sleep(CHORD_HOLD);
    let released = post_key(source, KEY_COMMAND, false, CGEventFlags::empty());
    pressed.and(released)
}

fn post_key(source: Option<&CGEventSource>, key: CGKeyCode, down: bool, flags: CGEventFlags) -> Result<(), String> {
    let event = CGEvent::new_keyboard_event(source, key, down).ok_or("a keyboard event cannot be made")?;
    CGEvent::set_flags(Some(&event), flags);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    Ok(())
}

/// Types the text as keyboard events that carry characters, whatever the layout.
pub(super) fn type_text(text: &str) -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
    for piece in classify::utf16_pieces(text, TYPING_PIECE) {
        for down in [true, false] {
            let event =
                CGEvent::new_keyboard_event(source.as_deref(), 0, down).ok_or("a keyboard event cannot be made")?;
            CGEvent::set_flags(Some(&event), CGEventFlags::empty());
            // SAFETY: the pointer and the length are those of `piece`, which outlives the call.
            unsafe { CGEvent::keyboard_set_unicode_string(Some(&event), piece.len() as _, piece.as_ptr()) };
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        }
        thread::sleep(TYPING_PAUSE);
    }
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
