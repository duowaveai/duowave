//! A result's page at an address of its own (docs/plans/task-threads.md, sections 7 and 8):
//! `GET /app-window/result/<token>/<file>`, with no sign-in. A frame cannot send the panel's key, so the address is the
//! key. It stands among the apps' windows: a phone already installed, the pass and the line let those through.
//!
//! **A page is somebody's program**, so it runs in a closed room, by the fence every answer carries (`mcp_views::Fence`): a
//! sandbox of no origin, so nothing of the panel's is within its reach; no address but this gateway's own, and to read
//! data only the page's own folder; no form that goes anywhere. In the room it is free: its scripts and styles, inline or
//! beside it, are its own. What it needs of the outside it asks of the panel (`page_helper.js`).
//!
//! **It is never a browser's own document**, for that one may leave for any address and take along what it holds. The
//! panel has it in a frame, which goes nowhere, and so has a browser of the person's own («Открыть в браузере»): there the
//! address opens a page of ours with the frame in it (`page_browser.html`).
//!
//! **An address** is given to whoever sees the result (`POST /api/v1/talk/results/{id}/page`, results.rs). It opens one
//! version's files and nothing else, by the list made when it was given: no name leads out of it. It lives `IDLE` after it
//! was last asked, `LIFE` at most, and the same version asked for again meanwhile has the same address.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::extract::{Path, Request};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;

use crate::gateway::media::engine;
use crate::mcp::mcp_views::{page_and_fence, script_hashes, with_scripts, Domains, Fence, PHONE_PANEL};
use crate::oauth::page::escape_html;
use crate::platform::http::{Caller, Uses, Zone};
use crate::utils::ids::random_hex;

/// Where every page is: `<PAGES>/<token>/<file>`.
const PAGES: &str = "/app-window/result";
/// Put first into each of a page's own HTML files.
const HELPER: &str = include_str!("page_helper.js");
/// The page a browser of the person's own opens, and what is put into each of the result's there: printed is the whole
/// page, not what is seen of its frame.
const BROWSER: &str = include_str!("page_browser.html");
const PRINTS: &str = "window.addEventListener('keydown',function(e){var k=String(e.key);\
if((k==='p'||k.charCodeAt(0)>127&&e.code==='KeyP')&&(e.metaKey||e.ctrlKey)&&!e.shiftKey&&!e.altKey&&!e.defaultPrevented)\
{e.preventDefault();window.print()}});";
/// An address nobody asks for this long is closed.
pub const IDLE: Duration = Duration::from_secs(10 * 60);
/// And any, this long after it was given.
const LIFE: Duration = Duration::from_secs(12 * 3600);
/// A window's page is one file, called so in its address.
const WINDOW: &str = "window.html";
/// Addresses open at once, at most: past them the ones unused the longest close.
const MOST: usize = 300;

/// What an address shows: whose version it is, how the panel that asked reaches this gateway, and where it is opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Of {
    pub result: String,
    pub version: u32,
    /// `http://127.0.0.1:7780`, or with the pass a second computer sees the home through. None: not a plain address.
    pub at: Option<String>,
    /// In a browser of the person's own, not in the panel.
    pub browser: bool,
}

/// What is there.
pub enum Shows {
    /// A page and the files it is made of, the page first, each by its name beside it.
    Files(Vec<(PathBuf, String)>),
    /// A connection's window with the fence it was let have.
    Window { html: String, fence: Fence },
}

impl Shows {
    /// A page's files as they lie now, every link of the way there resolved; none when the page itself is not there.
    pub fn files(files: Vec<(PathBuf, String)>) -> Option<Shows> {
        let first = files.first()?.1.clone();
        let real = |(place, name): (PathBuf, String)| Some((place.canonicalize().ok()?, name));
        let files: Vec<(PathBuf, String)> = files.into_iter().filter_map(real).collect();
        files.first().is_some_and(|(_, name)| *name == first).then_some(Shows::Files(files))
    }

