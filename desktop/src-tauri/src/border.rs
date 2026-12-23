//! The border around the screen while «Управление экраном» holds it (the owner, 16.12: «когда под контроль берём
//! экран … анимацию или рамочку делать, что мы экран видим»): a thin line along the edges of every screen, breathing
//! slowly, from a work's start to its end, amber while a question waits for the person. ScreenWave (21.12,
//! docs/plans/screenwave-look.md, decision 2): the line glows softly into the screen, its layer's shadow in its own
//! colour, and turns grey while the work pauses for the person's mouse. One window per screen: no
//! frame, see-through, over every window and on every desktop, out of the window cycle, and every click goes through
//! it to the program under it.
//!
//! On a Mac plain AppKit and Core Animation: the window's content is a view that hosts a layer of DuoWave's own, and in it a
//! shape layer draws the line (a colour, a width, rounded corners like the screen's) and its glow, the shadow of the
//! line's own shape (`shadowPath`): Core Animation draws it without reading the layer's pixels each frame, and AppKit
//! manages none of it. The line breathes by a Core Animation of its opacity, so nothing is drawn by DuoWave between
//! the frames. The windows ask macOS to stay out of screen captures (`sharingType` none). Dexter takes its
//! frames with ScreenCaptureKit itself, which may draw them all the same: the line is thin and at the very edge,
//! where no button lies.
//!
//! On Windows and X11 duowave-screen draws it (`outline`): narrow windows along the edges, in the same colours. On
//! Wayland there is none.

use duowave::computer::touch::port::Border;
use tauri::AppHandle;

/// ScreenWave's blue while it acts, amber while it waits for an answer, grey while it pauses: red, green, blue.
fn colour(border: Border) -> [f64; 3] {
    match border {
        Border::Acting => [0.36, 0.47, 1.0],
        Border::Asking => [1.0, 0.70, 0.16],
        Border::Paused => [0.62, 0.64, 0.68],
    }
}

/// Shows the border in its state, or takes it away (None). On the main thread.
#[cfg(target_os = "macos")]
pub fn show(_app: &AppHandle, border: Option<Border>) {
    mac::show(border);
}

