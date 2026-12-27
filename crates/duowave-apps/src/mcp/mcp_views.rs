//! The windows of MCP servers' tools on our side (MCP Apps, docs/plans/mcp-apps.md, stages 1 and 3). A call of a tool
//! with a window makes a view: who made it, where, the server, the tool, its arguments and result, the window's page by
//! its hash and the addresses the page may reach. A view is kept until it is closed or an hour passed, 20 at most on a
//! computer and 3 on the station; its random id is what the panel opens it by (`/mcp-view/<id>`).
//!
//! The pages are read from their own server (`resources/read` of its `ui://` resource), their type checked, their size
//! capped (2 MB on a computer, 512 KB on the station), and kept in memory by their sha256 — never on a disk, so the
//! station's small flash keeps none. A page is served with a content policy built only from what its server declares
//! in `_meta.ui.csp` and the owner approved: nothing declared is the spec's default, no connection anywhere
//! (`connect-src 'none'`). The room's own script goes first in its `<head>`, allowed by its hash (`ROOM_SCRIPT`): an
//! in-memory storage, for the frame has no origin of its own, so the page's code that touches storage on start does not
//! fail and nothing stays after the window closes. Every closed page, whoever made it, is answered with its `Fence`.
//!
//! What a window may write into the talk is limited here too (stage 3): one message per touch, three a minute; over
//! that the window is stopped.

use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::http::{header, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::mcp_connection::UI_MIME;
use super::mcp_tools::{reads_only, tool_title, ListedTool};
use crate::connectors::page::{attribute, spans};
use crate::core::identity::{Principal, PrincipalKind, Role};
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::talk::results::{Shown, Windows};

/// «Окна MCP-серверов» (docs/plans/mcp-apps.md, decision 3): one switch for all servers, on until a person turns it
/// off (`WINDOWS_AT_FIRST`). On, the servers hear that the gateway shows windows, and a tool's call with a window makes
/// a view.
pub const WINDOWS: SettingDefinition<bool> = SettingDefinition {
    key: "mcp.windows",
    scope: SettingScope::Global,
    description: "Окна MCP-серверов",
    sensitive: false,
    parse: Value::as_bool,
};

/// The switch where nobody touched it (docs/plans/chat-flow.md, section 3): a home that turned it off stays off.
pub const WINDOWS_AT_FIRST: bool = true;

/// The most of a window's page, and of a call's result kept for its window.
pub const PAGE_MAX: usize = if cfg!(feature = "station") { 512 * 1024 } else { 2 * 1024 * 1024 };
/// Views kept at most: the oldest goes first.
pub const VIEWS_MAX: usize = if cfg!(feature = "station") { 3 } else { 20 };
/// A view lives this long unless it is closed sooner.
pub const VIEW_LIFE: Duration = Duration::from_secs(60 * 60);
/// Pages kept beyond those of the open views, in bytes: a few on a computer, none on the station.
const PAGES_SPARE: usize = if cfg!(feature = "station") { 0 } else { 8 * 1024 * 1024 };
/// A page read is used again for this long without asking its server.
const PAGE_FRESH: Duration = Duration::from_secs(10 * 60);
/// The pages' reads remembered at most (their hash and declared addresses: small).
const READS_MAX: usize = 256;
/// Addresses a page may declare, of each kind.
const DOMAINS_MAX: usize = 32;
/// A window's messages into the talk in a minute at most (stage 3).
pub const MESSAGES_A_MINUTE: usize = 3;
/// A message's characters at most.
pub const MESSAGE_MAX: usize = 500;
/// A window's context for the model, characters at most.
pub const CONTEXT_MAX: usize = 2000;
/// A message right after a touch: the panel saw the focus move into the frame this long before at most.
pub const TOUCH_MS: u64 = 3000;
/// A window's log lines a minute at most; the rest is dropped.
const LOGS_A_MINUTE: usize = 20;

/// What goes first into every closed page: `localStorage` and `sessionStorage` that work in a frame of no origin and are
/// forgotten with it, and no WebRTC, for which a content policy has no word: by it a page would send anything anywhere.
pub const ROOM_SCRIPT: &str = "(function(){function S(){var d=new Map();return{get length(){return d.size},\
key:function(i){var k=Array.from(d.keys());return i>=0&&i<k.length?k[i]:null},\
getItem:function(k){k=String(k);return d.has(k)?d.get(k):null},\
setItem:function(k,v){d.set(String(k),String(v))},removeItem:function(k){d.delete(String(k))},\
clear:function(){d.clear()}}}[\"localStorage\",\"sessionStorage\"].forEach(function(n){\
try{Object.defineProperty(window,n,{value:S(),configurable:true,enumerable:true})}catch(e){}});\
[\"RTCPeerConnection\",\"webkitRTCPeerConnection\"].forEach(function(n){\
try{Object.defineProperty(window,n,{value:undefined,writable:false,configurable:false})}catch(e){}})})();";

/// The addresses a window's page declares it needs (`_meta.ui.csp`), each kind as the spec maps it: `connect` for
/// fetch and sockets, `resource` for scripts, styles, pictures, fonts and media, `frame` for frames inside it,
/// `baseUri` for its base address. Only plain origins over https or wss, never this house's own addresses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Domains {
    pub connect: Vec<String>,
    pub resource: Vec<String>,
    pub frame: Vec<String>,
    pub base_uri: Vec<String>,
}

