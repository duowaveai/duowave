//! The picture an item's page names for itself, as a messenger's link preview (docs/plans/own-agent/result-cards.md,
//! «Pictures and files»): an item of an agent's card with a `link` and no picture of its own, or one that could not be
//! taken, gets the picture its page gives to whoever shares it (the hand check of 11.12: cards came without pictures
//! unless the person asked). No model is asked, and nothing here reads words: every site marks its preview picture the
//! same way, whatever its language and its topic.
//!
//! - **What a page names**, in its head: `og:image` (its `secure_url` first), else `twitter:image`, else
//!   `<link rel="image_src">`; the first by `https` before the others. Relative addresses are read against the page
//!   and its `<base>`, entities decoded, comments and scripts skipped.
//! - **A page with none of them** gives its site's mark: its largest `apple-touch-icon` or `icon` (no SVG and no ICO:
//!   those are not taken). The item shows it small as the site's, never as a poster: `Taken::mark`, the item's `mark`
//!   (bus/cards.rs). The picture comes first; the mark also stands in when the picture could not be taken.
//! - **The way** is the cards' (`Guard`, agent_media.rs): `https` only, every address on the way judged, nothing of the
//!   home network or this computer, no cookies. Only the head is read: at most 256 KB, up to `</head>` or `<body`, in
//!   3 seconds. The picture is then taken as any picture of a card (agent_media.rs): by its first bytes, at most 2 MB,
//!   into the work's folder.
//! - **A card's pages are looked at together**, on the first one's turn, in 8 seconds for all: a card waits for its
//!   slowest page, never for their sum (`AgentMedia::look`).
//! - **What a page named is kept** in memory for an hour by the page's address, 500 pages at most (`Pages`): the same
//!   page is not read twice. A page that did not open is not kept: it is tried again with the next card.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use url::Url;

use super::agent_media::Guard;
use crate::connectors::page::{attribute, spans, tags};

/// A page's head read at most.
pub const HEAD_MAX: usize = 256 * 1024;
/// A page's whole way: the addresses judged, the redirects, the head.
pub const PAGE_TIME: Duration = Duration::from_secs(3);
/// All the pages of a card, with their pictures.
pub const CARD_TIME: Duration = Duration::from_secs(8);
/// How long what a page named is kept.
pub const KEPT_FOR: Duration = Duration::from_secs(60 * 60);
/// The pages kept at most.
pub const KEPT_MAX: usize = 500;

/// The marks of a page's preview picture, in their order: Open Graph's `https` one, Open Graph's, Twitter's.
const PICTURE_MARKS: &[&str] =
    &["og:image:secure_url", "og:image", "og:image:url", "twitter:image", "twitter:image:src"];
/// An icon's side when its `sizes` does not say: Apple's touch icon is 180, a plain icon a tab's 16.
const TOUCH_SIDE: u32 = 180;
const ICON_SIDE: u32 = 16;

/// What a page names for itself: its preview picture, and its site's mark.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
    pub picture: Option<Url>,
    pub mark: Option<Url>,
}

