//! `read_page` for the model (docs/plans/improvements.md, «A watch on a product page is refused»): one web page by its
//! `https://` address, as text. Thinking reads a shop's page with it when a person asks to watch a price, and every
//! run of the watch reads it again.
//!
//! - **The way out** is the agent cards' (mcp/agent_media.rs, `Guard`): every address on the way, the redirects too,
//!   judged by utils/net_guard.rs, nothing in the home network or on this computer; no cookies, no referer.
//! - **What the model gets:** the page's title and description, the prices the page marks for machines (a product's
//!   JSON-LD `offers`, `product:price` and `itemprop="price"`), then its visible text, cut. At most 3 MB of the page
//!   are read, in 15 seconds.
//! - **A page that does not open** (a shop that refuses robots, a captcha, an error) says so in words, and that the
//!   agent with its browser can watch it (the watch tool's `by: "agent"`).
//! - The answer is text from outside the home: what follows it is tainted, and the tool changes nothing, so a watch's
//!   run in the background may call it.

use std::net::IpAddr;
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::{json, Map, Value};
use url::Url;

use crate::core::identity::permissions::use_of;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, ModelWords, ToolContribution,
};
use crate::dialog::llm::LlmTool;
use crate::mcp::agent_media::Guard;
use crate::skills::capabilities::CapabilityName;

pub const READ_PAGE: &str = "read_page";
/// The page read at most: the rest is not read.
const PAGE_MAX: usize = 3 * 1024 * 1024;
/// The whole way, the redirects and the bytes.
const PAGE_TIME: Duration = Duration::from_secs(15);
/// The visible text the model gets at most, in characters.
const TEXT_MAX: usize = 6000;
/// The prices listed at most.
const PRICES_MAX: usize = 8;

/// The connector that gives the model `read_page`. Not listed: nothing to set up.
pub struct PageConnector {
    guard: Guard,
}

impl PageConnector {
    /// `own_addresses`: this computer's own addresses, refused as the home network is.
    pub fn new(own_addresses: fn() -> Vec<IpAddr>) -> PageConnector {
        PageConnector { guard: Guard { own_addresses, loopback: false } }
    }
}

impl Connector for PageConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "page".into(),
            kind: ConnectorKind::Lookup,
            title: crate::tr!(services::web_pages),
            description: crate::tr!(services::reads_web_page),
            cloud: true,
            env: Vec::new(),
            capabilities: Some(vec![CapabilityName::Chat]),
            setup: None,
        }
    }

    fn listed(&self) -> bool {
        false
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async move { ConnectorStatus::ready(crate::tr!(services::on)) })
    }

    fn tools(&self) -> Vec<ToolContribution> {
        let guard = self.guard;
        vec![ToolContribution {
            line: None,
            tool: tool(),
            app: None,
            permission: use_of(CapabilityName::Chat),
            run: std::sync::Arc::new(move |input: Map<String, Value>, _context| {
                Box::pin(async move { read(guard, &input).await.map_err(|why| ModelWords(why).into()) })
            }),
            read_only: true,
            plays: false,
            outside: true,
            spoken: false,
            kept: None,
        }]
    }
}

pub fn tool() -> LlmTool {
    LlmTool {
        name: READ_PAGE.into(),
        description: "Read one web page by its https address: its title, the prices it marks and its visible text. \
                      For a shop's page, a price or a news page the person gave or named. A page that does not open \
                      says so."
            .into(),
        parameters: json!({
            "type": "object",
            "properties": { "url": { "type": "string", "description": "The page's https address." } },
            "required": ["url"],
            "additionalProperties": false
        }),
    }
}

/// The page at the address, as the model reads it; why not, in words for the model.
async fn read(guard: Guard, input: &Map<String, Value>) -> Result<String, String> {
    let given = input.get("url").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    let url = Url::parse(given).map_err(|_| format!("Not an address: «{given}». Give the page's https address."))?;
    let fetched = tokio::time::timeout(PAGE_TIME, fetch(guard, url.clone()))
        .await
        .map_err(|_| not_opened(&url, "it did not answer in 15 seconds"))??;
    let (at, html) = fetched;
    let page = Page::of(&html);
    if page.blocked() {
        return Err(not_opened(&at, "it shows a robot check instead of the page"));
    }
    Ok(page.said(&at))
}