impl Domains {
    /// The addresses as a page's `_meta.ui` declares them; what is not a plain public origin is left out.
    pub fn declared(ui: &Value) -> Domains {
        let csp = ui.get("csp");
        let kind = |key: &str| -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            for text in csp.and_then(|csp| csp.get(key)).and_then(Value::as_array).into_iter().flatten() {
                if let Some(origin) = text.as_str().and_then(clean_origin) {
                    if !out.contains(&origin) && out.len() < DOMAINS_MAX {
                        out.push(origin);
                    }
                }
            }
            out
        };
        Domains {
            connect: kind("connectDomains"),
            resource: kind("resourceDomains"),
            frame: kind("frameDomains"),
            base_uri: kind("baseUriDomains"),
        }
    }

    /// Every address of every kind, once, in order.
    pub fn all(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for origin in self.connect.iter().chain(&self.resource).chain(&self.frame).chain(&self.base_uri) {
            if !all.contains(origin) {
                all.push(origin.clone());
            }
        }
        all
    }

    /// Only the addresses the owner approved.
    pub fn only(&self, approved: &[String]) -> Domains {
        let keep = |list: &Vec<String>| list.iter().filter(|origin| approved.contains(origin)).cloned().collect();
        Domains {
            connect: keep(&self.connect),
            resource: keep(&self.resource),
            frame: keep(&self.frame),
            base_uri: keep(&self.base_uri),
        }
    }
}

/// A declared address as a plain origin (`https://cdn.example.com`, `https://*.example.com`, `wss://host:8443`), or
/// None: another scheme, a path or anything a content policy would read as more, a bare `*`, a wildcard over a whole
/// top-level domain, an address of this house (a name without a dot, `localhost`, `.local`, an IP address).
pub fn clean_origin(text: &str) -> Option<String> {
    let text = text.trim().to_ascii_lowercase();
    let (scheme, rest) = text.split_once("://")?;
    if !matches!(scheme, "https" | "wss") {
        return None;
    }
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let (host, port) = match rest.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    if let Some(port) = port {
        if port.is_empty() || port.len() > 5 || !port.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
    }
    let name = host.strip_prefix("*.").unwrap_or(host);
    let labels: Vec<&str> = name.split('.').collect();
    let label_ok = |label: &&str| {
        !label.is_empty()
            && label.len() <= 63
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    if labels.len() < 2 || !labels.iter().all(label_ok) {
        return None;
    }
    // An address of numbers is an IP address: of this house or not, never a declared domain.
    if labels.iter().all(|label| label.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let last = labels[labels.len() - 1];
    if matches!(last, "localhost" | "local" | "lan" | "home" | "internal" | "arpa") {
        return None;
    }
    Some(match port {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    })
}

/// A window's page as its server gave it: where it is, its hash, the page itself, the addresses it declares and
/// whether it asks for a border.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub uri: String,
    pub hash: String,
    pub html: Arc<str>,
    pub domains: Domains,
    pub prefers_border: Option<bool>,
}

/// Why a page was not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PageError {
    #[error("the server gave no page at {0}")]
    Missing(String),
    #[error("not a window's page: {0}")]
    Type(String),
    #[error("the page is too big: {0} bytes")]
    Big(usize),
    #[error("the page is not text: {0}")]
    Text(String),
}

/// The page out of a `resources/read` result: the item of that address (else the first), of the window's type, at
/// most `PAGE_MAX`. Its `_meta.ui` (the item's, else the result's) says the addresses it needs.
pub fn page_of(uri: &str, read: &Value) -> Result<Page, PageError> {
    let contents = read.get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
    let item = contents
        .iter()
        .find(|item| item.get("uri").and_then(Value::as_str) == Some(uri))
        .or_else(|| contents.first())
        .ok_or_else(|| PageError::Missing(uri.to_string()))?;
    let mime = item.get("mimeType").and_then(Value::as_str).unwrap_or_default();
    if !is_window_type(mime) {
        return Err(PageError::Type(mime.chars().take(80).collect()));
    }
    let bytes = match (item.get("text").and_then(Value::as_str), item.get("blob").and_then(Value::as_str)) {
        (Some(text), _) => text.as_bytes().to_vec(),
        (None, Some(blob)) => {
            if blob.len() / 4 * 3 > PAGE_MAX + 3 {
                return Err(PageError::Big(blob.len() / 4 * 3));
            }
            base64::engine::general_purpose::STANDARD
                .decode(blob.trim())
                .map_err(|error| PageError::Text(error.to_string()))?
        }
        (None, None) => return Err(PageError::Missing(uri.to_string())),
    };
    if bytes.len() > PAGE_MAX {
        return Err(PageError::Big(bytes.len()));
    }
    let hash = hex::encode(Sha256::digest(&bytes));
    let html = String::from_utf8(bytes).map_err(|error| PageError::Text(error.to_string()))?;
    let ui = item
        .get("_meta")
        .and_then(|meta| meta.get("ui"))
        .or_else(|| read.get("_meta").and_then(|meta| meta.get("ui")))
        .cloned()
        .unwrap_or(Value::Null);
    Ok(Page {
        uri: uri.to_string(),
        hash,
        html: Arc::from(html),
        domains: Domains::declared(&ui),
        prefers_border: ui.get("prefersBorder").and_then(Value::as_bool),
    })
}

/// `text/html;profile=mcp-app`, whatever the case and the spaces.
fn is_window_type(mime: &str) -> bool {
    let plain: String = mime.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    plain == UI_MIME
}

/// A fence's headers. Whoever makes such an answer anew on its way carries them on (placement/proxy.rs).
pub const FENCE: [&str; 3] = [POLICY, ALLOWLIST, LOOKUPS];
const POLICY: &str = "content-security-policy";
const ALLOWLIST: &str = "connection-allowlist";
const LOOKUPS: &str = "x-dns-prefetch-control";

/// The panel's address in the phone's app on an iPhone: a scheme of the app's own, which nothing on a network answers.
/// There WebKit finds nothing by `'self'` in the policy of a page in a sandboxed frame, though under http it does. So a
/// policy that lets such a page load the gateway's own files says where they are.
pub const PHONE_PANEL: &str = "duowave-panel://panel";

/// What a closed page may reach, as its answer says it to the browser.
///
/// A content policy has no word for two ways out: WebRTC, and a connection or a name looked up ahead of time
/// (`rel="preconnect"`, `dns-prefetch`). Chrome and its kin have one, `Connection-Allowlist` (tried in Chrome 159): the
/// page opens nothing but the address it came from. It refuses every redirect as well, so a window that was let reach
/// addresses of its own goes without it. No other browser has such a word. There `ROOM_SCRIPT` takes WebRTC away and
/// `with_scripts` takes the early links out, which is enough for a page that means no harm; one that sets out to send
/// something is held by the apps that show the panel (desktop/src-tauri/src/closed_pages.rs, docs/plans/phone-tasks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    pub policy: String,
    /// It was let reach no address but this gateway's own.
    pub alone: bool,
}