/// A page's head by its address, the redirects followed (`Guard::get`), and the address that gave it: the first 256 KB
/// at most, up to `</head>` or `<body`. Only a page: an answer of another kind is refused.
pub async fn head(guard: &Guard, page: Url) -> Result<(Url, String), String> {
    let (at, mut response) = guard.get(page, "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5").await?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("the site answered {}", status.as_u16()));
    }
    let kind = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !kind.is_empty() && !kind.contains("html") {
        return Err(format!("not a page but {kind}"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| crate::utils::http::why_failed(&error))? {
        // The end of the head may come split between two pieces.
        let from = bytes.len().saturating_sub(6);
        let room = HEAD_MAX - bytes.len();
        bytes.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if bytes.len() >= HEAD_MAX || head_ends(&bytes[from..]) {
            break;
        }
    }
    Ok((at, String::from_utf8_lossy(&bytes).into_owned()))
}

/// Whether the bytes hold the end of a page's head: `</head` or `<body`, in any case.
fn head_ends(bytes: &[u8]) -> bool {
    let has = |sign: &[u8]| bytes.windows(sign.len()).any(|window| window.eq_ignore_ascii_case(sign));
    has(b"</head") || has(b"<body")
}

/// What a page's head names for itself, its addresses read against `page` (the address that gave it) and its
/// `<base>`. Only `https` and `http` addresses: the way out takes `https` alone, so an `https` one goes first.
pub fn named(html: &str, page: &Url) -> Named {
    let html = without_hidden(html);
    let base = tags(&html, "base")
        .iter()
        .find_map(|tag| attribute(tag, "href"))
        .and_then(|href| page.join(href.trim()).ok())
        .unwrap_or_else(|| page.clone());
    let address = |value: &str| base.join(value.trim()).ok().filter(|url| matches!(url.scheme(), "https" | "http"));
    let metas = tags(&html, "meta");
    let mut pictures: Vec<Url> = PICTURE_MARKS
        .iter()
        .filter_map(|mark| {
            metas.iter().find_map(|tag| {
                let key = attribute(tag, "property").or_else(|| attribute(tag, "name"))?;
                if !key.trim().eq_ignore_ascii_case(mark) {
                    return None;
                }
                attribute(tag, "content").as_deref().and_then(address)
            })
        })
        .collect();
    let links = tags(&html, "link");
    let rels = |tag: &str| -> Vec<String> {
        attribute(tag, "rel")
            .map(|rel| rel.to_ascii_lowercase().split_whitespace().map(str::to_string).collect())
            .unwrap_or_default()
    };
    pictures.extend(links.iter().find_map(|tag| {
        rels(tag)
            .iter()
            .any(|rel| rel == "image_src")
            .then(|| attribute(tag, "href"))
            .flatten()
            .as_deref()
            .and_then(address)
    }));
    let picture = pictures.iter().find(|url| url.scheme() == "https").or(pictures.first()).cloned();
    let icons: Vec<(u32, Url)> = links
        .iter()
        .filter_map(|tag| {
            let rels = rels(tag);
            let touch = rels.iter().any(|rel| rel.starts_with("apple-touch-icon"));
            if !touch && !rels.iter().any(|rel| rel == "icon") {
                return None;
            }
            let url = attribute(tag, "href").as_deref().and_then(address)?;
            taken_kind(tag, &url).then(|| (side(tag).unwrap_or(if touch { TOUCH_SIDE } else { ICON_SIDE }), url))
        })
        .collect();
    // The largest, the first of the largest when two are as large.
    let mark = icons.into_iter().rev().max_by_key(|(side, _)| *side).map(|(_, url)| url);
    Named { picture, mark }
}

/// The text without what is not the page's own marks: comments, scripts, styles and templates (a script may hold
/// another page's tags in its strings).
fn without_hidden(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut hidden: Vec<(usize, usize)> = Vec::new();
    let mut from = 0;
    while let Some(start) = lower[from..].find("<!--").map(|at| at + from) {
        let end = lower[start + 4..].find("-->").map_or(lower.len(), |at| start + 4 + at + 3);
        hidden.push((start, end));
        from = end;
    }
    for name in ["script", "style", "template"] {
        hidden.extend(spans(&lower, name).into_iter().map(|(start, _, close)| (start, close)));
    }
    hidden.sort_unstable();
    let mut kept = String::with_capacity(html.len());
    let mut at = 0;
    for (start, end) in hidden {
        if start > at {
            kept.push_str(&html[at..start]);
        }
        at = at.max(end);
    }
    if at < html.len() {
        kept.push_str(&html[at..]);
    }
    kept
}

/// Whether an icon is of a kind a card takes: not an SVG and not an ICO, by its `type` and by its address's end.
fn taken_kind(tag: &str, url: &Url) -> bool {
    let kind = attribute(tag, "type").unwrap_or_default().to_ascii_lowercase();
    let path = url.path().to_ascii_lowercase();
    !kind.contains("svg") && !kind.contains("icon") && !path.ends_with(".svg") && !path.ends_with(".ico")
}

/// An icon's side by its `sizes` («180x180», «32x32 64x64»): the largest said; none for «any» or nothing.
fn side(tag: &str) -> Option<u32> {
    attribute(tag, "sizes")?
        .split_whitespace()
        .filter_map(|size| {
            let size = size.to_ascii_lowercase();
            let (width, height) = size.split_once('x')?;
            Some(width.parse::<u32>().ok()?.max(height.parse::<u32>().ok()?))
        })
        .max()
}

/// What the pages named, by their addresses, for an hour, 500 at most.
#[derive(Default)]
pub struct Pages {
    kept: Mutex<HashMap<String, (Instant, Named)>>,
}

impl Pages {
    fn kept(&self) -> MutexGuard<'_, HashMap<String, (Instant, Named)>> {
        self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// What the page named, while it is kept.
    pub fn get(&self, page: &str) -> Option<Named> {
        self.kept().get(page).filter(|(at, _)| at.elapsed() < KEPT_FOR).map(|(_, named)| named.clone())
    }

    /// What the page named, kept: the ones past their hour go, and the oldest when there is no room.
    pub fn keep(&self, page: &str, named: Named) {
        let mut kept = self.kept();
        kept.retain(|_, (at, _)| at.elapsed() < KEPT_FOR);
        if kept.len() >= KEPT_MAX && !kept.contains_key(page) {
            if let Some(oldest) = kept.iter().min_by_key(|(_, (at, _))| *at).map(|(page, _)| page.clone()) {
                kept.remove(&oldest);
            }
        }
        kept.insert(page.to_string(), (Instant::now(), named));
    }

    #[cfg(test)]
    fn count(&self) -> usize {
        self.kept().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Url {
        Url::parse("https://shop.test/goods/kettle?id=7").unwrap()
    }

    fn picture_of(html: &str) -> Option<String> {
        named(html, &page()).picture.map(String::from)
    }

    fn mark_of(html: &str) -> Option<String> {
        named(html, &page()).mark.map(String::from)
    }

    #[test]
    fn the_preview_picture_is_read_whatever_the_order_and_the_quotes() {
        // Attributes in any order, single quotes, no quotes, any case, entities in the address.
        let html = r#"<html><head><META content='https://cdn.test/k.jpg?w=600&amp;h=315' PROPERTY="og:image"></head>"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://cdn.test/k.jpg?w=600&h=315"));
        let html = r#"<meta property=og:image content=https://cdn.test/a.png>"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://cdn.test/a.png"));
        // `name` as well as `property`; Twitter's when Open Graph has none.
        let html =
            r#"<meta name="twitter:image" content="https://cdn.test/t.webp"><meta name="og:image" content="/o.jpg">"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://shop.test/o.jpg"));
        let html = r#"<meta name="twitter:image" content="https://cdn.test/t.webp">"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://cdn.test/t.webp"));
        let html = r#"<link href="/i.jpg" rel="image_src">"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://shop.test/i.jpg"));
        // The https one first: the way out takes nothing else.
        let html = r#"<meta property="og:image" content="http://cdn.test/a.jpg">
            <meta property="og:image:secure_url" content="https://cdn.test/a.jpg">"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://cdn.test/a.jpg"));
        let html = r#"<meta property="og:image" content="http://cdn.test/a.jpg">
            <meta name="twitter:image" content="https://cdn.test/b.jpg">"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://cdn.test/b.jpg"));
        // The first of several.
        let html = r#"<meta property="og:image" content="/1.jpg"><meta property="og:image" content="/2.jpg">"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://shop.test/1.jpg"));
    }

    #[test]
    fn relative_addresses_are_read_against_the_page_and_its_base() {
        assert_eq!(
            picture_of(r#"<meta property="og:image" content="big.jpg">"#).as_deref(),
            Some("https://shop.test/goods/big.jpg")
        );
        assert_eq!(
            picture_of(r#"<meta property="og:image" content="//cdn.test/a.jpg">"#).as_deref(),
            Some("https://cdn.test/a.jpg")
        );
        let html = r#"<base href="https://static.test/img/"><meta property="og:image" content="a.jpg">"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://static.test/img/a.jpg"));
        // No data, no script, no other scheme.
        for content in ["data:image/png;base64,iVBORw0KGgo=", "javascript:alert(1)", "ftp://cdn.test/a.jpg"] {
            assert_eq!(picture_of(&format!(r#"<meta property="og:image" content="{content}">"#)), None, "{content}");
        }
    }

    #[test]
    fn comments_and_scripts_name_nothing() {
        let html = r#"<!-- <meta property="og:image" content="/commented.jpg"> -->
            <script>var t = '<meta property="og:image" content="/scripted.jpg">';</script>
            <meta property="og:image" content="/real.jpg">"#;
        assert_eq!(picture_of(html).as_deref(), Some("https://shop.test/real.jpg"));
        assert_eq!(picture_of("<html><head><title>Чайник</title></head><body>…</body></html>"), None);
        assert_eq!(named("", &page()), Named::default());
    }

    #[test]
    fn the_sites_mark_is_its_largest_icon_of_a_kind_taken() {
        let html = r#"<link rel="icon" href="/favicon.ico">
            <link rel="icon" type="image/svg+xml" href="/icon.svg">
            <link rel="icon" sizes="32x32" href="/i32.png">
            <link rel="apple-touch-icon" href="/touch.png">
            <link rel="shortcut icon" sizes="16x16 48x48" href="/i48.png">"#;
        assert_eq!(mark_of(html).as_deref(), Some("https://shop.test/touch.png"), "a touch icon is 180 unsaid");
        let html = r#"<link rel="icon" sizes="192x192" href="/a.png"><link rel="icon" sizes="192x192" href="/b.png">"#;
        assert_eq!(mark_of(html).as_deref(), Some("https://shop.test/a.png"), "the first of the largest");
        assert_eq!(mark_of(r#"<link rel="mask-icon" href="/m.png"><link rel="icon" href="/f.ico">"#), None);
        // The picture and the mark are named apart: the card takes the picture first.
        let both = named(
            r#"<meta property="og:image" content="/p.jpg"><link rel="icon" sizes="64x64" href="/i.png">"#,
            &page(),
        );
        assert_eq!(both.picture.map(String::from).as_deref(), Some("https://shop.test/p.jpg"));
        assert_eq!(both.mark.map(String::from).as_deref(), Some("https://shop.test/i.png"));
    }

    #[test]
    fn the_head_ends_at_its_end_or_the_body() {
        assert!(head_ends(b"<title>x</title></HEAD>"));
        assert!(head_ends(b"</head"));
        assert!(head_ends(b"<Body class=a>"));
        assert!(!head_ends(b"<meta property=og:image content=/a.jpg>"));
    }

    #[test]
    fn the_pages_kept_are_few() {
        let pages = Pages::default();
        let named = Named { picture: Some(page()), mark: None };
        pages.keep("https://shop.test/1", named.clone());
        assert_eq!(pages.get("https://shop.test/1"), Some(named.clone()));
        assert_eq!(pages.get("https://shop.test/2"), None);
        for n in 0..KEPT_MAX + 10 {
            pages.keep(&format!("https://shop.test/{n}"), Named::default());
        }
        assert_eq!(pages.count(), KEPT_MAX);
    }
}
