//! The computer's own player (crates/duowave-brain/src/skills/media/here.rs, docs/plans/radio-and-package-languages.md,
//! A5): the radio, music and tales of a home without a station, or asked of the computer, sound here. The app says the
//! engine's player is there to play, and once something is to sound it opens a hidden window of the panel's own page
//! `/panel/player` on this computer's gateway, which plays it in an `<audio>` and tells the gateway started, ended,
//! failed. An address of its own: the gateway lets this page alone take sound from the stations' addresses. The window
//! stays while the engine runs, so the next play starts at once; another engine, or none, closes it.
//!
//! Sound with no click in it: the webview lets media play by itself (wry's `autoplay`, on by default: WebKit's
//! `mediaTypesRequiringUserActionForPlayback` none, WebView2's `--autoplay-policy=no-user-gesture-required`). HLS:
//! WebKit on the Mac plays it itself; where the page's `<audio>` cannot, it asks the gateway's relay (an MP3 by ffmpeg).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::engine::Gateway;

const LABEL: &str = "player-here";

/// Follows the engine's player: at every start of the engine it says the player is here and watches what it plays.
pub fn follow(app: &AppHandle) {
    let app = app.clone();
    let generation = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        let mut seen: Option<usize> = None;
        loop {
            std::thread::sleep(Duration::from_millis(700));
            let gateway = app.state::<Arc<Gateway>>();
            let core = gateway.app();
            let now = core.as_ref().map(|core| Arc::as_ptr(core) as usize);
            if now == seen {
                continue;
            }
            seen = now;
            // Another engine, or none: the watch of the one before stops, its window goes.
            let mine = generation.fetch_add(1, Ordering::SeqCst) + 1;
            let port = gateway.status().port;
            close_on_main(&app);
            let Some(core) = core else { continue };
            let here = core.skills.here.clone();
            here.set_available(true);
            let mut changes = here.subscribe();
            let (app, generation) = (app.clone(), generation.clone());
            tauri::async_runtime::spawn(async move {
                loop {
                    if generation.load(Ordering::SeqCst) != mine {
                        return;
                    }
                    if changes.borrow_and_update().item.is_some() {
                        open_on_main(&app, port);
                    }
                    if changes.changed().await.is_err() {
                        return;
                    }
                }
            });
        }
    });
}

/// The window on the main thread, not waited for (screen.rs, `show_on_main`).
fn open_on_main(app: &AppHandle, port: u16) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || open(&handle, port));
}

fn close_on_main(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(LABEL) {
            let _ = window.destroy();
        }
    });
}

/// The hidden window of the player's page, once.
fn open(app: &AppHandle, port: u16) {
    if app.get_webview_window(LABEL).is_some() {
        return;
    }
    let Ok(url) = format!("http://127.0.0.1:{port}/panel/player").parse::<Url>() else {
        return;
    };
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("DuoWave")
        .inner_size(320.0, 120.0)
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        // A hidden page keeps its sound and its timers on a Mac (14+); elsewhere a page with sound is not throttled.
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .build();
    if let Err(error) = built {
        app.state::<Arc<Gateway>>()
            .note(&format!("the player's window did not open: {error}"));
    }
}