impl Fence {
    /// The page as it is answered: a page, kept by nobody, with its fence.
    pub fn page(&self, html: String) -> Response {
        let mut response = html.into_response();
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        self.around(response)
    }

    /// The answer with the fence on it. A policy that cannot be a header is no answer at all.
    pub fn around(&self, mut response: Response) -> Response {
        let Ok(policy) = HeaderValue::from_str(&self.policy) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let headers = response.headers_mut();
        headers.insert(HeaderName::from_static(POLICY), policy);
        headers.insert(HeaderName::from_static(LOOKUPS), HeaderValue::from_static("off"));
        if self.alone {
            headers.insert(HeaderName::from_static(ALLOWLIST), HeaderValue::from_static("(response-origin)"));
        }
        response
    }
}

/// The page as a window is served: the room's script first in its `<head>` and each of `extra` right after it, line ends
/// as the browser reads them (`\n`, so the hashes are of what it reads), and its fence from `domains` and the inline
/// scripts' hashes.
pub fn page_and_fence(html: &str, domains: &Domains, extra: &[&str]) -> (String, Fence) {
    let page = with_scripts(html, extra).replace("\r\n", "\n").replace('\r', "\n");
    let policy = policy(domains, &script_hashes(&page));
    (page, Fence { policy, alone: domains.all().is_empty() })
}

/// The page with the room's script and then `extra`, each an inline script, first in its `<head>` (or right after
/// `<html>`, or the doctype, or at the start), and without its early links.
pub fn with_scripts(html: &str, extra: &[&str]) -> String {
    let html = &*without_early_links(html);
    let mut script = format!("<script>{ROOM_SCRIPT}</script>");
    for more in extra {
        script.push_str(&format!("<script>{more}</script>"));
    }
    let lower = html.to_ascii_lowercase();
    let after = |tag: &str| -> Option<usize> {
        let mut from = 0;
        while let Some(found) = lower[from..].find(tag) {
            let at = from + found;
            let next = lower.as_bytes().get(at + tag.len()).copied();
            // `<head>` or `<head …>`, not `<header>`.
            if matches!(next, Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'/')) {
                return lower[at..].find('>').map(|close| at + close + 1);
            }
            from = at + tag.len();
        }
        None
    };
    let at = after("<head").or_else(|| after("<html")).or_else(|| after("<!doctype")).unwrap_or(0);
    format!("{}{script}{}", &html[..at], &html[at..])
}

/// The page without the links that only open a connection ahead of time. Pages are full of them (a font's far server), and
/// what they lead to is closed to the page anyway. What a script holds is no markup and stays.
fn without_early_links(html: &str) -> Cow<'_, str> {
    let lower = html.to_ascii_lowercase();
    let scripts = spans(&lower, "script");
    let mut kept = String::new();
    let (mut from, mut at) = (0, 0);
    while let Some(start) = lower[at..].find("<link").map(|found| at + found) {
        let Some(end) = lower[start..].find('>').map(|found| start + found + 1) else { break };
        at = end;
        let rel = attribute(&html[start..end], "rel").unwrap_or_default().to_ascii_lowercase();
        let early = rel.split_ascii_whitespace().any(|word| matches!(word, "preconnect" | "dns-prefetch"));
        if early && !scripts.iter().any(|(open, _, close)| (*open..*close).contains(&start)) {
            kept.push_str(&html[from..start]);
            from = end;
        }
    }
    if from == 0 {
        return Cow::Borrowed(html);
    }
    kept.push_str(&html[from..]);
    Cow::Owned(kept)
}

/// The hashes of a page's inline scripts (those without `src`), as a content policy names them.
pub fn script_hashes(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut hashes: Vec<String> = Vec::new();
    let mut from = 0;
    while let Some(found) = lower[from..].find("<script") {
        let start = from + found;
        let Some(close) = lower[start..].find('>') else { break };
        let attributes = &lower[start + "<script".len()..start + close];
        let body_at = start + close + 1;
        let Some(end) = lower[body_at..].find("</script") else { break };
        let starts_word = attributes.is_empty() || attributes.starts_with(|c: char| c.is_whitespace() || c == '/');
        if starts_word && !has_src(attributes) {
            let body = &html.as_bytes()[body_at..body_at + end];
            let hash = format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(Sha256::digest(body)));
            if !hashes.contains(&hash) {
                hashes.push(hash);
            }
        }
        from = body_at + end + "</script".len();
    }
    hashes
}

/// Whether a script's attributes name a `src`.
fn has_src(attributes: &str) -> bool {
    attributes
        .split(|c: char| c.is_whitespace())
        .any(|part| part == "src" || part.starts_with("src=") || part.starts_with("src "))
}

/// The page's content policy: a sandbox of no origin (scripts and forms only — no same origin, no popups, no
/// navigation of the panel), its inline scripts by their hashes, and of the addresses only those declared and
/// approved, each where the spec puts its kind. Nothing declared: no connection, no frame, no address to load from.
/// Framed only by the panel.
pub fn policy(domains: &Domains, scripts: &[String]) -> String {
    let joined = |first: &[&str], more: &[String]| -> String {
        let all: Vec<&str> = first.iter().copied().chain(more.iter().map(String::as_str)).collect();
        if all.is_empty() {
            "'none'".to_string()
        } else {
            all.join(" ")
        }
    };
    let script_sources: Vec<String> = scripts.iter().cloned().chain(domains.resource.iter().cloned()).collect();
    [
        "sandbox allow-scripts allow-forms".to_string(),
        "default-src 'none'".to_string(),
        format!("script-src {}", joined(&[], &script_sources)),
        format!("style-src {}", joined(&["'unsafe-inline'"], &domains.resource)),
        format!("img-src {}", joined(&["data:", "blob:"], &domains.resource)),
        format!("media-src {}", joined(&["data:", "blob:"], &domains.resource)),
        format!("font-src {}", joined(&["data:"], &domains.resource)),
        format!("connect-src {}", joined(&[], &domains.connect)),
        format!("frame-src {}", joined(&[], &domains.frame)),
        format!(
            "base-uri {}",
            if domains.base_uri.is_empty() { "'self'".to_string() } else { domains.base_uri.join(" ") }
        ),
        "object-src 'none'".to_string(),
        "form-action 'none'".to_string(),
        "frame-ancestors 'self'".to_string(),
    ]
    .join("; ")
}