/// The page's bytes, the first 3 MB, and the address that gave them.
async fn fetch(guard: Guard, url: Url) -> Result<(Url, String), String> {
    let (at, mut response) =
        guard.get(url.clone(), "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5").await.map_err(|why| {
            tracing::info!(target: "talk", "read_page {}: {why}", url.host_str().unwrap_or_default());
            not_opened(&url, &why)
        })?;
    let status = response.status();
    if !status.is_success() {
        return Err(not_opened(&at, &format!("the site answered {}", status.as_u16())));
    }
    let kind = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !kind.is_empty() && !kind.contains("html") && !kind.starts_with("text/") {
        return Err(format!("{at} is not a page but {kind}: it cannot be read here."));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| not_opened(&at, &error.to_string()))? {
        let room = PAGE_MAX - bytes.len();
        bytes.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if bytes.len() >= PAGE_MAX {
            break;
        }
    }
    Ok((at, String::from_utf8_lossy(&bytes).into_owned()))
}

/// For the model: the page did not open, why, and what can be done.
fn not_opened(url: &Url, why: &str) -> String {
    format!(
        "The page {} did not open: {why}. Many shops do not let programs read their pages. Tell the person so in a few \
         words. A connected agent reads pages with its own browser: a watch on this page can be run by it (watch with \
         by: \"agent\").",
        url.host_str().unwrap_or(url.as_str())
    )
}

/// What a page says, for the model.
#[derive(Debug, Default, PartialEq)]
struct Page {
    title: Option<String>,
    description: Option<String>,
    prices: Vec<String>,
    text: String,
}

