// The desktop app: the gateway (the Rust engine, in this process), its panel in a window, a tray icon to run it all.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// The working folder inside an AppImage: links that keep WebKit's way to its helper programs (Linux).
#[cfg(any(target_os = "linux", all(unix, test)))]
mod appimage;
// The computer's own ear and voice on a Mac (docs/plans/audio-interface-3.md, «К3»).
#[cfg(target_os = "macos")]
mod audio_port;
mod awake;
mod border;
// Other people's pages inside the windows: the ways out of them that only the app can close.
mod closed_pages;
// Dictation's hands: the key, the microphone, the field and the paste (docs/plans/dictation.md).
mod dictation;
mod engine;
mod envfile;
mod floats;
// The guide window beside System Settings («Разрешения», docs/plans/permissions.md).
#[cfg(target_os = "macos")]
mod guide;
mod hands;
// The layer over the screen while «Управление экраном» acts: the badge and the question in place.
mod layer;
// The key «Сказать» from any program («К4»).
mod hotkey;
// The computer's own ear and voice on Windows and Linux (and on a Mac with DUOWAVE_PC_PORT, to try it).
mod lang;
mod pc_port;
// Call notes' ears: the microphone and what the computer plays (docs/plans/hearing-core-and-apps.md, stage 3).
mod meetings;
// «Разрешения»: the microphone as the system sees it, the guide window (docs/plans/permissions.md).
mod permissions;
// The dictation pill at the top of the screen (docs/plans/dictation.md, Д7).
mod pill;
mod place;
mod player;
mod screen;
mod shots;
mod sounds;
mod spot;
// The strip over the windows while a talk goes on («К8»).
mod strip;
// «Управление экраном»: «Запись экрана», the strip while a work acts, its own key (docs/plans/touch.md).
mod touch;
mod updates;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::{Gateway, Paths, Phase, Status};
use lang::t;
use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{
    AppHandle, DragDropEvent, Manager, RunEvent, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry,
};
#[cfg(target_os = "macos")]
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

/// Passed by the login item: the app starts in the tray, without the window.
const AUTOSTART_ARG: &str = "--autostart";
/// Another data folder (a test, a portable copy); the log then goes to its logs/.
const DATA_DIR_ENV: &str = "DUOWAVE_DATA_DIR";
pub(crate) const WINDOW: &str = "main";
/// The project's site: the tray's «Сайт DuoWave» opens it in the browser (the panel's «Powered by DuoWave» too).
const SITE_URL: &str = "https://duowave.ai";
/// The splash page while the gateway is not up (the app's own files).
const SPLASH_URL: &str = if cfg!(windows) {
    "http://tauri.localhost/index.html"
} else {
    "tauri://localhost/index.html"
};

static QUITTING: AtomicBool = AtomicBool::new(false);

/// The folder a person picked in the system's window, when they picked one (the gateway's `files::routes::Picker`).
type Picked = std::pin::Pin<Box<dyn std::future::Future<Output = Option<PathBuf>> + Send>>;

struct Tray {
    icon: TrayIcon<Wry>,
    menu: Menu<Wry>,
    status: MenuItem<Wry>,
    autostart: CheckMenuItem<Wry>,
    keep_awake: CheckMenuItem<Wry>,
    /// The items that only hold words: said anew when the language becomes known.
    words: Vec<(MenuItem<Wry>, &'static str, &'static str)>,
}

