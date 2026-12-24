//! Small pictures of the results only a browser can draw: a page, a connection's window, a widget
//! (crates/duowave-brain/src/talk/result_shots.rs, docs/plans/task-threads.md, section 17). The hub says what to take;
//! the app opens a window nobody sees, as wide as a phone, with the panel's page `#/shot/<ticket>`, waits until that page
//! says it is drawn, takes the picture of the web view and gives it back. One at a time, a window for each: what a page
//! left behind is not there for the next one.
//!
//! **The window** is signed in as nobody and keeps nothing (`incognito`). It must be drawn though it is not seen, and
//! each system has its own way: on a Mac and on Windows it stands far outside every screen, on Linux, where a window does
//! not choose its place, the web view is moved into a window GTK draws in memory. A picture that comes out empty is not
//! kept, so where a way does not work a result has its kind's mark, as before.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use duowave::talk::result_shots::{Word, TALL, WIDE};
use duowave::talk::results::Results;
use duowave::utils::preview::Taken;
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::{AppHandle, LogicalPosition, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::engine::Gateway;

/// In every frame of the window, before its own code.
const FRAMES: &str = include_str!("shot_frames.js");
/// Outside every screen.
const FAR: f64 = -20_000.0;
/// How long the page may draw: it gives up by itself before that (shot.tsx, `MOST_MS`).
const DRAWS: Duration = Duration::from_secs(20);
/// How long the window may open, and the system take the picture.
const OPENS: Duration = Duration::from_secs(10);
/// Between two pictures: the computer has other things to do.
const BETWEEN: Duration = Duration::from_millis(1500);

/// Takes what the running engine asks for, one after another.
pub fn follow(app: &AppHandle) {
    let app = app.clone();
    let looks = move || loop {
        let gateway = app.state::<Arc<Gateway>>();
        let results = gateway.app().and_then(|core| core.talk.results().cloned());
        let Some(results) = results else {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        // An engine that stopped is held for this long at most.
        let Some(ticket) = results.next_shot(Duration::from_secs(1)) else {
            continue;
        };
        take(&app, &results, &ticket);
        std::thread::sleep(BETWEEN);
    };
    if let Err(error) = std::thread::Builder::new().name("small pictures".into()).spawn(looks) {
        eprintln!("no small pictures of results: {error}");
    }
}

fn take(app: &AppHandle, results: &Results, ticket: &str) {
    let port = app.state::<Arc<Gateway>>().status().port;
    let missed = |why: &str| {
        results.shot_missed(ticket);
        app.state::<Arc<Gateway>>()
            .note(&format!("a result's small picture was not taken: {why}"));
    };
    let window = match open(app, port, ticket) {
        Ok(window) => window,
        Err(why) => return missed(&why),
    };
    match results.shot_word(ticket, DRAWS) {
        Word::Drawn(tall) => match picture(&window) {
            // It says itself that it was missed.
            Ok(taken) => {
                if let Err(why) = results.shot_taken(ticket, taken, tall) {
                    app.state::<Arc<Gateway>>()
                        .note(&format!("a result's small picture was not kept: {why}"));
                }
            }
            Err(why) => missed(&why),
        },
        Word::Nothing => results.shot_nothing(ticket),
        Word::Failed => missed("it was not drawn"),
    }
    let _ = app.run_on_main_thread(move || {
        let _ = window.destroy();
    });
}

/// The window with the page of this ticket, drawn and not seen.
fn open(app: &AppHandle, port: u16, ticket: &str) -> Result<WebviewWindow, String> {
    static OPENED: AtomicU32 = AtomicU32::new(0);
    let url = format!("http://127.0.0.1:{port}/panel/#/shot/{ticket}");
    let url = url.parse::<Url>().map_err(|error| error.to_string())?;
    let label = format!("shot-{}", OPENED.fetch_add(1, Ordering::Relaxed));
    let (told, hears) = mpsc::channel();
    let handle = app.clone();
    let opens = move || {
        let builder = WebviewWindowBuilder::new(&handle, label, WebviewUrl::External(url))
            .title("DuoWave")
            .inner_size(WIDE.into(), TALL.into())
            .position(FAR, FAR)
            .decorations(false)
            .resizable(false)
            .shadow(false)
            // Only Windows draws no web view of a window that is not shown; it is shown far away.
            .visible(cfg!(windows))
            .focused(false)
            .focusable(false)
            .skip_taskbar(true)
            .incognito(true)
            .background_throttling(BackgroundThrottlingPolicy::Disabled)
            .initialization_script_for_all_frames(FRAMES);
        // Always the light look: a picture does not change with the hour. On Linux the theme is the whole app's.
        #[cfg(not(target_os = "linux"))]
        let builder = builder.theme(Some(tauri::Theme::Light));
        let built = builder.build().map_err(|error| error.to_string()).and_then(|window| {
            two_to_one(&window)
                .and_then(|()| drawn_unseen(&window))
                .map(|()| window)
        });
        let _ = told.send(built);
    };
    app.run_on_main_thread(opens).map_err(|error| error.to_string())?;
    hears
        .recv_timeout(OPENS)
        .map_err(|_| "its window did not open".to_string())?
}

/// Two pixels to one on a plain screen too, for a phone's is sharp.
fn two_to_one(window: &WebviewWindow) -> Result<(), String> {
    if window.scale_factor().is_ok_and(|scale| scale >= 1.5) {
        return Ok(());
    }
    let size = tauri::LogicalSize::new(WIDE * 2, TALL * 2);
    window
        .set_size(size)
        .and_then(|()| window.set_zoom(2.0))
        .map_err(|error| error.to_string())?;
    window
        .set_position(LogicalPosition::new(FAR, FAR))
        .map_err(|error| error.to_string())
}

/// Told the picture, or why there is none.
type Told = mpsc::Sender<Result<Taken, String>>;

/// The picture of the window as it is now.
fn picture(window: &WebviewWindow) -> Result<Taken, String> {
    let (told, hears) = mpsc::channel::<Result<Taken, String>>();
    window
        .with_webview(move |webview| system::picture(&webview, told))
        .map_err(|error| error.to_string())?;
    hears
        .recv_timeout(OPENS)
        .map_err(|_| "the system gave no picture".to_string())?
}

fn drawn_unseen(window: &WebviewWindow) -> Result<(), String> {
    window
        .with_webview(|webview| system::drawn_unseen(&webview))
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
mod system {
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send, sel};
    use objc2_foundation::{NSData, NSDictionary, NSError, NSPoint};
    use tauri::webview::PlatformWebview;

    use super::{Taken, Told, FAR};

    /// On every desk, not among the windows Mission Control and Cmd+` go through, and beside a program in full screen.
    const APART: usize = 1 | 1 << 4 | 1 << 6 | 1 << 8;
    /// `NSBitmapImageFileTypePNG`.
    const PNG: usize = 4;

    /// WebKit stops drawing a window it takes for covered, one outside the screens too. It has a switch for that, and the
    /// window is put behind all others where no screen is.
    pub fn drawn_unseen(webview: &PlatformWebview) {
        // SAFETY: the window's own web view and window, alive while they are asked, on the main thread; the switch is
        // asked for first.
        unsafe {
            let (view, window) = (
                webview.inner().cast::<AnyObject>(),
                webview.ns_window().cast::<AnyObject>(),
            );
            let (Some(view), Some(window)) = (view.as_ref(), window.as_ref()) else {
                return;
            };
            let covered = sel!(_setWindowOcclusionDetectionEnabled:);
            let knows: bool = msg_send![view, respondsToSelector: covered];
            if knows {
                let _: () = msg_send![view, _setWindowOcclusionDetectionEnabled: Bool::NO];
            }
            let _: () = msg_send![window, setCollectionBehavior: APART];
            let _: () = msg_send![window, setIgnoresMouseEvents: Bool::YES];
            let _: () = msg_send![window, setFrameOrigin: NSPoint::new(FAR, FAR)];
            let _: () = msg_send![window, orderBack: std::ptr::null::<AnyObject>()];
        }
    }

    pub fn picture(webview: &PlatformWebview, told: Told) {
        let taken = RcBlock::new(move |image: *mut AnyObject, error: *mut NSError| {
            // SAFETY: WebKit gives the picture or the reason there is none, each alive for this call.
            let made = match unsafe { (image.as_ref(), error.as_ref()) } {
                (Some(image), _) => png(image).ok_or_else(|| "the picture has no PNG".to_string()),
                (None, why) => Err(why.map_or_else(String::new, |why| why.localizedDescription().to_string())),
            };
            let _ = told.send(made.map(Taken::File));
        });
        // SAFETY: the window's own web view, alive while it is asked, on the main thread; WebKit copies the block.
        unsafe {
            let Some(view) = webview.inner().cast::<AnyObject>().as_ref() else {
                return;
            };
            let all = std::ptr::null::<AnyObject>();
            let _: () = msg_send![view, takeSnapshotWithConfiguration: all, completionHandler: &*taken];
        }
    }

    fn png(image: &AnyObject) -> Option<Vec<u8>> {
        // SAFETY: AppKit's own calls with every argument given.
        unsafe {
            let tiff: Option<Retained<NSData>> = msg_send![image, TIFFRepresentation];
            let pixels: Option<Retained<AnyObject>> = msg_send![class!(NSBitmapImageRep), imageRepWithData: &*tiff?];
            let none = NSDictionary::<AnyObject, AnyObject>::new();
            let png: Option<Retained<NSData>> = msg_send![&*pixels?, representationUsingType: PNG, properties: &*none];
            Some(png?.to_vec())
        }
    }
}

#[cfg(windows)]
mod system {
    use tauri::webview::PlatformWebview;
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::core::Result;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};

    use super::{Taken, Told};

    /// The window is shown, far away.
    pub fn drawn_unseen(_: &PlatformWebview) {}

    pub fn picture(webview: &PlatformWebview, told: Told) {
        let failed = told.clone();
        // SAFETY: the window's own web view, on its thread; the stream lives until the picture is read out of it.
        let asked = unsafe {
            (|| -> Result<()> {
                let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
                let written = stream.clone();
                let done = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                    let bytes = result.and_then(|()| read(&written));
                    let _ = told.send(bytes.map(Taken::File).map_err(|error| error.message()));
                    Ok(())
                }));
                let format = COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
                webview
                    .controller()
                    .CoreWebView2()?
                    .CapturePreview(format, &stream, &done)
            })()
        };
        if let Err(error) = asked {
            let _ = failed.send(Err(error.message()));
        }
    }

    unsafe fn read(stream: &IStream) -> Result<Vec<u8>> {
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let (mut bytes, mut part) = (Vec::new(), [0u8; 64 * 1024]);
        loop {
            let mut got = 0;
            stream
                .Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut got))
                .ok()?;
            if got == 0 {
                return Ok(bytes);
            }
            bytes.extend_from_slice(&part[..got as usize]);
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use gtk::cairo::{Format, ImageSurface};
    use gtk::prelude::*;
    use tauri::webview::PlatformWebview;
    use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};

    use super::{Taken, Told, TALL, WIDE};

    /// From the app's window, which stays hidden, into one that GTK draws in memory; it goes with the web view.
    pub fn drawn_unseen(webview: &PlatformWebview) {
        let view = webview.inner();
        let Some(box_) = view
            .parent()
            .and_then(|parent| parent.downcast::<gtk::Container>().ok())
        else {
            return;
        };
        box_.remove(&view);
        let unseen = gtk::OffscreenWindow::new();
        unseen.set_default_size(WIDE as i32 * 2, TALL as i32 * 2);
        unseen.add(&view);
        unseen.show_all();
    }

    pub fn picture(webview: &PlatformWebview, told: Told) {
        let none = gtk::gio::Cancellable::NONE;
        webview
            .inner()
            .snapshot(SnapshotRegion::Visible, SnapshotOptions::NONE, none, move |taken| {
                let taken = taken.map_err(|error| error.to_string());
                let _ = told.send(taken.and_then(|surface| pixels(&surface).map_err(|error| error.to_string())));
            });
    }

    /// Cairo's pixels are four bytes in the computer's own order, the colours made darker by how see-through they are.
    fn pixels(surface: &gtk::cairo::Surface) -> Result<Taken, Box<dyn std::error::Error>> {
        let (_, _, wide, tall) = {
            let context = gtk::cairo::Context::new(surface)?;
            context.clip_extents()?
        };
        let mut plain = ImageSurface::create(Format::ARgb32, wide as i32, tall as i32)?;
        {
            let context = gtk::cairo::Context::new(&plain)?;
            context.set_source_surface(surface, 0.0, 0.0)?;
            context.paint()?;
        }
        let (width, height, row) = (plain.width() as usize, plain.height() as usize, plain.stride() as usize);
        let data = plain.data()?;
        let mut rgba = Vec::with_capacity(width * height * 4);
        for line in data.chunks(row).take(height) {
            for pixel in line[..width * 4].as_chunks::<4>().0 {
                let [alpha, red, green, blue] = u32::from_ne_bytes(*pixel).to_be_bytes();
                let whole = |of: u8| (u32::from(of) * 255 / u32::from(alpha.max(1))).min(255) as u8;
                rgba.extend([whole(red), whole(green), whole(blue), alpha]);
            }
        }
        Ok(Taken::Pixels {
            width: width as u32,
            height: height as u32,
            rgba,
        })
    }
}