    /// A connection's window as it was kept, reaching these addresses and no others.
    pub fn window(html: &str, domains: &Domains) -> Shows {
        let (html, fence) = page_and_fence(html, domains, &[HELPER]);
        Shows::Window { html, fence }
    }

    /// The page's own name in its address.
    fn page(&self) -> String {
        match self {
            Shows::Files(files) => files.first().map(|(_, name)| encoded(name)).unwrap_or_default(),
            Shows::Window { .. } => WINDOW.to_string(),
        }
    }
}

#[derive(Clone)]
struct Open {
    of: Of,
    shows: Arc<Shows>,
    /// For a browser of the person's own: the page of ours it opens, in the words of the panel that asked.
    ours: Option<Arc<str>>,
    /// Its folder is kept at home («Папки»): the address opens on the home network only.
    home_only: bool,
    given: Instant,
    used: Instant,
}

impl Open {
    fn over(&self, now: Instant) -> bool {
        now.duration_since(self.used) > IDLE || now.duration_since(self.given) > LIFE
    }
}

/// The addresses open now. A restart closes them all: the panel asks again.
#[derive(Default)]
pub struct ResultPages {
    open: Mutex<HashMap<String, Open>>,
}

impl ResultPages {
    fn open(&self) -> MutexGuard<'_, HashMap<String, Open>> {
        self.open.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// An address for a version's page, called so.
    pub fn give(&self, of: Of, title: &str, shows: Shows, home_only: bool) -> String {
        let now = Instant::now();
        let mut open = self.open();
        open.retain(|_, held| !held.over(now));
        let known = open.iter().find(|(_, held)| held.of == of && held.home_only == home_only);
        let (token, given) = known.map_or_else(|| (random_hex(16), now), |(token, held)| (token.clone(), held.given));
        if !open.contains_key(&token) && open.len() >= MOST {
            let idle = open.iter().min_by_key(|(_, held)| held.used).map(|(token, _)| token.clone());
            idle.and_then(|token| open.remove(&token));
        }
        let page = format!("{token}/{}", shows.page());
        let ours = of.browser.then(|| around(&page, title).into());
        let address = format!("{PAGES}/{}", if of.browser { &token } else { &page });
        open.insert(token, Open { of, shows: Arc::new(shows), ours, home_only, given, used: now });
        address
    }

    /// What an address shows, while it is open to this zone.
    fn asked(&self, token: &str, zone: Zone) -> Option<Open> {
        let now = Instant::now();
        let mut open = self.open();
        let held = open.get_mut(token).filter(|held| !held.over(now))?;
        if held.home_only && zone == Zone::Remote {
            return None;
        }
        held.used = now;
        Some(held.clone())
    }
}

/// A file's name in an address, its folders kept.
fn encoded(name: &str) -> String {
    let part =
        |part: &str| url::form_urlencoded::byte_serialize(part.as_bytes()).collect::<String>().replace('+', "%20");
    name.split('/').map(part).collect::<Vec<_>>().join("/")
}

/// How the panel reaches this gateway, made plain: an address a policy can name, or none. In the phone's app on an
/// iPhone the panel's address has a scheme of its own.
pub fn plain_at(at: &str) -> Option<String> {
    let url = url::Url::parse(at.trim()).ok()?;
    let text = url.as_str().trim_end_matches('/').to_string();
    let phone = text.strip_prefix(PHONE_PANEL).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let plain = (matches!(url.scheme(), "http" | "https") || phone)
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        // A policy has no way to name an address of numbers and colons.
        && matches!(url.host(), Some(url::Host::Domain(_) | url::Host::Ipv4(_)));
    // Nothing a policy reads as its own sign.
    let quiet = text.bytes().all(|byte| byte.is_ascii_graphic() && !b";,'\"".contains(&byte));
    (plain && quiet && text.len() <= 400).then_some(text)
}

/// What a file of a page may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runs {
    /// The room's script stands first in it, and its own run after.
    Page,
    /// The same in a browser of the person's own, where it may also print itself.
    Printed,
    /// Nothing: any other file a browser could open as a page — a drawing with a script in it — would run it with no
    /// room's script before it.
    Nothing,
}

