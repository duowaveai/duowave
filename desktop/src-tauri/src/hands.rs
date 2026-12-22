//! «Управление экраном»'s own hands in the app (docs/plans/touch-ux.md): the guard of presses («C», item 3), and the
//! keys and the wheel of instant commands (item 6).
//!
//! The guard is an event tap of this app's session. While a work acts, every mouse button and key that one of the
//! app's child processes posts (Dexter's client) stops here first: the element under it is read through
//! Accessibility, within 100 ms, and `guard::verdict` decides. A held press goes no further, its release with it, and
//! the work hears of it (`held`). The person's own mouse and keys, and DuoWave's own typing, pass untouched; that the
//! person moved the pointer is only noted (`pointer_moved`), the sign of their take when Dexter's session ends without
//! saying it. Off between works: the tap is disabled, nothing is read.
//!
//! Instant keys go by key codes, whatever the keyboard's layout; the wheel by lines at the pointer.

#[cfg(target_os = "macos")]
pub use mac::{guard, held, keys_held, pointer_moved, press_keys, scroll};

#[cfg(not(target_os = "macos"))]
mod elsewhere {
    use duowave::computer::touch::guard::Held;

    pub fn guard(_guard: Option<bool>) {}
    pub fn held() -> Vec<Held> {
        Vec::new()
    }
    pub fn pointer_moved() -> bool {
        false
    }
    pub fn keys_held(_keys: &str) -> Option<Held> {
        None
    }
    pub fn press_keys(_keys: &str) -> Result<(), String> {
        Err("Only a Mac has these hands.".into())
    }
    pub fn scroll(_notches: i32) -> Result<(), String> {
        Err("Only a Mac has these hands.".into())
    }
}

#[cfg(not(target_os = "macos"))]
#[allow(unused_imports)]
pub use elsewhere::{guard, held, keys_held, pointer_moved, press_keys, scroll};