/// A call's result for its window: as it came, or — past `PAGE_MAX` — its text only.
pub fn result_for_window(whole: &Value, text: &str, is_error: bool) -> Value {
    let size = serde_json::to_string(whole).map(|text| text.len()).unwrap_or(usize::MAX);
    if size <= PAGE_MAX && whole.is_object() {
        return whole.clone();
    }
    serde_json::json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

/// A view: the window of one call, as the panel opens it.
#[derive(Debug, Clone)]
pub struct View {
    pub id: String,
    /// Who made the call: the person whose talk it was (a household's voice — anyone of the home).
    pub principal: Principal,
    /// Where the call was made: the computer, or a station.
    pub device: String,
    pub server: String,
    pub server_title: String,
    pub tool: ListedTool,
    pub arguments: Map<String, Value>,
    pub result: Value,
    /// The tool's text, as the model read it.
    pub text: String,
    pub uri: String,
    /// The page's hash: its key in the pages kept.
    pub page: String,
    /// The addresses the page may reach: declared and approved.
    pub allowed: Domains,
    /// Declared but not approved: shown without them, the owner may approve them.
    pub asked: Vec<String>,
    pub prefers_border: Option<bool>,
    /// What the window said into the talk, as people read it.
    pub said: Vec<String>,
    /// Stopped: it wrote too often.
    pub stopped: bool,
    /// The agent's work the window stands at (docs/plans/own-agent/result-cards.md, stage 7): its messages go to the
    /// agent, not into the talk.
    pub work: Option<String>,
    /// What an agent's window last gave for the agent's model (`ui/update-model-context`): it rides with its next
    /// message.
    pub context: Option<String>,
    made: Instant,
    sent: VecDeque<Instant>,
    /// The questions a window's messages of its own asked, in the last minute: as many as the messages it may send.
    asks: VecDeque<Instant>,
    touch: Option<(Option<u64>, Instant)>,
    logs: VecDeque<Instant>,
}

/// What a view is made of.
pub struct NewView {
    pub principal: Principal,
    pub device: String,
    pub server: String,
    pub server_title: String,
    pub tool: ListedTool,
    pub arguments: Map<String, Value>,
    pub result: Value,
    pub text: String,
    pub page: Page,
    /// The addresses the owner approved for this tool's window; none — none yet.
    pub approved: Option<Vec<String>>,
}

impl View {
    /// A view of a call, and its page: the page is kept apart, by its hash.
    pub fn of(new: NewView) -> (View, Page) {
        let approved = new.approved.unwrap_or_default();
        let asked: Vec<String> =
            new.page.domains.all().into_iter().filter(|origin| !approved.contains(origin)).collect();
        let view = View {
            id: crate::utils::ids::random_hex(16),
            principal: new.principal,
            device: new.device,
            server: new.server,
            server_title: new.server_title,
            tool: new.tool,
            arguments: new.arguments,
            result: new.result,
            text: new.text,
            uri: new.page.uri.clone(),
            page: new.page.hash.clone(),
            allowed: new.page.domains.only(&approved),
            asked,
            prefers_border: new.page.prefers_border,
            said: Vec::new(),
            stopped: false,
            work: None,
            context: None,
            made: Instant::now(),
            sent: VecDeque::new(),
            asks: VecDeque::new(),
            touch: None,
            logs: VecDeque::new(),
        };
        (view, new.page)
    }

    /// What it holds, for the home's results (docs/plans/task-threads.md, section 8): its page, what it was given, the
    /// addresses it could reach, and whether its tool only reads, so that «Обновить» may ask the server again.
    pub fn held(self, page: &str) -> Shown {
        let data = json!({
            "server": self.server,
            "serverTitle": self.server_title,
            "tool": self.tool.name,
            "toolTitle": tool_title(&self.tool),
            "toolInfo": self.tool.whole(),
            "arguments": self.arguments,
            "result": self.result,
            "uri": self.uri,
            "allowed": self.allowed,
            "prefersBorder": self.prefers_border,
            "readOnly": reads_only(&self.tool),
        });
        Shown { page: page.to_string(), data, from: Some(self.server_title) }
    }

    /// Whether this person may see the window: its own person, or the admin; a household's view, or an agent's (at its
    /// work in the chat) — anyone of the home.
    pub fn seen_by(&self, caller: &Principal) -> bool {
        if caller.kind != PrincipalKind::User {
            return false;
        }
        match self.principal.kind {
            PrincipalKind::User => caller.id == self.principal.id || caller.role == Some(Role::Admin),
            _ => true,
        }
    }

    /// Whether it is still open.
    pub fn alive(&self) -> bool {
        !self.stopped && self.made.elapsed() < VIEW_LIFE
    }
}

/// What an open window holds, for the home's results.
impl Windows for Views {
    fn shown(&self, view: &str) -> Option<Shown> {
        let view = self.get(view)?;
        let page = self.lock().pages.get(&view.page)?.html.clone();
        Some(view.held(&page))
    }
}

/// What a window's message may do now (stage 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    /// It goes into the talk.
    Goes,
    /// The window wrote by itself: the person is asked first.
    Ask,
    /// Over the limits: the window is stopped.
    Stopped,
}

struct Kept {
    html: Arc<str>,
    used: Instant,
}

#[derive(Clone)]
struct Read {
    hash: String,
    domains: Domains,
    prefers_border: Option<bool>,
    at: Instant,
}