/// The policy of a page's file. `folder` is its own address with all it is made of: whatever it loads and reads is there
/// and nowhere else. One that cannot be named leaves the whole of this gateway to load from (`'self'`) and no data.
fn policy(folder: Option<&str>, runs: Runs) -> String {
    let (own, data) = folder.map_or(("'self'", "'none'"), |folder| (folder, folder));
    [
        match runs {
            Runs::Page => "sandbox allow-scripts allow-forms",
            Runs::Printed => "sandbox allow-scripts allow-forms allow-modals",
            Runs::Nothing => "sandbox",
        },
        "default-src 'none'",
        &format!("script-src {own} 'unsafe-inline' 'unsafe-eval' blob:"),
        &format!("style-src {own} 'unsafe-inline'"),
        &format!("img-src {own} data: blob:"),
        &format!("media-src {own} data: blob:"),
        &format!("font-src {own} data:"),
        &format!("worker-src {own} blob:"),
        &format!("connect-src {data}"),
        &format!("base-uri {own}"),
        "frame-src 'none'",
        "object-src 'none'",
        "form-action 'none'",
        "frame-ancestors 'self'",
    ]
    .join("; ")
}

crate::route_needs!(Arc<ResultPages>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route(&format!("{PAGES}/{{token}}"), get(browser))
        .route(&format!("{PAGES}/{{token}}/"), get(first))
        .route(&format!("{PAGES}/{{token}}/{{*file}}"), get(file))
}

/// The page of ours with a result's in its frame.
fn around(page: &str, title: &str) -> String {
    let words = [
        ("$LANG$", crate::locale::text::language_now().unwrap_or_else(|| "ru".into())),
        ("$PAGE$", page.to_string()),
        ("$ASK$", crate::tr!(works::link_out_title, host = "$HOST$")),
        ("$TEXT$", crate::tr!(works::link_out_text, href = "$HREF$")),
        ("$STAY$", crate::tr!(works::link_out_stay)),
        ("$OPEN$", crate::tr!(works::open)),
        // Last: whatever a title says, it stands for nothing.
        ("$TITLE$", title.to_string()),
    ];
    words.iter().fold(BROWSER.to_string(), |html, (mark, text)| html.replace(mark, &escape_html(text)))
}

async fn browser(Uses(pages): Uses<Arc<ResultPages>>, caller: Caller, Path(token): Path<String>) -> Response {
    let Some(html) = opened(&pages, &caller, &token).and_then(|open| open.ours) else { return gone() };
    let policy = [
        "default-src 'none'",
        &format!("script-src {}", script_hashes(&html).join(" ")),
        "style-src 'unsafe-inline'",
        "frame-src 'self'",
        "base-uri 'none'",
        "form-action 'none'",
        "frame-ancestors 'none'",
    ]
    .join("; ");
    // A link the person said yes to leaves from this page, so it is not alone.
    Fence { policy, alone: false }.page(html.to_string())
}

async fn first(
    Uses(pages): Uses<Arc<ResultPages>>,
    caller: Caller,
    Path(token): Path<String>,
    request: Request,
) -> Response {
    answer(&pages, &caller, &token, "", request).await
}

async fn file(
    Uses(pages): Uses<Arc<ResultPages>>,
    caller: Caller,
    Path((token, file)): Path<(String, String)>,
    request: Request,
) -> Response {
    answer(&pages, &caller, &token, &file, request).await
}

/// What the address shows this caller. From outside the home it is open only for whoever the panel answers there, as a
/// connection's window (mcp_controller.rs).
fn opened(pages: &ResultPages, caller: &Caller, token: &str) -> Option<Open> {
    caller.outside_door().ok().and_then(|()| pages.asked(token, caller.zone))
}