fn main() {
    // The worker of the agent's Linux machine (the gateway's own_agent/worker.rs): first of all, as its fence takes a
    // process of one thread.
    #[cfg(target_os = "linux")]
    if let Some(ended) = duowave::computer::agent_machine_worker() {
        std::process::exit(ended);
    }
    // A recognition worker of the gateway in this app (the gateway's src/speech/asr/local): this same program started
    // with `--asr-worker`. Nothing else starts in it — no window, no tray, no second-instance check.
    if duowave::speech::asr::local::is_worker_invocation() {
        std::process::exit(duowave::speech::asr::local::run_worker());
    }
    let context = tauri::generate_context!();
    // Set before any thread starts. The engine reads this process's own environment for what it passes to the
    // programs it starts (its model servers, the voice lab: DATA_DIR and the .env there) and for who manages it, as
    // the Node sidecar had both in its environment.
    let data = data_dir(&context.config().identifier);
    if let Some(data) = &data {
        std::env::set_var("DATA_DIR", data);
    }
    std::env::set_var(engine::MANAGED_ENV, "desktop");
    // The gateway runs in this process, so its own `main` never does: here it learns that it speaks of a Mac.
    duowave::locale::text::speak_of_a_mac(cfg!(target_os = "macos"));
    // The system's language: a new home takes it for its first language before any window opens (the gateway's
    // `locale::seed_first`), so nothing it says before the panel's first sign-in comes in another language.
    if let Some(language) = lang::system_language() {
        std::env::set_var(duowave::locale::SYSTEM_LANGUAGE_ENV, language);
    }
    // uv beside the app's own program (bundle.externalBin): the gateway sets up Python with it for the own voice and
    // the voice lab, so a new computer needs nothing installed by hand.
    if let Some(uv) = bundled_uv() {
        std::env::set_var("DUOWAVE_UV", uv);
    }
    #[cfg(unix)]
    signals::install();
    // Starting at login: a launch agent on a Mac (the plugin's macOS-only choice), its own way on Windows and Linux.
    let autostart = tauri_plugin_autostart::Builder::new().args([AUTOSTART_ARG]);
    #[cfg(target_os = "macos")]
    let autostart = autostart.macos_launcher(MacosLauncher::LaunchAgent);
    let app = tauri::Builder::default()
        // First: a second launch only brings the window of the first one forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_window(app)))
        .plugin(autostart.build())
        // Links are opened by on_new_window below: the plugin's own click script needs an IPC permission the
        // remote panel does not get.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        // «Доступна версия X»: one notification per new version (updates.rs).
        .plugin(tauri_plugin_notification::init())
        // «Подключить папку…» in the panel opens the system's window to pick a folder (docs/plans/shared-folders.md).
        .plugin(tauri_plugin_dialog::init())
        // The key «Сказать» from any program (hotkey.rs).
        .plugin(hotkey::plugin())
        // What other people's pages may not do in any window (closed_pages.rs).
        .plugin(closed_pages::plugin())
        .invoke_handler(tauri::generate_handler![
            gateway_status,
            gateway_restart,
            gateway_free_port,
            open_log,
            open_data_dir
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            #[cfg(unix)]
            signals::attach(&handle);
            let paths = resolve_paths(&handle, data)?;
            // The engine finds what ships beside it (clone-server/, the voice lab's code) in its working folder, as
            // the Node gateway did in its bundle — and never a working copy's, whose .env is someone's keys.
            let working = enter_working_folder(&handle);
            std::fs::create_dir_all(&paths.data)?;
            let first_env = envfile::ensure(&paths.data.join(".env"))?;
            let keep_awake = awake::load_setting(&paths.data);
            let gateway = Arc::new(Gateway::new(paths, keep_awake));
            // The gateway's own notifications (a speaker away, its pairing key refused) come from DuoWave itself: its
            // name, its icon and its permission, not Script Editor's (`osascript`), on every system.
            let notifier = handle.clone();
            duowave::operations::station_watch::set_system_notifier(Box::new(move |title: &str, body: &str| {
                let (app, title, body) = (notifier.clone(), title.to_string(), body.to_string());
                let _ = notifier.run_on_main_thread(move || {
                    let _ = app.notification().builder().title(title).body(body).show();
                });
            }));
            if let Err(error) = working {
                gateway.note(&format!("the working folder stayed where it was: {error}"));
            }
            if first_env {
                gateway.note("wrote the first .env (PORT=7780)");
            }
            app.manage(gateway.clone());
            // The engine's «Обновить» in the panel installs through the app's own updater, from the app's feed.
            gateway.set_feed_url(updates::feed_url(&handle));
            gateway.set_update_installer(Arc::new(updates::AppInstaller(handle.clone())));

            // «Запускать при входе» is on from the first run: after a restart of the computer the gateway, its
            // recognition and the station's link come back by themselves. Once only — switched off in the tray, it
            // stays off. A development build leaves the login items alone.
            if cfg!(not(debug_assertions)) && awake::first_time(&gateway.paths().data, "autostartSet") {
                let manager = handle.autolaunch();
                if !manager.is_enabled().unwrap_or(false) {
                    match manager.enable() {
                        Ok(()) => gateway.note("«Запускать при входе» switched on at the first run"),
                        Err(error) => gateway.note(&format!("«Запускать при входе» not switched on: {error}")),
                    }
                }
            }
            build_window(&handle)?;
            build_tray(&handle)?;
            // «Запускать при входе» from the panel (docs/plans/one-interface.md, stage 10): the login item the tray
            // switches, through the gateway's route; the tray's mark follows.
            duowave::placement::login::set_port(Arc::new(AppLogin(handle.clone())));
            // The computer's screen: a window of its own for each photo, video or sound the gateway shows.
            screen::follow(&handle);
            floats::listen(&handle);
            floats::watch_screens(&handle);
            // The computer's own player: the radio, music and tales asked of the computer sound in a hidden window.
            player::follow(&handle);
            // Small pictures of pages, widgets and windows for the phones, taken in a window nobody sees.
            shots::follow(&handle);
            // The computer's own ear and voice: the gateway's voice channel stands on this port (audio_port.rs).
            // Windows and Linux stand on cpal (pc_port.rs); a Mac on it too when DUOWAVE_PC_PORT is set.
            #[cfg(target_os = "macos")]
            if std::env::var_os("DUOWAVE_PC_PORT").is_some() {
                duowave::ear::port::set_port(pc_port::PcPort::new(handle.clone()));
            } else {
                duowave::ear::port::set_port(audio_port::MacPort::new(handle.clone()));
            }
            #[cfg(not(target_os = "macos"))]
            duowave::ear::port::set_port(pc_port::PcPort::new(handle.clone()));
            // «Разрешения»: what only the app can tell the gateway's list — the microphone, the guide window.
            duowave::computer::permissions::set_port(permissions::AppPermissions::new(handle.clone()));
            // Dictation in any program: the gateway decides, the app gives the key, the microphone and the paste.
            duowave::computer::dictation::port::set_port(dictation::AppDictation::new(handle.clone()));
            // Call notes: the gateway records and writes the meeting down, the app gives the microphone and what the
            // computer plays.
            duowave::computer::meetings::port::set_port(meetings::AppMeetings::new());
            // «Управление экраном»: the gateway acts on the screen with Dexter-1, the app gives what the system lets
            // only it do, the guard of presses, the strip while a work acts and the key.
            duowave::computer::touch::port::set_port(touch::AppTouch::new(handle.clone()));
            // The key «Сказать» from any program, and the strip over the windows while a talk goes on.
            hotkey::follow(&handle);
            strip::follow(&handle);
            // The panel's «Подключить папку…»: the gateway asks this app for the system's window to pick a folder.
            let picker = handle.clone();
            duowave::bus::providers::files::routes::set_picker(Arc::new(move |title: String| -> Picked {
                let picker = picker.clone();
                Box::pin(async move {
                    let picked = tauri::async_runtime::spawn_blocking(move || {
                        picker.dialog().file().set_title(title).blocking_pick_folder()
                    })
                    .await
                    .ok()
                    .flatten();
                    picked.and_then(|path| path.into_path().ok())
                })
            }));
            // The «+» of the chat's line in this window: the system's window to pick files, taken by their paths.
            let picker = handle.clone();
            duowave::client::attach::set_files_picker(Arc::new(move |title: String| {
                let picker = picker.clone();
                Box::pin(async move {
                    let picked = tauri::async_runtime::spawn_blocking(move || {
                        picker.dialog().file().set_title(title).blocking_pick_files()
                    });
                    let picked = picked.await.ok().flatten().unwrap_or_default();
                    picked.into_iter().filter_map(|path| path.into_path().ok()).collect()
                })
            }));
            // «Открой проекты» on the talk key (docs/plans/own-agent/home-agent.md): the panel goes to the place, and
            // the window comes up to show it.
            let opener = handle.clone();
            duowave::talk::chat::set_window_shower(Arc::new(move || {
                let app = opener.clone();
                let _ = opener.run_on_main_thread(move || show_window(&app));
            }));
            // Into the home by a code (docs/plans/home-setup-flow.md, stage 2): this computer is the home's centre and
            // a Turbo or an ear asks in — the code in a notification, and the window comes up with the request's card
            // (the panel reads it on `home.join`), «Разрешить» there.
            let shower = handle.clone();
            duowave::home::join_say::set_shower(Arc::new(move |shown: duowave::home::join_say::ShownCode| {
                let app = shower.clone();
                let code = duowave::home::join_say::shown(&shown.code);
                let _ = shower.run_on_main_thread(move || {
                    show_window(&app);
                    let told = app
                        .notification()
                        .builder()
                        .title(t(
                            &format!("Код подключения: {code}"),
                            &format!("Connection code: {code}"),
                        ))
                        .body(t(
                            &format!(
                                "«{}» просится в дом. Введите код на нём или нажмите «Разрешить» в пульте.",
                                shown.name
                            ),
                            &format!(
                                "“{}” asks to join the home. Type the code there or press “Allow” in the panel.",
                                shown.name
                            ),
                        ))
                        .show();
                    if let Err(error) = told {
                        app.state::<Arc<Gateway>>()
                            .note(&format!("join code notification: {error}"));
                    }
                });
            }));
            let listener = handle.clone();
            gateway.on_change(move |status| status_changed(&listener, status.clone()));
            // A sign-in finished in the browser: the window comes back in front of it.
            let front = handle.clone();
            gateway.on_signed_in(move || {
                let again = front.clone();
                let _ = front.run_on_main_thread(move || show_window(&again));
            });
            // «Не давать компьютеру спать» из пульта помощника (docs/plans/desk.md, этап 4): пульт пишет ту же
            // настройку (desktop.json), приложение перечитывает её и ставит своё меню так же.
            {
                let (gateway, handle) = (gateway.clone(), handle.clone());
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    let want = awake::load_setting(&gateway.paths().data);
                    if want != gateway.keep_awake() {
                        gateway.set_keep_awake(want);
                        if let Some(tray) = handle.try_state::<Tray>() {
                            let _ = tray.keep_awake.set_checked(want);
                        }
                    }
                });
            }
            std::thread::spawn(move || gateway.start());

            if !std::env::args().any(|arg| arg == AUTOSTART_ARG) {
                show_window(&handle);
            }
            updates::check(&handle);
            Ok(())
        })
        .build(context)
        .expect("the app could not start");

    app.run(|app, event| match event {
        // Every way out ends here, Cmd+Q and logging out included: the gateway is stopped before the app goes, and the
        // own voices' servers with it. On a thread of its own, waited for a bounded time: this is the main thread.
        RunEvent::Exit => {
            if let Some(gateway) = app.try_state::<Arc<Gateway>>() {
                gateway.quit_at_most(Duration::from_secs(4));
            }
            // A work cut by this end leaves the desktop's accessibility layer as it was.
            #[cfg(not(target_os = "macos"))]
            duowave_screen::leave();
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show_window(app),
        _ => {}
    });
}