impl Page {
    fn of(html: &str) -> Page {
        let mut prices = Vec::new();
        for script in blocks(html, "script") {
            if script.0.to_ascii_lowercase().contains("ld+json") {
                if let Ok(value) = serde_json::from_str::<Value>(script.1.trim()) {
                    offers(&value, &mut prices);
                }
            }
        }
        let metas = tags(html, "meta");
        let meta = |names: &[&str]| {
            metas.iter().find_map(|tag| {
                let name = attribute(tag, "property").or_else(|| attribute(tag, "name"))?;
                names.contains(&name.to_ascii_lowercase().as_str()).then(|| attribute(tag, "content")).flatten()
            })
        };
        if let Some(amount) = meta(&["product:price:amount", "og:price:amount"]) {
            let currency = meta(&["product:price:currency", "og:price:currency"]).unwrap_or_default();
            prices.push(format!("{} {}", amount.trim(), currency.trim()).trim().to_string());
        }
        for tag in tags(html, "") {
            if attribute(&tag, "itemprop").is_some_and(|prop| prop.eq_ignore_ascii_case("price")) {
                if let Some(content) = attribute(&tag, "content") {
                    prices.push(content.trim().to_string());
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        prices.retain(|price| !price.is_empty() && seen.insert(price.clone()));
        prices.truncate(PRICES_MAX);
        let title = meta(&["og:title"])
            .or_else(|| blocks(html, "title").into_iter().next().map(|(_, inner)| inner))
            .map(|title| clean(&title))
            .filter(|title| !title.is_empty());
        let description =
            meta(&["description", "og:description"]).map(|text| clean(&text)).filter(|text| !text.is_empty());
        Page { title, description, prices, text: visible(html) }
    }

    /// A robot check in place of the page: a captcha, «Robot Check», a challenge.
    fn blocked(&self) -> bool {
        let looked = format!("{} {}", self.title.as_deref().unwrap_or_default(), cut(&self.text, 600)).to_lowercase();
        ["captcha", "robot check", "are you a robot", "verify you are human", "access denied", "just a moment"]
            .iter()
            .any(|sign| looked.contains(sign))
    }

    fn said(&self, at: &Url) -> String {
        let mut lines = vec![format!("Page: {at}")];
        if let Some(title) = &self.title {
            lines.push(format!("Title: {title}"));
        }
        if let Some(description) = &self.description {
            lines.push(format!("Description: {}", cut(description, 400)));
        }
        if !self.prices.is_empty() {
            lines.push(format!("Prices the page marks: {}", self.prices.join("; ")));
        }
        lines.push(format!("Text: {}", cut(&self.text, TEXT_MAX)));
        lines.join("\n")
    }
}

/// The prices of a product's JSON-LD: `offers` (one, a list or an aggregate), anywhere in the value.
fn offers(value: &Value, prices: &mut Vec<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| offers(item, prices)),
        Value::Object(object) => {
            let currency = object.get("priceCurrency").and_then(scalar).unwrap_or_default();
            for key in ["price", "lowPrice", "highPrice"] {
                if let Some(price) = object.get(key).and_then(scalar) {
                    let named = if key == "price" { String::new() } else { format!(" ({key})") };
                    prices.push(format!("{price} {currency}{named}").replace("  ", " ").trim().to_string());
                }
            }
            object.values().for_each(|inner| offers(inner, prices));
        }
        _ => {}
    }
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_string()).filter(|text| !text.is_empty()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The blocks `<name …>inner</name>`: each one's opening tag and its inner text, raw.
fn blocks(html: &str, name: &str) -> Vec<(String, String)> {
    spans(&html.to_ascii_lowercase(), name)
        .into_iter()
        .map(|(start, inner, close)| (html[start..inner].to_string(), html[inner..close].to_string()))
        .collect()
}

/// Where the blocks `<name …>inner</name>` are in a lower-cased page: the opening tag's start, the inner text's start,
/// the closing tag's start. Byte offsets: lower-casing ASCII keeps them.
pub(crate) fn spans(lower: &str, name: &str) -> Vec<(usize, usize, usize)> {
    let (open, close) = (format!("<{name}"), format!("</{name}"));
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = lower[from..].find(&open).map(|at| at + from) {
        let after = lower[start + open.len()..].chars().next();
        if !after.is_some_and(|next| next == '>' || next.is_whitespace() || next == '/') {
            from = start + open.len();
            continue;
        }
        let Some(inner) = lower[start..].find('>').map(|at| at + start + 1) else { break };
        let Some(end) = lower[inner..].find(&close).map(|at| at + inner) else { break };
        found.push((start, inner, end));
        from = end + close.len();
    }
    found
}

/// The opening tags `<name …>`; an empty name — every tag. A card's link pictures read a page's head with these too
/// (mcp/link_pictures.rs).
pub(crate) fn tags(html: &str, name: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{name}");
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = lower[from..].find(&open).map(|at| at + from) {
        let Some(end) = lower[start..].find('>').map(|at| at + start + 1) else { break };
        let next = lower[start + open.len()..].chars().next();
        let whole = name.is_empty() || next.is_some_and(|next| next.is_whitespace() || next == '/' || next == '>');
        if whole && !lower[start + 1..].starts_with('/') {
            found.push(html[start..end].to_string());
        }
        from = end;
    }
    found
}

/// An attribute's value in an opening tag, its entities decoded.
pub(crate) fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name).map(|at| at + from) {
        let before = lower[..at].chars().last();
        let rest = lower[at + name.len()..].trim_start();
        if before.is_some_and(char::is_whitespace) && rest.starts_with('=') {
            let value_at = tag.len() - rest.len() + 1;
            let value = tag[value_at..].trim_start();
            let (quote, body) = match value.chars().next() {
                Some(quote @ ('"' | '\'')) => (Some(quote), &value[1..]),
                _ => (None, value),
            };
            let end = match quote {
                Some(quote) => body.find(quote),
                None => body.find(|c: char| c.is_whitespace() || c == '>'),
            }
            .unwrap_or(body.len());
            return Some(entities(&body[..end]));
        }
        from = at + name.len();
    }
    None
}