#[derive(Default)]
struct Inner {
    views: Vec<View>,
    pages: HashMap<String, Kept>,
    /// The last read of each server's page: by the server's id and the page's address.
    reads: HashMap<(String, String), Read>,
}

impl Inner {
    /// Views older than an hour go, then the oldest past the limit; pages no view holds go past the spare room.
    fn tidy(&mut self) {
        self.views.retain(|view| view.made.elapsed() < VIEW_LIFE);
        while self.views.len() > VIEWS_MAX {
            self.views.remove(0);
        }
        let held: Vec<String> = self.views.iter().map(|view| view.page.clone()).collect();
        let mut spare: Vec<(String, usize, Instant)> = self
            .pages
            .iter()
            .filter(|(hash, _)| !held.contains(hash))
            .map(|(hash, kept)| (hash.clone(), kept.html.len(), kept.used))
            .collect();
        spare.sort_by_key(|(_, _, used)| std::cmp::Reverse(*used));
        let mut room = PAGES_SPARE;
        for (hash, size, _) in spare {
            if size <= room {
                room -= size;
            } else {
                self.pages.remove(&hash);
            }
        }
        if self.reads.len() > READS_MAX {
            let mut oldest: Vec<((String, String), Instant)> =
                self.reads.iter().map(|(key, read)| (key.clone(), read.at)).collect();
            oldest.sort_by_key(|(_, at)| *at);
            for (key, _) in oldest.into_iter().take(self.reads.len() - READS_MAX) {
                self.reads.remove(&key);
            }
        }
    }
}

/// The views and the pages, in memory.
#[derive(Default)]
pub struct Views {
    inner: Mutex<Inner>,
}