/// The data folder: DUOWAVE_DATA_DIR when given (made absolute: the app changes its working folder), else what
/// Tauri's app_data_dir is — the system's data folder and the app's identifier — known here before Tauri starts.
fn data_dir(identifier: &str) -> Option<PathBuf> {
    match std::env::var_os(DATA_DIR_ENV).filter(|dir| !dir.is_empty()) {
        Some(dir) => std::path::absolute(PathBuf::from(dir)).ok(),
        None => dirs::data_dir().map(|dir| dir.join(identifier)),
    }
}

/// Into the engine's working folder: the app's resources, or inside an AppImage a folder of links to them and to the
/// image's own lib/ and share/, where WebKit finds its helper programs (appimage.rs). Err: why the folder stayed as
/// the system gave it — inside an AppImage the image's usr/, where the window still opens.
fn enter_working_folder(handle: &AppHandle) -> Result<(), String> {
    let resources = handle.path().resource_dir().map_err(|error| error.to_string())?;
    #[cfg(target_os = "linux")]
    if let Some(usr) = appimage::usr(&resources) {
        // Never the resources themselves there: WebKit could not start its helpers, and the first window stopped the
        // app.
        let folder = handle
            .path()
            .app_cache_dir()
            .map_err(|error| error.to_string())?
            .join(appimage::FOLDER);
        appimage::links(&usr, &resources, &folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        return std::env::set_current_dir(&folder).map_err(|error| format!("{}: {error}", folder.display()));
    }
    std::env::set_current_dir(&resources).map_err(|error| format!("{}: {error}", resources.display()))
}

fn resolve_paths(app: &AppHandle, data: Option<PathBuf>) -> tauri::Result<Paths> {
    let custom = std::env::var_os(DATA_DIR_ENV).is_some_and(|dir| !dir.is_empty());
    let data = match data {
        Some(data) => data,
        None => app.path().app_data_dir()?,
    };
    let logs = if custom {
        data.join("logs")
    } else {
        app.path().app_log_dir()?
    };
    Ok(Paths {
        data,
        log: logs.join("gateway.log"),
    })
}

/// What the window shows, as its page loads say. WKWebView has no address until its first page starts loading, and
/// asking it then crashed the app: wry's `url()` unwraps it (11.11.2026, 0.4.0 — the gateway answered half a second
/// after the start, before the splash had begun to load). None: nothing has started loading yet, the splash is on
/// its way.
#[derive(Default)]
struct Shown(Mutex<Option<Url>>);

/// The app window's initialization script (docs/plans/onboarding-computer.md, part K): the window's key, put where the
/// panel takes it at its start (panel/src/window-key.ts), in the top frame of this gateway's own panel only. WKWebView
/// runs it in the main frame alone; WebView2 in every frame, the sandboxed app frames too, whose `location.origin` is
/// still the gateway's — but their `self.origin` is "null" and they are not the top, so the key never reaches them.
/// Every top-level navigation runs it again: on the splash and on any other site it puts nothing.
fn window_script(key: &str) -> String {
    format!(
        r#"(function () {{
  try {{
    if (window.top !== window.self || self.origin === "null") return;
    var host = location.hostname;
    if (location.protocol !== "http:" || (host !== "127.0.0.1" && host !== "localhost")) return;
    if (location.pathname.indexOf("/panel") !== 0) return;
    Object.defineProperty(window, "__duowaveWindowKey", {{ value: "{key}", configurable: true, enumerable: false, writable: false }});
  }} catch (e) {{}}
}})();"#
    )
}