/// The page's visible text: no scripts, styles or hidden blocks, the tags taken out, the spaces made one. One pass:
/// the hidden blocks are skipped by where they are.
fn visible(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut hidden: Vec<(usize, usize)> = ["script", "style", "noscript", "svg", "template", "head"]
        .iter()
        .flat_map(|name| spans(&lower, name).into_iter().map(|(start, _, close)| (start, close)))
        .collect();
    hidden.sort_unstable();
    let mut plain = String::with_capacity(html.len() / 4);
    let mut inside = false;
    let mut skip = hidden.iter().peekable();
    let mut until = 0;
    for (at, c) in html.char_indices() {
        while skip.peek().is_some_and(|(start, _)| *start <= at) {
            let (_, close) = skip.next().expect("peeked");
            until = until.max(*close);
        }
        if at < until {
            continue;
        }
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                plain.push(' ');
            }
            _ if !inside => plain.push(c),
            _ => {}
        }
    }
    clean(&plain)
}

/// Entities decoded, the spaces made one.
fn clean(text: &str) -> String {
    entities(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The common named entities and the numeric ones.
fn entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let end = tail.find(';').filter(|end| *end <= 10);
        let decoded = end.and_then(|end| {
            let name = &tail[1..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                    .and_then(char::from_u32),
            }?;
            Some((c, end + 1))
        });
        match decoded {
            Some((c, used)) => {
                out.push(c);
                rest = &tail[used..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The first characters of a text, «…» after a cut.
fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOP: &str = r#"<!doctype html><html><head><title>Old title</title>
        <meta property="og:title" content="Кружка &quot;Утро&quot;">
        <meta name="description" content="Белая кружка, 350 мл">
        <meta property="product:price:amount" content="4.99"><meta property="product:price:currency" content="USD">
        <style>.price{color:red}</style>
        <script type="application/ld+json">{"@type":"Product","name":"Кружка",
          "offers":{"@type":"Offer","price":"4.99","priceCurrency":"USD"}}</script>
        <script>var tracking = "<b>not text</b>";</script></head>
        <body><h1>Кружка «Утро»</h1><p>Цена:&nbsp;<span itemprop="price" content="4.99">$4.99</span></p>
        <noscript>Включите JavaScript</noscript><p>В наличии &amp; доставка завтра</p></body></html>"#;

    #[test]
    fn a_shop_page_gives_its_title_prices_and_visible_text() {
        let page = Page::of(SHOP);
        assert_eq!(page.title.as_deref(), Some("Кружка \"Утро\""));
        assert_eq!(page.description.as_deref(), Some("Белая кружка, 350 мл"));
        assert_eq!(page.prices, ["4.99 USD", "4.99"]);
        assert_eq!(page.text, "Кружка «Утро» Цена: $4.99 В наличии & доставка завтра");
        assert!(!page.blocked());
        let said = page.said(&Url::parse("https://shop.example/mug").unwrap());
        assert!(said.contains("Prices the page marks: 4.99 USD; 4.99"), "{said}");
    }

    #[test]
    fn an_aggregate_offer_and_a_list_give_their_prices() {
        let html = r#"<script type="application/ld+json">[{"@type":"Product",
            "offers":{"@type":"AggregateOffer","lowPrice":120,"highPrice":"180","priceCurrency":"THB"}}]</script>"#;
        assert_eq!(Page::of(html).prices, ["120 THB (lowPrice)", "180 THB (highPrice)"]);
    }

    #[test]
    fn a_robot_check_is_not_the_page() {
        let html = "<html><head><title>Robot Check</title></head><body>Enter the characters you see</body></html>";
        assert!(Page::of(html).blocked());
    }

    #[test]
    fn the_text_is_cut_and_entities_are_decoded() {
        assert_eq!(entities("a &lt;b&gt; &#1078; &#x416; &unknown; &"), "a <b> ж Ж &unknown; &");
        assert_eq!(cut("абвгд", 3), "абв…");
        assert_eq!(attribute(r#"<meta content=plain name=x>"#, "content").as_deref(), Some("plain"));
    }

    #[tokio::test]
    async fn an_address_in_the_home_network_is_not_read() {
        let guard = Guard { own_addresses: Vec::new, loopback: false };
        let mut input = Map::new();
        input.insert("url".into(), json!("https://192.168.1.10/admin"));
        let why = read(guard, &input).await.unwrap_err();
        assert!(why.contains("did not open") && why.contains("by: \"agent\""), "{why}");
        input.insert("url".into(), json!("not an address"));
        assert!(read(guard, &input).await.unwrap_err().starts_with("Not an address"));
    }
}