#[cfg(not(target_os = "macos"))]
pub fn show(app: &AppHandle, border: Option<Border>) {
    duowave_screen::outline(border.map(|border| {
        duowave_screen::Outline {
            colour: colour(border).map(|part| (part * 255.0).round() as u8),
            screens: app
                .available_monitors()
                .unwrap_or_default()
                .iter()
                .map(|monitor| duowave_screen::Screen {
                    left: monitor.position().x,
                    top: monitor.position().y,
                    width: monitor.size().width as i32,
                    height: monitor.size().height as i32,
                    scale: monitor.scale_factor(),
                })
                .collect(),
        }
    }));
}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::Mutex;

    use duowave::computer::touch::port::Border;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    /// The line's width in points.
    const WIDTH: f64 = 3.0;
    /// How far the glow reaches into the screen, in points, and how strong it is.
    const GLOW: f64 = 22.0;
    const GLOW_STRENGTH: f32 = 0.9;
    /// The screen's own corners, roughly: the line follows them.
    const CORNER: f64 = 10.0;
    /// One breath, in seconds, and how far it fades.
    const BREATH: f64 = 1.4;
    const FADED: f32 = 0.35;
    /// NSStatusWindowLevel, as the strip's: above the menu bar, below the screen saver.
    const LEVEL: isize = 25;
    /// canJoinAllSpaces | stationary | ignoresCycle | fullScreenAuxiliary.
    const EVERYWHERE: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
    /// NSWindowStyleMaskBorderless, NSBackingStoreBuffered, NSWindowSharingNone.
    const BORDERLESS: usize = 0;
    const BUFFERED: usize = 2;
    const SHARING_NONE: usize = 0;
    /// NSViewWidthSizable | NSViewHeightSizable.
    const FILLS: usize = 2 | 16;

    /// Core Graphics' colour, as AppKit hands it out (`-[NSColor CGColor]`): only passed on to the layer.
    #[repr(C)]
    struct CgColor {
        _opaque: [u8; 0],
    }

    // SAFETY: the encoding Objective-C gives `CGColorRef`.
    unsafe impl objc2::encode::RefEncode for CgColor {
        const ENCODING_REF: objc2::encode::Encoding =
            objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGColor", &[]));
    }

    /// Core Graphics' path: made here, given to the line's layer, which keeps its own hold.
    #[repr(C)]
    struct CgPath {
        _opaque: [u8; 0],
    }

    // SAFETY: the encoding Objective-C gives `CGPathRef`.
    unsafe impl objc2::encode::RefEncode for CgPath {
        const ENCODING_REF: objc2::encode::Encoding =
            objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGPath", &[]));
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPathCreateWithRoundedRect(
            rect: NSRect,
            corner_width: f64,
            corner_height: f64,
            transform: *const std::ffi::c_void,
        ) -> *mut CgPath;
        fn CGPathCreateCopyByStrokingPath(
            path: *const CgPath,
            transform: *const std::ffi::c_void,
            line_width: f64,
            cap: i32,
            join: i32,
            miter_limit: f64,
        ) -> *mut CgPath;
        fn CGPathRelease(path: *mut CgPath);
    }

    /// A window of the border and its line's layer, each held once (+1) by this list.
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
            let cg: *mut CgColor = msg_send![&*colour, CGColor];
            for one in shown.iter() {
                // The line and its glow in one colour; Core Animation fades from the old one.
                let line = &*(one.line as *const AnyObject);
                let _: () = msg_send![line, setStrokeColor: cg];
                let _: () = msg_send![line, setShadowColor: cg];
                let window = &*(one.window as *const AnyObject);
                let _: () = msg_send![window, orderFrontRegardless];
            }
        }
    }

    unsafe fn colour(border: Border) -> *mut AnyObject {
        let [red, green, blue] = super::colour(border);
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
        let view: *mut AnyObject = msg_send![class!(NSView), alloc];
        let view: *mut AnyObject = msg_send![view, initWithFrame: inside];
        let (Some(root_class), Some(line_class)) = (AnyClass::get(c"CALayer"), AnyClass::get(c"CAShapeLayer")) else {
            let _: () = msg_send![w, close];
            drop(Retained::from_raw(window));
            drop(Retained::from_raw(view));
            return None;
        };
        if view.is_null() {
            let _: () = msg_send![w, close];
            drop(Retained::from_raw(window));
            return None;
        }
        let v = &*view;
        // A layer-hosting view: its layer is set before it wants one, and the layers in it are DuoWave's own.
        let root: *mut AnyObject = msg_send![root_class, layer];
        let line: *mut AnyObject = msg_send![line_class, new];
        if root.is_null() || line.is_null() {
            let _: () = msg_send![w, close];
            drop(Retained::from_raw(window));
            drop(Retained::from_raw(view));
            drop(Retained::from_raw(line));
            return None;
        }
        let _: () = msg_send![v, setLayer: root];
        let _: () = msg_send![v, setWantsLayer: Bool::YES];
        let _: () = msg_send![v, setAutoresizingMask: FILLS];
        let _: () = msg_send![w, setContentView: v];
        // The window holds its content view from here.
        drop(Retained::from_raw(view));
        let scale: f64 = msg_send![w, backingScaleFactor];
        let l = &*line;
        shape(l, inside, scale);
        let _: () = msg_send![&*root, addSublayer: l];
        breathe(l);
        Some(Shown {
            window: window as usize,
            line: line as usize,
        })
    }

    /// The line along the screen's edge, inside it, and its glow: the shadow of the line's own outline, with no
    /// offset, so it reaches into the screen (outside it is not seen). Its colour is set with the line's.
    unsafe fn shape(line: &AnyObject, inside: NSRect, scale: f64) {
        let half = WIDTH / 2.0;
        let rect = NSRect::new(
            NSPoint::new(half, half),
            NSSize::new(
                (inside.size.width - WIDTH).max(0.0),
                (inside.size.height - WIDTH).max(0.0),
            ),
        );
        let corner = (CORNER - half).max(0.0);
        let path = CGPathCreateWithRoundedRect(rect, corner, corner, std::ptr::null());
        if path.is_null() {
            return;
        }
        // kCGLineCapButt, kCGLineJoinMiter.
        let outline = CGPathCreateCopyByStrokingPath(path, std::ptr::null(), WIDTH, 0, 0, 10.0);
        let _: () = msg_send![line, setFrame: inside];
        let _: () = msg_send![line, setContentsScale: scale];
        let _: () = msg_send![line, setPath: path];
        let _: () = msg_send![line, setFillColor: std::ptr::null_mut::<CgColor>()];
        let _: () = msg_send![line, setLineWidth: WIDTH];
        let _: () = msg_send![line, setShadowRadius: GLOW];
        let _: () = msg_send![line, setShadowOpacity: GLOW_STRENGTH];
        let _: () = msg_send![line, setShadowOffset: NSSize::new(0.0, 0.0)];
        if !outline.is_null() {
            let _: () = msg_send![line, setShadowPath: outline];
            CGPathRelease(outline);
        }
        CGPathRelease(path);
    }

    /// The line's opacity goes down and back, for ever, by Core Animation.
    unsafe fn breathe(line: &AnyObject) {
        let Some(animation) = AnyClass::get(c"CABasicAnimation") else {
            return;
        };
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
        let _: () = msg_send![line, addAnimation: b, forKey: path];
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