async fn answer(pages: &ResultPages, caller: &Caller, token: &str, name: &str, request: Request) -> Response {
    let Some(open) = opened(pages, caller, token) else { return gone() };
    let mut response = match &*open.shows {
        Shows::Window { html, fence } if name == WINDOW => fence.page(html.clone()),
        Shows::Window { .. } => return gone(),
        Shows::Files(files) => {
            let folder = open.of.at.as_ref().map(|at| format!("{at}{PAGES}/{token}/"));
            let index = format!("{name}index.html");
            let named = |asked: &str| files.iter().find(|(_, held_as)| held_as == asked);
            let found = if name.is_empty() { files.first() } else { named(name) };
            let Some((place, _)) = found.or_else(|| named(&index).filter(|_| name.ends_with('/'))) else {
                return gone();
            };
            let (response, runs) = part(place, open.of.browser, request).await;
            Fence { policy: policy(folder.as_deref(), runs), alone: true }.around(response)
        }
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    // The room has no origin: its own scripts, fonts and data come to it across origins.
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    response
}

/// One of a page's files: an HTML one with the room's script and the helper, any other as it is.
async fn part(place: &std::path::Path, browser: bool, request: Request) -> (Response, Runs) {
    // A file that has become a link since the address was given leads somewhere else.
    if !place.canonicalize().is_ok_and(|real| real == place) {
        return (gone(), Runs::Nothing);
    }
    let extension = place.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    if matches!(extension.as_str(), "html" | "htm") {
        let read = place.to_path_buf();
        if let Ok(Ok(bytes)) = tokio::task::spawn_blocking(move || std::fs::read(read)).await {
            let (scripts, runs): (&[&str], _) =
                if browser { (&[HELPER, PRINTS], Runs::Printed) } else { (&[HELPER], Runs::Page) };
            let mut page = with_scripts(&words_of(bytes), scripts).into_response();
            page.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
            return (page, runs);
        }
    }
    (engine::serve_whole(place, request).await.unwrap_or_else(IntoResponse::into_response), Runs::Nothing)
}

/// A page's words. One not in UTF-8 says in its head how it is written, else it is read as any older file
/// (bus/providers/files/document.rs).
fn words_of(bytes: Vec<u8>) -> String {
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => return text,
        Err(error) => error.into_bytes(),
    };
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
    let said = head.split_once("charset=").map(|(_, rest)| rest.trim_start_matches(['"', '\'']));
    let label =
        said.and_then(|rest| rest.split(|sign: char| !(sign.is_ascii_alphanumeric() || "-_".contains(sign))).next());
    let letters = label.and_then(|label| encoding_rs::Encoding::for_label(label.as_bytes()));
    letters.unwrap_or(encoding_rs::WINDOWS_1251).decode(&bytes).0.into_owned()
}