/// What the app window may show itself: its splash and this gateway's panel (part K). Every other site opens in the
/// browser, so the window's key is never in a page that is not ours.
fn allowed_in_window(url: &Url, port: Option<u16>) -> bool {
    match url.scheme() {
        "tauri" | "about" | "blob" | "data" => true,
        "http" => match url.host_str() {
            Some("tauri.localhost") => true,
            Some("127.0.0.1" | "localhost") => port.is_none_or(|port| url.port_or_known_default() == Some(port)),
            _ => false,
        },
        _ => false,
    }
}

fn build_window(app: &AppHandle) -> tauri::Result<()> {
    let opener = app.clone();
    let guard = app.clone();
    app.manage(Shown::default());
    let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .initialization_script(window_script(engine::window_key()))
        .title("DuoWave")
        .inner_size(1180.0, 820.0)
        .min_inner_size(400.0, 560.0)
        .center()
        .visible(false)
        // The panel opens other sites (API keys, MCP servers) in a new tab: they go to the browser. The blank
        // window the MCP sign-in opens first is refused, and the panel then signs in within this window.
        .on_new_window(move |url, _features| {
            if matches!(url.scheme(), "http" | "https" | "mailto") {
                let _ = opener.opener().open_url(url.as_str(), None::<&str>);
            }
            NewWindowResponse::Deny
        })
        .on_navigation(move |url| {
            let port = guard.try_state::<Arc<Gateway>>().map(|gateway| gateway.status().port);
            if allowed_in_window(url, port) {
                return true;
            }
            if matches!(url.scheme(), "http" | "https" | "mailto") {
                let _ = guard.opener().open_url(url.as_str(), None::<&str>);
            }
            false
        })
        .on_page_load(|window, payload| {
            if matches!(payload.event(), PageLoadEvent::Started) {
                if let Some(shown) = window.try_state::<Shown>() {
                    *shown.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(payload.url().clone());
                }
            }
        })
        .build()?;
    // Hidden still: it shows where it was left, or at the first start's place (place.rs).
    place::restore(&window);
    place::keep(&window);
    let hide = window.clone();
    let dropping = app.clone();
    window.on_window_event(move |event| match event {
        // Closing the window hides it: the gateway keeps running, the tray brings the window back.
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = hide.hide();
        }
        // A folder dropped on the window: an offer on the desk «Подключить «Отпуск»?» — the admin's press attaches it
        // to the home folder's Connected (docs/plans/shared-folders.md). Files go to the chat: held by the gateway, the
        // open chat shows them as chips (`talk.dropped`, docs/plans/chat-attach.md, 3.1).
        WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
            let gateway = dropping.state::<Arc<Gateway>>();
            let Some(app) = gateway.app() else { return };
            let files: Vec<PathBuf> = paths.iter().filter(|path| path.is_file()).cloned().collect();
            if !files.is_empty() {
                let chat = app.chat.clone();
                // Copying a dropped file may take a moment: off the window's thread.
                std::thread::spawn(move || {
                    chat.dropped(&files);
                });
            }
            let Some(drives) = duowave::bus::BusFolders::files(&*app.bus).and_then(|files| files.drives()) else {
                return;
            };
            for path in paths.iter().filter(|path| path.is_dir()) {
                if let Err(error) = drives.offer_dropped(path) {
                    gateway.note(&format!("a folder dropped on the window was not offered: {error}"));
                }
            }
        }
        _ => {}
    });
    Ok(())
}