impl Views {
    pub fn new() -> Arc<Views> {
        Arc::new(Views::default())
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A server's page read a short while ago and still kept: used again without asking the server.
    pub fn fresh(&self, server: &str, uri: &str) -> Option<Page> {
        let mut inner = self.lock();
        let read = inner.reads.get(&(server.to_string(), uri.to_string())).cloned()?;
        if read.at.elapsed() > PAGE_FRESH {
            return None;
        }
        let kept = inner.pages.get_mut(&read.hash)?;
        kept.used = Instant::now();
        Some(Page {
            uri: uri.to_string(),
            hash: read.hash,
            html: kept.html.clone(),
            domains: read.domains,
            prefers_border: read.prefers_border,
        })
    }

    /// A page just read from its server: kept by its hash, its read remembered.
    pub fn keep_page(&self, server: &str, page: &Page) {
        let mut inner = self.lock();
        inner.pages.insert(page.hash.clone(), Kept { html: page.html.clone(), used: Instant::now() });
        inner.reads.insert(
            (server.to_string(), page.uri.clone()),
            Read {
                hash: page.hash.clone(),
                domains: page.domains.clone(),
                prefers_border: page.prefers_border,
                at: Instant::now(),
            },
        );
    }

    /// The addresses a server's page declared at its last read; None — not read yet.
    pub fn declared(&self, server: &str, uri: &str) -> Option<Domains> {
        self.lock().reads.get(&(server.to_string(), uri.to_string())).map(|read| read.domains.clone())
    }

    /// Drops what no view holds past the spare room (after the pages were read ahead).
    pub fn trim(&self) {
        self.lock().tidy();
    }

    /// A new view of a call; its id.
    pub fn add(&self, new: NewView) -> String {
        let (view, page) = View::of(new);
        let id = view.id.clone();
        let mut inner = self.lock();
        inner.pages.entry(page.hash).or_insert(Kept { html: page.html, used: Instant::now() });
        inner.views.push(view);
        inner.tidy();
        id
    }

    /// A view while it is kept (an ended one too, until it goes): a copy.
    pub fn get(&self, id: &str) -> Option<View> {
        let mut inner = self.lock();
        inner.tidy();
        inner.views.iter().find(|view| view.id == id).cloned()
    }

    /// Whether a view is open now: kept, not stopped.
    pub fn alive(&self, id: &str) -> bool {
        self.get(id).is_some_and(|view| view.alive())
    }

    /// The page of an open view as it is served, and its fence.
    pub fn served(&self, id: &str) -> Option<(String, Fence)> {
        let (html, allowed) = {
            let mut inner = self.lock();
            inner.tidy();
            let view = inner.views.iter().find(|view| view.id == id && view.alive())?;
            let (hash, allowed) = (view.page.clone(), view.allowed.clone());
            let kept = inner.pages.get_mut(&hash)?;
            kept.used = Instant::now();
            (kept.html.clone(), allowed)
        };
        Some(page_and_fence(&html, &allowed, &[]))
    }

    /// The view closed; the view as it was.
    pub fn remove(&self, id: &str) -> Option<View> {
        let mut inner = self.lock();
        let at = inner.views.iter().position(|view| view.id == id)?;
        let view = inner.views.remove(at);
        inner.tidy();
        Some(view)
    }

    /// The window stands at an agent's work: its messages go to that work's agent. Whether the view is kept.
    pub fn set_work(&self, id: &str, work: &str) -> bool {
        let mut inner = self.lock();
        let Some(view) = inner.views.iter_mut().find(|view| view.id == id) else { return false };
        view.work = Some(work.to_string());
        true
    }

    /// What an agent's window gives the agent's model now: the latest only, none forgets it.
    pub fn set_context(&self, id: &str, context: Option<String>) {
        if let Some(view) = self.lock().views.iter_mut().find(|view| view.id == id) {
            view.context = context;
        }
    }

    /// Every view goes: the windows were turned off.
    pub fn clear(&self) {
        let mut inner = self.lock();
        inner.views.clear();
        inner.reads.clear();
        inner.tidy();
    }

    /// A server's views go with it, and its pages' reads.
    pub fn forget_server(&self, server: &str) {
        let mut inner = self.lock();
        inner.views.retain(|view| view.server != server);
        inner.reads.retain(|(of, _), _| of != server);
        inner.tidy();
    }

    /// A window's message into the talk (stage 3): after a touch of the window (`touch`: when the panel saw the focus
    /// move into it, or the moment itself when the panel does not say) it goes; one the window sends by itself goes
    /// once the person agreed (`asked`), else they are asked first. One message per touch, three a minute, and as
    /// many questions: past that the window is stopped. None — no such view.
    pub fn message(&self, id: &str, touched: bool, touch: Option<u64>, asked: bool, text: &str) -> Option<Message> {
        let mut inner = self.lock();
        inner.tidy();
        let view = inner.views.iter_mut().find(|view| view.id == id)?;
        if view.stopped {
            return Some(Message::Stopped);
        }
        let now = Instant::now();
        let minute = |list: &mut VecDeque<Instant>| {
            while list.front().is_some_and(|at| now.duration_since(*at) > Duration::from_secs(60)) {
                list.pop_front();
            }
        };
        if !touched && !asked {
            minute(&mut view.asks);
            if view.asks.len() >= MESSAGES_A_MINUTE {
                view.stopped = true;
                return Some(Message::Stopped);
            }
            view.asks.push_back(now);
            return Some(Message::Ask);
        }
        minute(&mut view.sent);
        // The same touch: the same moment the panel named, or, unnamed, within the touch's own seconds.
        let same_touch = touched
            && view.touch.as_ref().is_some_and(|(named, at)| match (named, touch) {
                (Some(named), Some(touch)) => *named == touch,
                _ => now.duration_since(*at) < Duration::from_millis(TOUCH_MS),
            });
        if same_touch || view.sent.len() >= MESSAGES_A_MINUTE {
            view.stopped = true;
            return Some(Message::Stopped);
        }
        view.sent.push_back(now);
        if touched {
            view.touch = Some((touch, now));
        }
        view.said.push(text.to_string());
        Some(Message::Goes)
    }

    /// Whether a window's log line is taken: 20 a minute, the rest is dropped.
    pub fn log_taken(&self, id: &str) -> bool {
        let mut inner = self.lock();
        let Some(view) = inner.views.iter_mut().find(|view| view.id == id && view.alive()) else { return false };
        let now = Instant::now();
        while view.logs.front().is_some_and(|at| now.duration_since(*at) > Duration::from_secs(60)) {
            view.logs.pop_front();
        }
        if view.logs.len() >= LOGS_A_MINUTE {
            return false;
        }
        view.logs.push_back(now);
        true
    }

    /// How many views are kept and how many pages (the tests, the log).
    pub fn counts(&self) -> (usize, usize) {
        let inner = self.lock();
        (inner.views.len(), inner.pages.len())
    }
}

/// A window's text for the model or the talk: its text parts, else its structured content as compact JSON; at most
/// `max` characters.
pub fn text_of(content: Option<&Value>, structured: Option<&Value>, max: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    for item in content.and_then(Value::as_array).into_iter().flatten() {
        if item.get("type").and_then(Value::as_str) == Some("text") {
            if let Some(text) = item.get("text").and_then(Value::as_str) {
                parts.push(text.trim().to_string());
            }
        }
    }
    if let Some(structured) = structured.filter(|value| !value.is_null()) {
        parts.push(structured.to_string());
    }
    let joined = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n");
    joined.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::{household_principal, user_principal};

    fn page(html: &str, ui: Value) -> Page {
        page_of(
            "ui://w/page",
            &json!({ "contents": [{ "uri": "ui://w/page", "mimeType": UI_MIME, "text": html, "_meta": { "ui": ui } }] }),
        )
        .unwrap()
    }

    fn new_view(page: Page, approved: Option<Vec<String>>) -> NewView {
        NewView {
            principal: user_principal("u1", "Аня", Role::Member, None),
            device: "computer".into(),
            server: "weather".into(),
            server_title: "Погода".into(),
            tool: ListedTool::from_json(json!({ "name": "forecast" })).unwrap(),
            arguments: Map::new(),
            result: json!({ "content": [] }),
            text: "21°".into(),
            page,
            approved,
        }
    }

    fn directive(policy: &str, name: &str) -> String {
        policy.split("; ").find(|part| part.starts_with(name)).unwrap_or_default().to_string()
    }

    #[test]
    fn builds_the_content_policy_only_from_what_the_page_declares_nothing_declared_reaches_nothing() {
        let none = policy(&Domains::default(), &["'sha256-abc'".to_string()]);
        assert_eq!(directive(&none, "connect-src"), "connect-src 'none'");
        assert_eq!(directive(&none, "frame-src"), "frame-src 'none'");
        assert_eq!(directive(&none, "script-src"), "script-src 'sha256-abc'");
        assert_eq!(directive(&none, "img-src"), "img-src data: blob:");
        assert_eq!(directive(&none, "base-uri"), "base-uri 'self'");
        assert_eq!(directive(&none, "frame-ancestors"), "frame-ancestors 'self'");
        assert_eq!(directive(&none, "object-src"), "object-src 'none'");
        assert!(none.starts_with("sandbox allow-scripts allow-forms; default-src 'none'"));
        assert!(!none.contains("allow-same-origin") && !none.contains("unsafe-eval"));

        let declared = Domains::declared(&json!({ "csp": {
            "connectDomains": ["https://api.weather.example", "http://plain.example", "https://api.weather.example"],
            "resourceDomains": ["https://*.cdn.example", "https://cdn.example/path"],
            "frameDomains": ["https://www.youtube.com"],
            "baseUriDomains": ["https://base.example"],
        } }));
        assert_eq!(declared.connect, ["https://api.weather.example"], "https or wss only, once");
        assert_eq!(declared.resource, ["https://*.cdn.example"], "an origin, never a path");
        let all = policy(&declared, &[]);
        assert_eq!(directive(&all, "connect-src"), "connect-src https://api.weather.example");
        assert_eq!(directive(&all, "script-src"), "script-src https://*.cdn.example");
        assert_eq!(directive(&all, "style-src"), "style-src 'unsafe-inline' https://*.cdn.example");
        assert_eq!(directive(&all, "font-src"), "font-src data: https://*.cdn.example");
        assert_eq!(directive(&all, "frame-src"), "frame-src https://www.youtube.com");
        assert_eq!(directive(&all, "base-uri"), "base-uri https://base.example");
        let approved = declared.only(&["https://www.youtube.com".to_string()]);
        let some = policy(&approved, &[]);
        assert_eq!(directive(&some, "connect-src"), "connect-src 'none'", "not approved: left out");
        assert_eq!(directive(&some, "frame-src"), "frame-src https://www.youtube.com");
    }

    #[test]
    fn takes_only_plain_public_origins_from_a_declaration() {
        assert_eq!(clean_origin(" HTTPS://Api.Example.com/ ").as_deref(), Some("https://api.example.com"));
        assert_eq!(clean_origin("wss://live.example.com:8443").as_deref(), Some("wss://live.example.com:8443"));
        assert_eq!(clean_origin("https://*.example.com").as_deref(), Some("https://*.example.com"));
        for refused in [
            "*",
            "https://*",
            "https://*.com",
            "http://example.com",
            "https://localhost:7780",
            "https://printer.local",
            "https://192.168.1.10",
            "https://example.com/path",
            "https://example.com; script-src *",
            "https://example.com 'unsafe-inline'",
            "data:",
            "https://exa mple.com",
            "javascript://example.com",
        ] {
            assert_eq!(clean_origin(refused), None, "{refused}");
        }
    }

    #[test]
    fn takes_a_page_of_the_windows_type_within_its_size() {
        let read =
            |mime: &str, text: &str| json!({ "contents": [{ "uri": "ui://w/page", "mimeType": mime, "text": text }] });
        let taken = page_of("ui://w/page", &read("text/html; profile=mcp-app", "<html></html>")).unwrap();
        assert_eq!(taken.hash, hex::encode(Sha256::digest(b"<html></html>")));
        assert_eq!(taken.domains, Domains::default());
        assert!(matches!(page_of("ui://w/page", &read("text/html", "<html></html>")), Err(PageError::Type(_))));
        let big = "x".repeat(PAGE_MAX + 1);
        assert!(matches!(page_of("ui://w/page", &read(UI_MIME, &big)), Err(PageError::Big(_))));
        let blob = json!({ "contents": [{
            "uri": "ui://w/page", "mimeType": UI_MIME,
            "blob": base64::engine::general_purpose::STANDARD.encode("<p>hi</p>"),
        }] });
        assert_eq!(&*page_of("ui://w/page", &blob).unwrap().html, "<p>hi</p>");
        assert!(matches!(page_of("ui://w/page", &json!({ "contents": [] })), Err(PageError::Missing(_))));
        let bordered = page("<p></p>", json!({ "prefersBorder": false }));
        assert_eq!(bordered.prefers_border, Some(false));
    }

    /// Nothing declared: the browsers that have the word are told to open nothing else. With addresses of its own a window
    /// goes without it, for it refuses a redirect inside an allowed address too.
    #[test]
    fn a_page_that_reaches_nothing_is_told_so_twice() {
        let said = |domains: &Domains| {
            let (page, fence) = page_and_fence("<p>x</p>", domains, &[]);
            let headers = fence.page(page).headers().clone();
            FENCE.map(|name| headers.get(name).map(|value| value.to_str().unwrap().to_string()))
        };
        let [policy, allowlist, lookups] = said(&Domains::default());
        assert!(policy.unwrap().contains("connect-src 'none'"));
        assert_eq!((allowlist.as_deref(), lookups.as_deref()), (Some("(response-origin)"), Some("off")));
        let api = json!({ "csp": { "connectDomains": ["https://api.example.com"] } });
        let [policy, allowlist, lookups] = said(&Domains::declared(&api));
        assert!(policy.unwrap().contains("connect-src https://api.example.com;"));
        assert_eq!((allowlist, lookups.as_deref()), (None, Some("off")));
        let broken = Fence { policy: "default-src 'none'\r\nx: y".into(), alone: true };
        assert_eq!(broken.page("<p>x</p>".into()).status(), StatusCode::INTERNAL_SERVER_ERROR, "no fence, no page");
    }

    #[test]
    fn a_link_that_only_connects_early_is_taken_out_and_what_a_script_holds_stays() {
        for (page, without) in [
            ("<link rel=\"preconnect\" href=\"https://fonts.example\"><p>a</p>", "<p>a</p>"),
            ("<p>é</p><LINK href=https://a.example REL='dns-prefetch' crossorigin />é", "<p>é</p>é"),
            ("<link rel = \"Preconnect stylesheet\" href=\"https://a.example\">b", "b"),
            ("<link rel=\"stylesheet\" href=\"preconnect.css\">", "<link rel=\"stylesheet\" href=\"preconnect.css\">"),
            (
                "<script>w('<link rel=preconnect href=x>')</script>",
                "<script>w('<link rel=preconnect href=x>')</script>",
            ),
            ("<p>no links</p>", "<p>no links</p>"),
            ("<link rel=preconnect", "<link rel=preconnect"),
        ] {
            assert_eq!(without_early_links(page), without, "{page}");
        }
        assert!(with_scripts("<head><link rel=preconnect href=//a.example></head>", &[]).ends_with("</script></head>"));
        assert!(ROOM_SCRIPT.contains("\"RTCPeerConnection\"") && !ROOM_SCRIPT.contains("</"));
    }

    #[test]
    fn puts_the_rooms_script_first_in_the_head_and_allows_every_inline_script_by_its_hash() {
        let html = "<!DOCTYPE html><html><HEAD><title>t</title><script type=\"module\">run()</script>\
                    <script src=\"https://cdn.example/a.js\"></script></HEAD><body><header></header></body></html>";
        let served = with_scripts(html, &[]);
        let room = format!("<script>{ROOM_SCRIPT}</script>");
        assert!(served.starts_with(&format!("<!DOCTYPE html><html><HEAD>{room}<title>")), "{served}");
        let hashes = script_hashes(&served);
        let hash = |text: &str| {
            format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(Sha256::digest(text.as_bytes())))
        };
        assert_eq!(hashes, [hash(ROOM_SCRIPT), hash("run()")], "a script with src is not inline");
        assert!(with_scripts("<p>bare</p>", &[]).starts_with(&room));
        assert!(with_scripts("<html lang=\"ru\"><body></body></html>", &[])
            .starts_with(&format!("<html lang=\"ru\">{room}")));
        assert!(with_scripts("<!doctype html><p>x</p>", &[]).starts_with(&format!("<!doctype html>{room}")));
    }

