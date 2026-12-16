//! The border around the screen while «Управление экраном» holds it (the owner, 16.12: «когда под контроль берём
//! экран … анимацию или рамочку делать, что мы экран видим»): a thin line along the edges of every screen, breathing
//! slowly, from a work's start to its end, amber while a question waits for the person. One window per screen: no
//! frame, see-through, over every window and on every desktop, out of the window cycle, and every click goes through
//! it to the program under it.
//!
//! Plain AppKit: the window's content is an NSBox drawn as a custom box (a border colour, a width, rounded corners
//! like the screen's) and its layer breathes by a Core Animation of its opacity, so nothing is drawn by DuoWave
//! between the frames. The windows ask macOS to stay out of screen captures (`sharingType` none). Dexter takes its
//! frames with ScreenCaptureKit itself, which may draw them all the same: the line is thin and at the very edge,
//! where no button lies.

use duowave::computer::touch::port::Border;

/// Shows the border in its state, or takes it away (None). On the main thread.
#[cfg(target_os = "macos")]
pub fn show(border: Option<Border>) {
    mac::show(border);
}

#[cfg(not(target_os = "macos"))]
pub fn show(_border: Option<Border>) {}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::Mutex;

    use duowave::computer::touch::port::Border;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    /// The line's width in points.
    const WIDTH: f64 = 4.0;
    /// The screen's own corners, roughly: the line follows them.
    const CORNER: f64 = 10.0;
    /// One breath, in seconds, and how far it fades.
    const BREATH: f64 = 1.4;
    const FADED: f32 = 0.35;
    /// NSStatusWindowLevel, as the strip's: above the menu bar, below the screen saver.
    const LEVEL: isize = 25;
    /// canJoinAllSpaces | stationary | ignoresCycle | fullScreenAuxiliary.
    const EVERYWHERE: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
    /// NSWindowStyleMaskBorderless, NSBackingStoreBuffered, NSBoxCustom, NSNoTitle, NSWindowSharingNone.
    const BORDERLESS: usize = 0;
    const BUFFERED: usize = 2;
    const CUSTOM_BOX: usize = 4;
    const NO_TITLE: usize = 0;
    const SHARING_NONE: usize = 0;
    /// NSViewWidthSizable | NSViewHeightSizable.
    const FILLS: usize = 2 | 16;

    /// A window of the border and its box, each held once (+1) by this list.
    struct Shown {
        window: usize,
        line: usize,
    }

    static SHOWN: Mutex<Vec<Shown>> = Mutex::new(Vec::new());

    fn shown() -> std::sync::MutexGuard<'static, Vec<Shown>> {
        SHOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn show(border: Option<Border>) {
        let mut shown = shown();
        let Some(border) = border else {
            for gone in shown.drain(..) {
                // SAFETY: the window and the box this list made and holds; on the main thread.
                unsafe { remove(&gone) };
            }
            return;
        };
        if shown.is_empty() {
            // SAFETY: AppKit's screen list and new windows of this app; on the main thread.
            *shown = unsafe { make() };
        }
        // SAFETY: as above.
        unsafe {
            let colour = colour(border);
            for one in shown.iter() {
                let line = &*(one.line as *const AnyObject);
                let _: () = msg_send![line, setBorderColor: colour];
                let window = &*(one.window as *const AnyObject);
                let _: () = msg_send![window, orderFrontRegardless];
            }
        }
    }

    /// DuoWave's blue while it acts, amber while it waits for an answer.
    unsafe fn colour(border: Border) -> *mut AnyObject {
        let (red, green, blue): (f64, f64, f64) = match border {
            Border::Acting => (0.36, 0.47, 1.0),
            Border::Asking => (1.0, 0.70, 0.16),
        };
        let alpha: f64 = 0.95;
        msg_send![class!(NSColor), colorWithSRGBRed: red, green: green, blue: blue, alpha: alpha]
    }

    /// A window on every screen, its line breathing.
    unsafe fn make() -> Vec<Shown> {
        let mut made = Vec::new();
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        if screens.is_null() {
            return made;
        }
        let count: usize = msg_send![&*screens, count];
        for at in 0..count {
            let screen: *mut AnyObject = msg_send![&*screens, objectAtIndex: at];
            if screen.is_null() {
                continue;
            }
            let frame: NSRect = msg_send![&*screen, frame];
            if let Some(one) = window(frame) {
                made.push(one);
            }
        }
        made
    }

    unsafe fn window(frame: NSRect) -> Option<Shown> {
        let window: *mut AnyObject = msg_send![class!(NSWindow), alloc];
        let window: *mut AnyObject = msg_send![
            window,
            initWithContentRect: frame,
            styleMask: BORDERLESS,
            backing: BUFFERED,
            defer: Bool::NO
        ];
        if window.is_null() {
            return None;
        }
        let w = &*window;
        let clear: *mut AnyObject = msg_send![class!(NSColor), clearColor];
        let _: () = msg_send![w, setReleasedWhenClosed: Bool::NO];
        let _: () = msg_send![w, setOpaque: Bool::NO];
        let _: () = msg_send![w, setBackgroundColor: clear];
        let _: () = msg_send![w, setHasShadow: Bool::NO];
        let _: () = msg_send![w, setIgnoresMouseEvents: Bool::YES];
        let _: () = msg_send![w, setLevel: LEVEL];
        let _: () = msg_send![w, setCollectionBehavior: EVERYWHERE];
        let _: () = msg_send![w, setSharingType: SHARING_NONE];
        let inside = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(frame.size.width, frame.size.height));
        let line: *mut AnyObject = msg_send![class!(NSBox), alloc];
        let line: *mut AnyObject = msg_send![line, initWithFrame: inside];
        if line.is_null() {
            let _: () = msg_send![w, close];
            drop(Retained::from_raw(window));
            return None;
        }
        let l = &*line;
        let _: () = msg_send![l, setBoxType: CUSTOM_BOX];
        let _: () = msg_send![l, setTitlePosition: NO_TITLE];
        let _: () = msg_send![l, setBorderWidth: WIDTH];
        let _: () = msg_send![l, setCornerRadius: CORNER];
        let _: () = msg_send![l, setFillColor: clear];
        let _: () = msg_send![l, setAutoresizingMask: FILLS];
        let _: () = msg_send![w, setContentView: l];
        let _: () = msg_send![l, setWantsLayer: Bool::YES];
        breathe(l);
        Some(Shown {
            window: window as usize,
            line: line as usize,
        })
    }

    /// The line's opacity goes down and back, for ever, by Core Animation.
    unsafe fn breathe(line: &AnyObject) {
        let layer: *mut AnyObject = msg_send![line, layer];
        let Some(animation) = AnyClass::get(c"CABasicAnimation") else {
            return;
        };
        if layer.is_null() {
            return;
        }
        let path: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: c"opacity".as_ptr()];
        let breath: *mut AnyObject = msg_send![animation, animationWithKeyPath: path];
        if breath.is_null() {
            return;
        }
        let b = &*breath;
        let from: *mut AnyObject = msg_send![class!(NSNumber), numberWithFloat: 1.0f32];
        let to: *mut AnyObject = msg_send![class!(NSNumber), numberWithFloat: FADED];
        let _: () = msg_send![b, setFromValue: from];
        let _: () = msg_send![b, setToValue: to];
        let _: () = msg_send![b, setDuration: BREATH];
        let _: () = msg_send![b, setAutoreverses: Bool::YES];
        let _: () = msg_send![b, setRepeatCount: f32::INFINITY];
        let _: () = msg_send![&*layer, addAnimation: b, forKey: path];
    }

    unsafe fn remove(gone: &Shown) {
        let window = &*(gone.window as *const AnyObject);
        let _: () = msg_send![window, orderOut: std::ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![window, close];
        // The list's own holds (+1 from `alloc`/`init`) go.
        drop(Retained::from_raw(gone.window as *mut AnyObject));
        drop(Retained::from_raw(gone.line as *mut AnyObject));
    }
}