/// The app's own uv: next to its program, where Tauri puts an external binary (Contents/MacOS in a .app).
fn bundled_uv() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let uv = exe.parent()?.join(if cfg!(windows) { "uv.exe" } else { "uv" });
    uv.is_file().then_some(uv)
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, ru: &'static str, en: &'static str| MenuItem::with_id(app, id, t(ru, en), true, None::<&str>);
    let open = item("open", "Открыть пульт", "Open panel")?;
    let site = item("site", "Сайт DuoWave", "DuoWave website")?;
    let status = MenuItem::with_id(
        app,
        "status",
        t("Шлюз запускается…", "Gateway is starting…"),
        false,
        None::<&str>,
    )?;
    let restart = item("restart", "Перезапустить шлюз", "Restart gateway")?;
    let at_login = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        t("Запускать при входе", "Start at login"),
        true,
        at_login,
        None::<&str>,
    )?;
    let awake = app.state::<Arc<Gateway>>().keep_awake();
    let keep_awake = CheckMenuItem::with_id(app, "keep-awake", keep_awake_words(), true, awake, None::<&str>)?;
    let home = item("home", "Папка DuoWave", "DuoWave folder")?;
    let data = item("data", "Папка с данными", "Data folder")?;
    let log = item("log", "Журнал", "Log")?;
    let quit = item("quit", "Выход", "Quit")?;
    let words = vec![
        (open.clone(), "Открыть пульт", "Open panel"),
        (site.clone(), "Сайт DuoWave", "DuoWave website"),
        (restart.clone(), "Перезапустить шлюз", "Restart gateway"),
        (home.clone(), "Папка DuoWave", "DuoWave folder"),
        (data.clone(), "Папка с данными", "Data folder"),
        (log.clone(), "Журнал", "Log"),
        (quit.clone(), "Выход", "Quit"),
    ];
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &site,
            &PredefinedMenuItem::separator(app)?,
            &status,
            &restart,
            &PredefinedMenuItem::separator(app)?,
            &autostart,
            &keep_awake,
            &home,
            &data,
            &log,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    // macOS draws a template image in the menu bar's own colour; elsewhere the app's icon.
    #[cfg(target_os = "macos")]
    let image = tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;
    #[cfg(not(target_os = "macos"))]
    let image = app.default_window_icon().cloned().expect("the bundle has an icon");

    let icon = TrayIconBuilder::with_id("main")
        .icon(image)
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip("DuoWave")
        .menu(&menu)
        // Windows: a click opens the panel, the menu is on the right button. macOS: the menu on a click.
        .show_menu_on_left_click(!cfg!(windows))
        .on_menu_event(|app, event| menu_event(app, event.id().as_ref()))
        .on_tray_icon_event(|_tray, _event| {
            #[cfg(windows)]
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = _event
            {
                show_window(_tray.app_handle());
            }
        })
        .build(app)?;
    app.manage(Tray {
        icon,
        menu,
        status,
        autostart,
        keep_awake,
        words,
    });
    Ok(())
}