#[cfg(target_os = "macos")]
mod mac {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, Ordering};
    use std::sync::{Arc, Mutex, Once};

    use core_foundation::base::{CFGetTypeID, CFRelease, CFTypeRef, TCFType};
    use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop};
    use core_foundation::string::{CFString, CFStringGetTypeID, CFStringRef};
    use core_graphics::event::{
        CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType,
        CGKeyCode, CallbackResult, EventField, ScrollEventUnit,
    };
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    use duowave::computer::touch::guard::{self, Element, Held, Press, Words};

    const OFF: u8 = 0;
    const CLOSED: u8 = 1;
    const OPEN: u8 = 2;
    /// How long an app may take to say what is under the press.
    const AX_WAIT: f32 = 0.1;
    /// How many parents up a press looks for the button it is in (a link's text, a button's label).
    const PARENTS: usize = 3;

    static STATE: AtomicU8 = AtomicU8::new(OFF);
    static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());
    static WORDS: Mutex<Option<Arc<Words>>> = Mutex::new(None);
    /// A held mouse-down: its release is dropped too, so the app sees no click at all.
    static DROP_UP: AtomicBool = AtomicBool::new(false);
    /// The tap's port, to enable it, disable it, and enable it again after macOS turned it off for a slow answer.
    static TAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static STARTED: Once = Once::new();
    /// Whether a process is one of this app's children, by pid: asked once each.
    static CHILDREN: Mutex<Option<HashMap<i64, bool>>> = Mutex::new(None);
    /// The person moved the pointer, scrolled or pressed a mouse button outside DuoWave's windows since
    /// `pointer_moved` looked last (fix 24 of docs/plans/continuous-talk-b9-fixes.md).
    static POINTER: AtomicBool = AtomicBool::new(false);

    fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXUIElementCreateSystemWide() -> CFTypeRef;
        fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
        fn AXUIElementCopyElementAtPosition(element: CFTypeRef, x: f32, y: f32, out: *mut CFTypeRef) -> i32;
        fn AXUIElementCopyAttributeValue(element: CFTypeRef, attribute: CFStringRef, out: *mut CFTypeRef) -> i32;
        fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
        fn AXUIElementGetPid(element: CFTypeRef, pid: *mut i32) -> i32;
        fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    }

    /// The guard: Some(false) closed, Some(true) open, None off.
    pub fn guard(state: Option<bool>) {
        let state = match state {
            None => OFF,
            Some(false) => CLOSED,
            Some(true) => OPEN,
        };
        if state != OFF {
            *locked(&WORDS) = Some(Arc::new(Words::of_packs()));
            STARTED.call_once(start);
        }
        let before = STATE.swap(state, Ordering::SeqCst);
        if before == OFF && state != OFF {
            locked(&HELD).clear();
            DROP_UP.store(false, Ordering::SeqCst);
        }
        let tap = TAP.load(Ordering::SeqCst);
        if !tap.is_null() {
            // SAFETY: the tap's port lives as long as the app: its thread never ends.
            unsafe { CGEventTapEnable(tap, state != OFF) };
        }
    }

    /// The presses held since the last call.
    pub fn held() -> Vec<Held> {
        std::mem::take(&mut *locked(&HELD))
    }

    /// Whether the person used the pointer since the last call, while a work acted.
    pub fn pointer_moved() -> bool {
        POINTER.swap(false, Ordering::SeqCst)
    }

    /// Whether an instant command's keys would be held: the app in front and its focused field.
    pub fn keys_held(keys: &str) -> Option<Held> {
        let words = Words::of_packs();
        let (focused, app) = focused();
        guard::verdict(
            &Press::Keys {
                combo: keys.to_string(),
                focused,
                app,
            },
            &words,
            false,
        )
    }

    /// The tap, on a thread of its own with its run loop.
    fn start() {
        let spawned = std::thread::Builder::new().name("touch-guard".into()).spawn(|| {
            let interest = vec![
                CGEventType::LeftMouseDown,
                CGEventType::LeftMouseUp,
                CGEventType::RightMouseDown,
                CGEventType::RightMouseUp,
                CGEventType::KeyDown,
                // Only noted for the person, never held: whether they took the mouse.
                CGEventType::MouseMoved,
                CGEventType::LeftMouseDragged,
                CGEventType::RightMouseDragged,
                CGEventType::ScrollWheel,
            ];
            let tap = CGEventTap::new(
                CGEventTapLocation::Session,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                interest,
                on_event,
            );
            let Ok(tap) = tap else {
                eprintln!("the guard of presses has no event tap: macOS refused it");
                return;
            };
            let Ok(source) = tap.mach_port().create_runloop_source(0) else {
                eprintln!("the guard of presses has no run loop source");
                return;
            };
            CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
            TAP.store(tap.mach_port().as_concrete_TypeRef() as *mut c_void, Ordering::SeqCst);
            // SAFETY: the port is the tap's, alive while this thread runs its loop.
            unsafe { CGEventTapEnable(TAP.load(Ordering::SeqCst), STATE.load(Ordering::SeqCst) != OFF) };
            CFRunLoop::run_current();
            drop(tap);
        });
        if let Err(error) = spawned {
            eprintln!("the guard of presses did not start: {error}");
        }
    }

    fn on_event(_proxy: *const c_void, kind: CGEventType, event: &CGEvent) -> CallbackResult {
        if matches!(
            kind,
            CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
        ) {
            let tap = TAP.load(Ordering::SeqCst);
            if !tap.is_null() && STATE.load(Ordering::SeqCst) != OFF {
                // SAFETY: as in `guard`.
                unsafe { CGEventTapEnable(tap, true) };
            }
            return CallbackResult::Keep;
        }
        let state = STATE.load(Ordering::SeqCst);
        if state == OFF {
            return CallbackResult::Keep;
        }
        let pid = event.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID);
        if !child(pid) {
            if pid != i64::from(std::process::id()) && persons_pointer(kind, event) {
                POINTER.store(true, Ordering::SeqCst);
            }
            return CallbackResult::Keep;
        }
        if matches!(kind, CGEventType::LeftMouseUp | CGEventType::RightMouseUp) {
            return if DROP_UP.swap(false, Ordering::SeqCst) {
                CallbackResult::Drop
            } else {
                CallbackResult::Keep
            };
        }
        let press = match kind {
            CGEventType::LeftMouseDown | CGEventType::RightMouseDown => {
                let at = event.location();
                if own_area(at.x, at.y) {
                    Press::OwnWindow
                } else {
                    Press::Mouse(element_at(at.x as f32, at.y as f32))
                }
            }
            CGEventType::KeyDown => {
                let code = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as CGKeyCode;
                let (focused, app) = focused();
                Press::Keys {
                    combo: combo_of(code, event.get_flags()),
                    focused,
                    app,
                }
            }
            _ => return CallbackResult::Keep,
        };
        let Some(words) = locked(&WORDS).clone() else {
            return CallbackResult::Keep;
        };
        match guard::verdict(&press, &words, state == OPEN) {
            None => {
                // The ring by the pointer flashes on every press that goes through (layer.rs).
                if matches!(press, Press::Mouse(_)) {
                    crate::layer::flash();
                }
                CallbackResult::Keep
            }
            Some(held) => {
                if matches!(press, Press::Mouse(_)) {
                    DROP_UP.store(true, Ordering::SeqCst);
                }
                locked(&HELD).push(held);
                CallbackResult::Drop
            }
        }
    }

    /// Whether an event of the person's own is their pointer: a move, a drag, a scroll, a press outside DuoWave's own
    /// windows (the island's «Стоп» is not a take).
    fn persons_pointer(kind: CGEventType, event: &CGEvent) -> bool {
        match kind {
            CGEventType::MouseMoved
            | CGEventType::LeftMouseDragged
            | CGEventType::RightMouseDragged
            | CGEventType::ScrollWheel => true,
            CGEventType::LeftMouseDown | CGEventType::RightMouseDown => {
                let at = event.location();
                !own_area(at.x, at.y)
            }
            _ => false,
        }
    }

    /// Whether a point, in points of the desktop, is where one of DuoWave's own windows takes the mouse now.
    fn own_area(x: f64, y: f64) -> bool {
        crate::strip::takes_mouse_at(x, y) || crate::layer::takes_mouse_at(x, y)
    }

    /// Whether `pid` is one of this app's children or theirs (Dexter's client, its server): never the app itself,
    /// whose typing is dictation's, never the person's hardware.
    fn child(pid: i64) -> bool {
        let me = i64::from(std::process::id());
        if pid <= 1 || pid == me {
            return false;
        }
        let mut known = locked(&CHILDREN);
        let known = known.get_or_insert_with(HashMap::new);
        if let Some(is) = known.get(&pid) {
            return *is;
        }
        let mut at = pid;
        let mut is = false;
        for _ in 0..16 {
            match parent_of(at) {
                Some(parent) if parent == me => {
                    is = true;
                    break;
                }
                Some(parent) if parent > 1 => at = parent,
                _ => break,
            }
        }
        if known.len() > 256 {
            known.clear();
        }
        known.insert(pid, is);
        is
    }

    fn parent_of(pid: i64) -> Option<i64> {
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        // SAFETY: the buffer is a proc_bsdinfo of the size given.
        let got = unsafe {
            libc::proc_pidinfo(
                pid as i32,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                size,
            )
        };
        (got == size).then_some(i64::from(info.pbi_ppid))
    }

    /// A Core Foundation object this module owns.
    struct Owned(CFTypeRef);

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: created or copied here, released once.
            unsafe { CFRelease(self.0) };
        }
    }

    fn system() -> Option<Owned> {
        // SAFETY: a new reference, released by `Owned`.
        let wide = unsafe { AXUIElementCreateSystemWide() };
        (!wide.is_null()).then(|| {
            unsafe { AXUIElementSetMessagingTimeout(wide, AX_WAIT) };
            Owned(wide)
        })
    }

    fn attribute(element: &Owned, name: &str) -> Option<Owned> {
        let name = CFString::new(name);
        let mut value: CFTypeRef = std::ptr::null();
        // SAFETY: a copied value, released by `Owned`.
        let error = unsafe { AXUIElementCopyAttributeValue(element.0, name.as_concrete_TypeRef(), &mut value) };
        (error == 0 && !value.is_null()).then(|| Owned(value))
    }

    fn text(element: &Owned, name: &str) -> Option<String> {
        let value = attribute(element, name)?;
        // SAFETY: a CFString by its type id.
        unsafe {
            if CFGetTypeID(value.0) != CFStringGetTypeID() {
                return None;
            }
            let text = CFString::wrap_under_get_rule(value.0 as CFStringRef).to_string();
            (!text.trim().is_empty()).then(|| text.trim().to_string())
        }
    }

    /// What a person reads on it: its title, else its description, else its value.
    fn name_of(element: &Owned) -> String {
        text(element, "AXTitle")
            .or_else(|| text(element, "AXDescription"))
            .or_else(|| text(element, "AXValue"))
            .unwrap_or_default()
    }

    fn bundle_of(element: &Owned) -> String {
        let mut pid = 0;
        // SAFETY: a plain out parameter.
        if unsafe { AXUIElementGetPid(element.0, &mut pid) } != 0 {
            return String::new();
        }
        bundle_of_pid(pid)
    }

    fn bundle_of_pid(pid: i32) -> String {
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::{AnyClass, AnyObject};
        use objc2_foundation::NSString;
        let Some(class) = AnyClass::get(c"NSRunningApplication") else {
            return String::new();
        };
        // SAFETY: NSRunningApplication's class method and property, as documented.
        unsafe {
            let app: Option<Retained<AnyObject>> = msg_send![class, runningApplicationWithProcessIdentifier: pid];
            let Some(app) = app else { return String::new() };
            let bundle: Option<Retained<NSString>> = msg_send![&*app, bundleIdentifier];
            bundle.map(|bundle| bundle.to_string()).unwrap_or_default()
        }
    }

    /// The element at a point, asked of `of` (the whole screen, or one app).
    fn hit(of: &Owned, x: f32, y: f32) -> Option<Owned> {
        let mut found: CFTypeRef = std::ptr::null();
        // SAFETY: a copied element, released by `Owned`.
        let error = unsafe { AXUIElementCopyElementAtPosition(of.0, x, y, &mut found) };
        if error != 0 || found.is_null() {
            return None;
        }
        unsafe { AXUIElementSetMessagingTimeout(found, AX_WAIT) };
        Some(Owned(found))
    }

    fn pid_of(element: &Owned) -> i32 {
        let mut pid = 0;
        // SAFETY: a plain out parameter.
        if unsafe { AXUIElementGetPid(element.0, &mut pid) } != 0 {
            return 0;
        }
        pid
    }

    /// The app in front, unless it is DuoWave itself.
    fn front_pid() -> Option<i32> {
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::{AnyClass, AnyObject};
        let class = AnyClass::get(c"NSWorkspace")?;
        // SAFETY: NSWorkspace's shared workspace, its front app and its pid, as documented.
        let pid: i32 = unsafe {
            let workspace: Retained<AnyObject> = msg_send![class, sharedWorkspace];
            let app: Option<Retained<AnyObject>> = msg_send![&*workspace, frontmostApplication];
            msg_send![&*app?, processIdentifier]
        };
        (pid > 0 && pid != std::process::id() as i32).then_some(pid)
    }

    /// The element under a press, and the button, link or menu item it is part of. DuoWave's own see-through windows
    /// (the pill, the badge, the border) may lie over the point and answer the screen's question: then the app in
    /// front is asked about the same point, as the press goes through them to it (16.12: «Отправить» was held three
    /// times as DuoWave's, under the badge). DuoWave's own window in front stays DuoWave's.
    fn element_at(x: f32, y: f32) -> Option<Element> {
        let wide = system()?;
        let mut under = hit(&wide, x, y)?;
        if pid_of(&under) == std::process::id() as i32 {
            if let Some(front) = front_pid() {
                // SAFETY: a new reference, released by `Owned`.
                let app = unsafe { AXUIElementCreateApplication(front) };
                if !app.is_null() {
                    let app = Owned(app);
                    unsafe { AXUIElementSetMessagingTimeout(app.0, AX_WAIT) };
                    if let Some(found) = hit(&app, x, y) {
                        under = found;
                    }
                }
            }
        }
        let bundle = bundle_of(&under);
        let own = || Element {
            role: text(&under, "AXRole").unwrap_or_default(),
            name: name_of(&under),
            bundle: bundle.clone(),
            default_button: None,
        };
        let mut at = attribute(&under, "AXParent");
        let mut role = text(&under, "AXRole").unwrap_or_default();
        if guard::pressed_role(&role) {
            return Some(own());
        }
        for _ in 0..PARENTS {
            let Some(parent) = at else { break };
            role = text(&parent, "AXRole").unwrap_or_default();
            if guard::pressed_role(&role) {
                let name = Some(name_of(&parent))
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| name_of(&under));
                return Some(Element {
                    role,
                    name,
                    bundle,
                    default_button: None,
                });
            }
            at = attribute(&parent, "AXParent");
        }
        Some(own())
    }

    /// The focused element with its window's default button, and the app in front.
    fn focused() -> (Option<Element>, String) {
        let Some(wide) = system() else {
            return (None, String::new());
        };
        let Some(field) = attribute(&wide, "AXFocusedUIElement") else {
            return (None, front_bundle());
        };
        let bundle = bundle_of(&field);
        let default_button = attribute(&field, "AXWindow")
            .and_then(|window| attribute(&window, "AXDefaultButton"))
            .map(|button| name_of(&button));
        let element = Element {
            role: text(&field, "AXRole").unwrap_or_default(),
            name: name_of(&field),
            bundle: bundle.clone(),
            default_button,
        };
        (Some(element), bundle)
    }

    fn front_bundle() -> String {
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::{AnyClass, AnyObject};
        use objc2_foundation::NSString;
        let Some(class) = AnyClass::get(c"NSWorkspace") else {
            return String::new();
        };
        // SAFETY: NSWorkspace's shared workspace and its front app, as documented.
        unsafe {
            let workspace: Retained<AnyObject> = msg_send![class, sharedWorkspace];
            let app: Option<Retained<AnyObject>> = msg_send![&*workspace, frontmostApplication];
            let Some(app) = app else { return String::new() };
            let bundle: Option<Retained<NSString>> = msg_send![&*app, bundleIdentifier];
            bundle.map(|bundle| bundle.to_string()).unwrap_or_default()
        }
    }

    /// Key codes by name (ANSI positions: the same keys on any layout).
    const KEYS: [(&str, CGKeyCode); 17] = [
        ("return", 36),
        ("escape", 53),
        ("tab", 48),
        ("space", 49),
        ("backspace", 51),
        ("up", 126),
        ("down", 125),
        ("left", 123),
        ("right", 124),
        ("[", 33),
        ("]", 30),
        ("r", 15),
        ("t", 17),
        ("f", 3),
        ("=", 24),
        ("-", 27),
        ("z", 6),
    ];
    /// Keys the guard names that instant commands do not press.
    const NAMED: [(&str, CGKeyCode); 3] = [("return", 76), ("d", 2), ("delete", 117)];
    const MODIFIERS: [(&str, CGEventFlags); 4] = [
        ("cmd", CGEventFlags::CGEventFlagCommand),
        ("ctrl", CGEventFlags::CGEventFlagControl),
        ("alt", CGEventFlags::CGEventFlagAlternate),
        ("shift", CGEventFlags::CGEventFlagShift),
    ];

    /// A key as the guard's rules name it: `cmd+shift+d`, `return`.
    fn combo_of(code: CGKeyCode, flags: CGEventFlags) -> String {
        let key = KEYS
            .iter()
            .chain(NAMED.iter())
            .find(|(_, known)| *known == code)
            .map_or_else(|| format!("key{code}"), |(name, _)| (*name).to_string());
        let mut parts: Vec<String> = MODIFIERS
            .iter()
            .filter(|(_, flag)| flags.contains(*flag))
            .map(|(name, _)| (*name).to_string())
            .collect();
        parts.push(key);
        parts.join("+")
    }

    /// Posts `cmd+shift+tab`-like keys: down and up, with their modifiers.
    pub fn press_keys(keys: &str) -> Result<(), String> {
        let mut flags = CGEventFlags::CGEventFlagNull;
        let mut code = None;
        for part in keys.split('+') {
            match MODIFIERS.iter().find(|(name, _)| *name == part) {
                Some((_, flag)) => flags |= *flag,
                None => code = KEYS.iter().find(|(name, _)| *name == part).map(|(_, code)| *code),
            }
        }
        let code = code.ok_or_else(|| format!("no key code for {keys}"))?;
        for down in [true, false] {
            let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).map_err(|()| "no event source")?;
            let event = CGEvent::new_keyboard_event(source, code, down).map_err(|()| "no key event")?;
            event.set_flags(flags);
            event.post(CGEventTapLocation::HID);
        }
        Ok(())
    }

    /// Lines a wheel notch scrolls.
    const LINES: i32 = 3;

    /// The wheel at the pointer: positive notches scroll down.
    pub fn scroll(notches: i32) -> Result<(), String> {
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).map_err(|()| "no event source")?;
        let event = CGEvent::new_scroll_event(source, ScrollEventUnit::LINE, 1, -notches * LINES, 0, 0)
            .map_err(|()| "no scroll event")?;
        event.post(CGEventTapLocation::HID);
        Ok(())
    }
}