fn gone() -> Response {
    let mut gone = (StatusCode::NOT_FOUND, crate::tr!(works::page_is_closed)).into_response();
    gone.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    gone
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(result: &str, version: u32) -> Of {
        Of { result: result.into(), version, at: None, browser: false }
    }

    fn files(names: &[&str]) -> Shows {
        Shows::Files(names.iter().map(|name| (PathBuf::from("/x").join(name), name.to_string())).collect())
    }

    #[test]
    fn a_version_keeps_its_address_while_it_lives_and_another_has_its_own() {
        let pages = ResultPages::default();
        let one = pages.give(of("r-1", 1), "t", files(&["index.html"]), false);
        assert!(one.starts_with("/app-window/result/") && one.ends_with("/index.html"), "{one}");
        assert_eq!(pages.give(of("r-1", 1), "t", files(&["index.html"]), false), one);
        assert_ne!(pages.give(of("r-1", 2), "t", files(&["index.html"]), false), one);
        let token = one.split('/').nth(3).unwrap().to_string();
        assert_eq!(token.len(), 32);
        assert!(pages.asked(&token, Zone::Remote).is_some());
        pages.open().get_mut(&token).unwrap().used -= IDLE + Duration::from_secs(1);
        assert!(pages.asked(&token, Zone::Local).is_none(), "nobody asked for it for ten minutes");
        assert_ne!(pages.give(of("r-1", 1), "t", files(&["index.html"]), false), one);
        let home = pages.give(of("r-2", 1), "t", files(&["план на день.html"]), true);
        assert!(home.ends_with("%20%D0%B4%D0%B5%D0%BD%D1%8C.html"), "{home}");
        let token = home.split('/').nth(3).unwrap().to_string();
        assert!(pages.asked(&token, Zone::Remote).is_none() && pages.asked(&token, Zone::Home).is_some());
    }

    #[test]
    fn no_more_than_so_many_are_open_and_the_idle_ones_close_first() {
        let pages = ResultPages::default();
        let first = pages.give(of("r-0", 1), "t", files(&["a.html"]), false);
        for at in 1..=MOST {
            pages.give(of(&format!("r-{at}"), 1), "t", files(&["a.html"]), false);
        }
        assert_eq!(pages.open().len(), MOST);
        assert!(pages.asked(first.split('/').nth(3).unwrap(), Zone::Local).is_none());
    }

    #[test]
    fn a_page_is_read_in_the_letters_it_names() {
        for (letters, page) in [
            (encoding_rs::UTF_8, "<p>Porto, Порту"),
            (
                encoding_rs::WINDOWS_1251,
                "<meta http-equiv=Content-Type content=\"text/html; charset=windows-1251\"><p>Порту",
            ),
            (encoding_rs::WINDOWS_1252, "<meta charset='iso-8859-1'><p>São Bento"),
            (encoding_rs::SHIFT_JIS, "<META CHARSET=Shift_JIS><p>ポルト"),
            (encoding_rs::WINDOWS_1251, "<p>Порту"),
        ] {
            assert_eq!(words_of(letters.encode(page).0.into_owned()), page);
        }
    }

    #[test]
    fn only_a_plain_address_goes_into_a_policy() {
        for (at, plain) in [
            ("http://127.0.0.1:7780", Some("http://127.0.0.1:7780")),
            ("https://home.example.com/", Some("https://home.example.com")),
            ("http://127.0.0.1:7780/station/h%3Akitchen", Some("http://127.0.0.1:7780/station/h%3Akitchen")),
            ("duowave-panel://panel/", Some("duowave-panel://panel")),
            ("duowave-panel://panel/station/h%3Akitchen", Some("duowave-panel://panel/station/h%3Akitchen")),
            ("duowave-panel://panel.a.com", None),
            ("duowave-panel://other", None),
            ("http://[::1]:7780", None),
            ("http://a.com/x; script-src *", None),
            ("http://a.com/x,https://b.com", None),
            ("http://me:pass@a.com", None),
            ("http://a.com/?x=1", None),
            ("file:///etc", None),
            ("", None),
        ] {
            assert_eq!(plain_at(at).as_deref(), plain, "{at}");
        }
    }

    #[test]
    fn a_page_has_its_own_folder_and_nothing_else_of_the_gateway() {
        for folder in ["http://127.0.0.1:7780/app-window/result/1/", "duowave-panel://panel/app-window/result/1/"] {
            for (runs, room) in [(Runs::Page, "sandbox allow-scripts allow-forms; "), (Runs::Nothing, "sandbox; ")] {
                let policy = policy(Some(folder), runs);
                assert!(policy.starts_with(room), "{policy}");
                for kind in ["script", "style", "img", "media", "font", "worker", "connect"] {
                    let said = format!("; {kind}-src {folder}");
                    assert!(
                        policy.split_once(&said).is_some_and(|(_, rest)| rest.starts_with([' ', ';'])),
                        "{said} in {policy}"
                    );
                }
                // Not by the word that also means the panel's files and its API, and that an iPhone does not know there.
                assert_eq!(
                    policy.matches("'self'").count(),
                    policy.matches("frame-ancestors 'self'").count(),
                    "{policy}"
                );
            }
        }
        let unnamed = policy(None, Runs::Page);
        assert!(unnamed.contains("script-src 'self' ") && unnamed.contains("connect-src 'none';"), "{unnamed}");
    }
}