fn menu_event(app: &AppHandle, id: &str) {
    let gateway = app.state::<Arc<Gateway>>().inner().clone();
    match id {
        "open" => show_window(app),
        "site" => {
            let _ = app.opener().open_url(SITE_URL, None::<&str>);
        }
        "restart" => {
            std::thread::spawn(move || gateway.restart());
        }
        "autostart" => toggle_autostart(app),
        "keep-awake" => toggle_keep_awake(app, &gateway),
        "home" => open_home_folder(app),
        "data" => open_data_dir(app.clone()),
        "log" => open_log(app.clone()),
        "quit" => quit(app),
        updates::MENU_ID => updates::install(app),
        _ => {}
    }
}

pub(crate) fn show_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW) else {
        return;
    };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    let status = app.state::<Arc<Gateway>>().status();
    if status.phase == Phase::Running && status.responding && on_splash(&window) {
        navigate(&window, &panel_url(status.port));
    }
}

/// From the gateway's threads: the UI is changed on the main thread, without waiting for it (it may be waiting
/// for the gateway to stop).
fn status_changed(app: &AppHandle, status: Status) {
    // The gateway answers: its home's language, asked once per start; the menu says itself anew when it differs.
    if status.phase == Phase::Running && status.responding {
        let handle = app.clone();
        let port = status.port;
        std::thread::spawn(move || {
            if lang::refresh_home(port) {
                let again = handle.clone();
                let _ = handle.run_on_main_thread(move || relabel(&again));
            }
        });
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let title = status.title();
        if let Some(tray) = handle.try_state::<Tray>() {
            let _ = tray.status.set_text(&title);
            let _ = tray.icon.set_tooltip(Some(format!("DuoWave — {title}")));
        }
        let Some(window) = handle.get_webview_window(WINDOW) else {
            return;
        };
        match status.phase {
            Phase::Running if status.responding && on_splash(&window) => navigate(&window, &panel_url(status.port)),
            // Without a gateway the panel has nothing to show: the splash says why. Other sites the panel led to
            // (a sign-in) are left alone.
            Phase::Starting | Phase::Stopping | Phase::Stopped | Phase::Failed if on_gateway(&window, status.port) => {
                navigate(&window, SPLASH_URL)
            }
            _ => {}
        }
    });
}

