//! An app's HTML window (docs/plans/widgets-apps.md, stage 6): the page `window.html` at the package's root, declared
//! in `contributes.panel.window`, shown by the panel as an MCP Apps view. It is served like an outside server's view
//! (mcp/mcp_views.rs): the in-memory storage and a small helper first in its `<head>`, every inline script by its hash,
//! no network at all. Its data comes only through the app's own functions (`contributes.panel.calls`), which the panel
//! calls for it, and the panel answers three tools of its own (`duowave_file`, `duowave_theme`, `duowave_language`).
//!
//! The helper (`app_window.js`) speaks the MCP Apps protocol to the panel and gives the page `window.duowave`:
//! `ready`, `context`, `call(name, args)`, `on('context', fn)`, `fullscreen(on)`. A page that brings the official
//! `App` class sets `window.DUOWAVE_OWN_BRIDGE = true` and the helper stays quiet.
//!
//! The helper tells the page's height as its content's. A page that fills its frame (`html, body { height: 100% }`, a
//! map) has none of its own, its body grows with the frame: the helper says 0 and the panel gives it one; on the desk
//! a person drags it (panel/src/mcp-view/app-window.tsx).

use crate::mcp::mcp_views::{self, Domains};

/// The page's file at the package's root.
pub const FILE: &str = "window.html";
/// The helper put into every app page, with the app's id and version in place of `$APP$` and `$VERSION$`.
pub const HELPER: &str = include_str!("app_window.js");

/// The page's MCP Apps resource: `ui://<app>/window.html`.
pub fn uri(app: &str) -> String {
    format!("ui://{app}/{FILE}")
}

/// The helper for this app: its id and version as JSON strings, nothing of them read as markup.
fn helper(app: &str, version: &str) -> String {
    let plain = |text: &str| serde_json::to_string(text).unwrap_or_default().replace('<', "\\u003c");
    HELPER.replace("\"$APP$\"", &plain(app)).replace("\"$VERSION$\"", &plain(version))
}

/// The page as served, with its content policy: the storage and the helper first in its `<head>`, no address to
/// reach or load from.
pub fn served(html: &str, app: &str, version: &str) -> (String, String) {
    mcp_views::page_and_policy(html, &Domains::default(), &[&helper(app, version)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The helper is small and plain: no imports, nothing that closes its script early.
    #[test]
    fn the_helper_is_small_and_plain() {
        assert!(HELPER.len() <= 4096, "{} bytes", HELPER.len());
        assert!(!HELPER.contains("</") && !HELPER.contains("import "));
        assert!(HELPER.contains("\"$APP$\"") && HELPER.contains("\"$VERSION$\""));
        let made = helper("p-0123456789ab", "1.2.0</script>");
        assert!(made.contains("name:\"p-0123456789ab\"") && !made.contains("</script>"), "{made}");
        assert_eq!(uri("p-0123456789ab"), "ui://p-0123456789ab/window.html");
    }

    /// A page without `<head>` is kept whole after the two scripts; the policy reaches nothing and names the page's
    /// own inline script by its hash.
    #[test]
    fn a_page_without_a_head_is_kept_whole_and_reaches_nothing() {
        let html = "<p>Список</p>\r\n<script>duowave.call('list')</script>";
        let (page, policy) = served(html, "p-0123456789ab", "1.0.0");
        let helper = format!("<script>{}</script>", helper("p-0123456789ab", "1.0.0"));
        let storage = format!("<script>{}</script>", mcp_views::STORAGE_SCRIPT);
        assert!(page.starts_with(&format!("{storage}{helper}")), "{page}");
        assert!(page.ends_with("<p>Список</p>\n<script>duowave.call('list')</script>"), "{page}");
        for directive in
            ["default-src 'none'", "connect-src 'none'", "frame-src 'none'", "sandbox allow-scripts allow-forms"]
        {
            assert!(policy.contains(directive), "{directive}: {policy}");
        }
        assert_eq!(mcp_views::script_hashes(&page).len(), 3);
    }
}
