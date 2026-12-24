//! Other people's pages inside the app's windows: a result's, an app's window, a connection's. Each stands in a frame of
//! the panel's and is promised no network (the gateway's mcp/mcp_views.rs, `Fence`), and a Mac's web engine leaves it two
//! ways out that no policy of a page can close: WebRTC in a frame the page writes itself, and a connection opened ahead
//! of time, be it asked for (`rel="preconnect"`, `dns-prefetch`) or made by a link the page presses itself. They are
//! closed here for every web view of the app, whatever window it stands in.
//!
//! On Windows the engine closes them by the page's own headers. On Linux WebRTC goes with the script, and an early
//! connection stays: WebKitGTK has rules and switches of its own, but the binding Tauri uses hands over neither.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Wry;

/// Runs before any script of a page, in the frames it writes itself too. The panel, the top one, keeps all it has.
const NO_RTC: &str = "if (window.top !== window.self) {
  for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection']) {
    try {
      Object.defineProperty(window, name, { value: undefined, writable: false, configurable: false });
    } catch (_) {}
  }
}";

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new("closed-pages")
        .js_init_script_on_all_frames(NO_RTC)
        .on_webview_ready(|webview| {
            #[cfg(target_os = "macos")]
            webkit::no_early_connections(&webview);
            #[cfg(not(target_os = "macos"))]
            let _ = webview;
        })
        .build()
}

#[cfg(target_os = "macos")]
mod webkit {
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::NSObject;
    use objc2::{msg_send, sel, MainThreadMarker};
    use objc2_foundation::{ns_string, NSArray, NSError, NSString};
    use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKUserContentController};
    use tauri::Webview;

    /// Two guards, for neither is enough. To the rules an early connection and a name looked up ahead are of the kind of
    /// a link's `ping`; a link's own early connection asks no rule. The panel needs none of them itself.
    pub fn no_early_connections(webview: &Webview) {
        let asked = webview.with_webview(|webview| {
            let Some(main) = MainThreadMarker::new() else { return };
            // SAFETY: the window's own web view, alive while it is asked.
            if let Some(view) = unsafe { webview.inner().cast::<NSObject>().as_ref() } {
                if !turn_off(view, ns_string!("LinkPreconnect")) {
                    eprintln!("the web engine has no switch for a link's early connection");
                }
            }
            let controller = webview.controller().cast::<WKUserContentController>();
            // SAFETY: the web view's own controller, alive while it is asked; kept until its rules are ready.
            let Some(controller) = (unsafe { Retained::retain(controller) }) else {
                return;
            };
            let ready = RcBlock::new(move |rules: *mut WKContentRuleList, error: *mut NSError| {
                // SAFETY: WebKit gives the rules or the reason there are none, each alive for this call.
                match unsafe { (rules.as_ref(), error.as_ref()) } {
                    (Some(rules), _) => unsafe { controller.addContentRuleList(rules) },
                    (None, why) => eprintln!("the pages' rules were not taken: {why:?}"),
                }
            });
            let block =
                ns_string!(r#"[{"trigger":{"url-filter":".*","resource-type":["ping"]},"action":{"type":"block"}}]"#);
            // SAFETY: on the main thread, every argument given.
            unsafe {
                if let Some(store) = WKContentRuleListStore::defaultStore(main) {
                    store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                        Some(ns_string!("closed-pages")),
                        Some(block),
                        Some(&ready),
                    );
                }
            }
        });
        if let Err(error) = asked {
            eprintln!("the pages' rules did not reach the window: {error}");
        }
    }

    /// A pressed link into a new window is connected to at once, whatever comes of the press, and WebKit asks nothing but
    /// this switch of its own. It is no public one, so it is looked for by its name: false when the engine has none.
    fn turn_off(view: &NSObject, name: &NSString) -> bool {
        // SAFETY: a web view has a configuration, and that one preferences; what is not public is asked for only where
        // it answers, with the arguments it takes.
        unsafe {
            let configuration: Retained<NSObject> = msg_send![view, configuration];
            let preferences: Retained<NSObject> = msg_send![&configuration, preferences];
            let class = preferences.class();
            if !class.metaclass().responds_to(sel!(_features)) || !class.responds_to(sel!(_setEnabled:forFeature:)) {
                return false;
            }
            let switches: Retained<NSArray<NSObject>> = msg_send![class, _features];
            let found = switches.iter().find(|switch| {
                let key: Option<Retained<NSString>> = msg_send![switch, key];
                key.is_some_and(|key| key.isEqualToString(name))
            });
            let Some(switch) = found else { return false };
            let _: () = msg_send![&preferences, _setEnabled: false, forFeature: &*switch];
            true
        }
    }
}