fn keep_awake_words() -> &'static str {
    lang::on_a_mac(
        ["Не давать компьютеру засыпать", "Keep the computer awake"],
        ["Не давать Маку засыпать", "Keep the Mac awake"],
    )
}

/// The language changed: every word of the tray is said anew.
fn relabel(app: &AppHandle) {
    let Some(tray) = app.try_state::<Tray>() else { return };
    for (item, ru, en) in &tray.words {
        let _ = item.set_text(t(ru, en));
    }
    let _ = tray.autostart.set_text(t("Запускать при входе", "Start at login"));
    let _ = tray.keep_awake.set_text(keep_awake_words());
    let title = app.state::<Arc<Gateway>>().status().title();
    let _ = tray.status.set_text(&title);
    let _ = tray.icon.set_tooltip(Some(format!("DuoWave — {title}")));
    updates::relabel(app);
}

fn panel_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/panel")
}

/// What the window shows (`Shown`), never asked of the webview itself; None before its first page starts loading.
fn shown(window: &WebviewWindow) -> Option<Url> {
    let state = window.try_state::<Shown>()?;
    let url = state.0.lock().ok()?.clone();
    url
}

fn on_splash(window: &WebviewWindow) -> bool {
    // Nothing loading yet is the splash on its way: the window opens with it.
    shown(window).is_none_or(|url| url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost"))
}

fn on_gateway(window: &WebviewWindow, port: u16) -> bool {
    shown(window).is_some_and(|url| url.host_str() == Some("127.0.0.1") && url.port_or_known_default() == Some(port))
}

fn navigate(window: &WebviewWindow, url: &str) {
    if let Ok(url) = Url::parse(url) {
        let _ = window.navigate(url);
    }
}

fn toggle_autostart(app: &AppHandle) {
    let manager = app.autolaunch();
    let enabled = manager.is_enabled().unwrap_or(false);
    let result = if enabled { manager.disable() } else { manager.enable() };
    if let Err(error) = result {
        app.state::<Arc<Gateway>>().note(&format!("autostart: {error}"));
    }
    if let Some(tray) = app.try_state::<Tray>() {
        let _ = tray.autostart.set_checked(manager.is_enabled().unwrap_or(false));
    }
}

/// The app's login item as the gateway's route reads and switches it (`duowave::placement::login`): the same item as
/// the tray's «Запускать при входе», whose mark follows each switch.
struct AppLogin(AppHandle);

impl duowave::placement::login::LoginItem for AppLogin {
    fn enabled(&self) -> Result<bool, String> {
        self.0.autolaunch().is_enabled().map_err(|error| error.to_string())
    }

    fn set(&self, on: bool) -> Result<bool, String> {
        let manager = self.0.autolaunch();
        let switched = if on { manager.enable() } else { manager.disable() };
        // Not read back: as the switch said.
        let now = manager.is_enabled().unwrap_or(if switched.is_ok() { on } else { !on });
        if let Some(tray) = self.0.try_state::<Tray>() {
            let _ = tray.autostart.set_checked(now);
        }
        switched.map(|()| now).map_err(|error| format!("autostart: {error}"))
    }
}

fn toggle_keep_awake(app: &AppHandle, gateway: &Gateway) {
    let on = !gateway.keep_awake();
    gateway.set_keep_awake(on);
    if let Err(error) = awake::save_setting(&gateway.paths().data, on) {
        gateway.note(&format!("the keep-awake setting was not saved: {error}"));
    }
    if let Some(tray) = app.try_state::<Tray>() {
        let _ = tray.keep_awake.set_checked(on);
    }
}

fn quit(app: &AppHandle) {
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        app.state::<Arc<Gateway>>().quit(engine::STOP_GRACE);
        app.exit(0);
    });
}

/// A `kill`, Ctrl+C in a terminal, the end of a Linux session: the gateway is stopped first, as by «Выход».
#[cfg(unix)]
mod signals {
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::OnceLock;

    use tauri::AppHandle;

    static APP: OnceLock<AppHandle> = OnceLock::new();

    /// The pipe's writing end, for the handler: the one thing a signal handler may do is write a byte.
    static WAKE: AtomicI32 = AtomicI32::new(-1);

    extern "C" fn woken(signal: libc::c_int) {
        let byte = signal as u8;
        unsafe { libc::write(WAKE.load(Ordering::SeqCst), (&raw const byte).cast(), 1) };
    }