    #[test]
    fn a_view_lives_an_hour_at_most_and_the_oldest_goes_past_the_limit_with_its_page() {
        let views = Views::default();
        let first = views.add(new_view(page("<p>1</p>", json!({})), None));
        assert_eq!(first.len(), 32);
        assert!(views.alive(&first));
        let (served, fence) = views.served(&first).unwrap();
        assert!(served.contains("<p>1</p>") && fence.policy.contains("connect-src 'none'"));
        for n in 0..VIEWS_MAX {
            views.add(new_view(page(&format!("<p>more {n}</p>"), json!({})), None));
        }
        assert!(!views.alive(&first), "the oldest went past the limit");
        assert!(views.served(&first).is_none());
        assert_eq!(views.counts().0, VIEWS_MAX);
        let kept = views.add(new_view(page("<p>2</p>", json!({})), None));
        let hour_ago = Instant::now().checked_sub(VIEW_LIFE + Duration::from_secs(1));
        if let Some(hour_ago) = hour_ago {
            views.lock().views.iter_mut().for_each(|view| view.made = hour_ago);
            assert!(!views.alive(&kept), "an hour passed");
            assert_eq!(views.counts().0, 0);
        }
    }

    #[test]
    fn a_window_shows_only_the_addresses_the_owner_approved_and_names_the_others() {
        let ui = json!({ "csp": { "connectDomains": ["https://api.example.com"], "resourceDomains": ["https://cdn.example.com"] } });
        let views = Views::default();
        let id = views.add(new_view(page("<p></p>", ui.clone()), Some(vec!["https://cdn.example.com".into()])));
        let view = views.get(&id).unwrap();
        assert_eq!(view.allowed.resource, ["https://cdn.example.com"]);
        assert!(view.allowed.connect.is_empty());
        assert_eq!(view.asked, ["https://api.example.com"]);
        let (_, fence) = views.served(&id).unwrap();
        assert_eq!(directive(&fence.policy, "connect-src"), "connect-src 'none'");
        assert!(!fence.alone, "it was let load from one");
        let none = views.add(new_view(page("<p></p>", ui), None));
        assert_eq!(views.get(&none).unwrap().asked, ["https://api.example.com", "https://cdn.example.com"]);
    }