    /// Takes the signals by a handler that wakes a thread of its own. Not by blocking them: a program started from
    /// here inherits a blocked signal (std no longer resets the mask), and the voice servers then outlived the app,
    /// deaf to its SIGTERM (25.12). A handler goes back to the default in a started program.
    pub fn install() {
        unsafe {
            let mut ends = [0 as libc::c_int; 2];
            if libc::pipe(ends.as_mut_ptr()) != 0 {
                return;
            }
            for end in ends {
                libc::fcntl(end, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            WAKE.store(ends[1], Ordering::SeqCst);
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = woken as extern "C" fn(libc::c_int) as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
            let read_end = ends[0];
            std::thread::spawn(move || loop {
                let mut signal = 0u8;
                match libc::read(read_end, (&raw mut signal).cast(), 1) {
                    1 => {}
                    0 => return,
                    _ => continue,
                }
                match APP.get() {
                    // A second one while stopping: out at once.
                    Some(_) if super::QUITTING.load(Ordering::SeqCst) => std::process::exit(1),
                    Some(app) => {
                        use tauri::Manager;
                        if let Some(gateway) = app.try_state::<std::sync::Arc<super::Gateway>>() {
                            gateway.note(&format!("signal {signal}: quitting"));
                        }
                        super::quit(app)
                    }
                    None => std::process::exit(0),
                }
            });
        }
    }

    pub fn attach(app: &AppHandle) {
        let _ = APP.set(app.clone());
    }
}

/// What the splash page shows.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusView {
    phase: Phase,
    title: String,
    advice: Option<String>,
    panel_url: Option<String>,
    /// The port was taken: the window offers «Взять свободный порт».
    port_busy: bool,
}

#[tauri::command]
fn gateway_status(gateway: tauri::State<'_, Arc<Gateway>>) -> StatusView {
    let status = gateway.status();
    if updates::updating() {
        // Stopped for an update, not by a fault: no «Запустить снова», the app comes back as the new version.
        return StatusView {
            phase: Phase::Stopping,
            title: t("Ставится обновление…", "Installing the update…").into(),
            advice: Some(
                lang::on_a_mac(
                    [
                        "Не выключайте компьютер и не закрывайте DuoWave. Приложение перезапустится само через несколько секунд.",
                        "Keep the computer on and DuoWave open. The app restarts by itself in a few seconds.",
                    ],
                    [
                        "Не выключайте Мак и не закрывайте DuoWave. Приложение перезапустится само через несколько секунд.",
                        "Keep the Mac on and DuoWave open. The app restarts by itself in a few seconds.",
                    ],
                )
                .into(),
            ),
            panel_url: None,
            port_busy: false,
        };
    }
    StatusView {
        phase: status.phase,
        title: status.title(),
        advice: status.problem.as_ref().map(|problem| problem.advice.clone()),
        panel_url: (status.phase == Phase::Running && status.responding).then(|| panel_url(status.port)),
        port_busy: status.phase == Phase::Failed && status.port_busy,
    }
}

/// «Взять свободный порт»: the gateway moves to a free port (written into .env) and starts there.
#[tauri::command]
fn gateway_free_port(gateway: tauri::State<'_, Arc<Gateway>>) {
    let gateway = gateway.inner().clone();
    std::thread::spawn(move || {
        if let Err(problem) = gateway.take_free_port() {
            gateway.note(&format!("no free port taken: {problem}"));
        }
    });
}

#[tauri::command]
fn gateway_restart(gateway: tauri::State<'_, Arc<Gateway>>) {
    let gateway = gateway.inner().clone();
    std::thread::spawn(move || gateway.restart());
}

#[tauri::command]
fn open_log(app: AppHandle) {
    let gateway = app.state::<Arc<Gateway>>();
    let log = &gateway.paths().log;
    // Before the first start there is no file yet: its folder.
    let target = if log.exists() {
        log.clone()
    } else {
        log.parent().map(PathBuf::from).unwrap_or_default()
    };
    let _ = std::fs::create_dir_all(log.parent().unwrap_or(log));
    let _ = app.opener().open_path(target.to_string_lossy(), None::<&str>);
}

/// The home folder of DuoWave (`~/DuoWave`): what the voice, the agent and the apps work in.
fn open_home_folder(app: &AppHandle) {
    let gateway = app.state::<Arc<Gateway>>();
    if let Some(home) = gateway.home_folder() {
        let _ = std::fs::create_dir_all(&home);
        let _ = app.opener().open_path(home.to_string_lossy(), None::<&str>);
    }
}

#[tauri::command]
fn open_data_dir(app: AppHandle) {
    let gateway = app.state::<Arc<Gateway>>();
    let _ = app
        .opener()
        .open_path(gateway.paths().data.to_string_lossy(), None::<&str>);
}