    #[test]
    fn a_household_view_is_seen_by_anyone_of_the_home_a_persons_by_them_and_the_admin() {
        let views = Views::default();
        let id = views.add(new_view(page("<p></p>", json!({})), None));
        let view = views.get(&id).unwrap();
        assert!(view.seen_by(&user_principal("u1", "Аня", Role::Member, None)));
        assert!(view.seen_by(&user_principal("u9", "admin", Role::Admin, None)));
        assert!(!view.seen_by(&user_principal("u2", "Боря", Role::Member, None)));
        assert!(!view.seen_by(&household_principal(Role::Member, None)), "a person, not the household");
        let mut said = new_view(page("<p></p>", json!({})), None);
        said.principal = household_principal(Role::Member, None);
        let home = views.get(&views.add(said)).unwrap();
        assert!(home.seen_by(&user_principal("u2", "Боря", Role::Member, None)));
    }

    #[test]
    fn a_window_writes_once_per_touch_three_a_minute_and_is_stopped_past_that() {
        let views = Views::default();
        let id = views.add(new_view(page("<p></p>", json!({})), None));
        assert_eq!(views.message(&id, false, None, false, "сам"), Some(Message::Ask), "by itself: asked first");
        assert_eq!(views.message(&id, true, Some(100), false, "раз"), Some(Message::Goes));
        assert_eq!(views.message(&id, false, None, true, "два"), Some(Message::Goes), "the person agreed");
        assert_eq!(views.message(&id, true, Some(200), false, "три"), Some(Message::Goes));
        assert_eq!(
            views.message(&id, true, Some(300), false, "четыре"),
            Some(Message::Stopped),
            "a fourth in a minute"
        );
        assert!(!views.alive(&id));
        assert_eq!(views.get(&id).unwrap().said, ["раз", "два", "три"]);
        assert_eq!(views.message(&id, true, Some(400), false, "ещё"), Some(Message::Stopped));

        let again = views.add(new_view(page("<p></p>", json!({})), None));
        assert_eq!(views.message(&again, true, Some(100), false, "раз"), Some(Message::Goes));
        assert_eq!(views.message(&again, true, Some(100), false, "два"), Some(Message::Stopped), "one per touch");
        let unnamed = views.add(new_view(page("<p></p>", json!({})), None));
        assert_eq!(views.message(&unnamed, true, None, false, "раз"), Some(Message::Goes));
        assert_eq!(views.message(&unnamed, true, None, false, "два"), Some(Message::Stopped), "within the touch");
        assert_eq!(views.message("nope", true, None, false, "x"), None);
        let asking = views.add(new_view(page("<p></p>", json!({})), None));
        for _ in 0..MESSAGES_A_MINUTE {
            assert_eq!(views.message(&asking, false, None, false, "сам"), Some(Message::Ask));
        }
        assert_eq!(views.message(&asking, false, None, false, "сам"), Some(Message::Stopped), "a fourth question");
    }

    #[test]
    fn a_windows_text_is_its_text_parts_or_its_data_cut() {
        let content = json!([{ "type": "text", "text": " Выбран вторник. " }, { "type": "image", "data": "…" }]);
        assert_eq!(text_of(Some(&content), None, 100), "Выбран вторник.");
        assert_eq!(text_of(None, Some(&json!({ "day": 2 })), 100), r#"{"day":2}"#);
        assert_eq!(text_of(Some(&json!([{ "type": "text", "text": "абвгд" }])), None, 3), "абв");
    }
}
