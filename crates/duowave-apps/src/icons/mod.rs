//! Icons as pictures (docs/plans/mobile-app.md, «Значок»): the phone app draws no icon of its own, it shows the picture
//! at the address the hub names in `iconUrl` — in the catalog, the installed packages and the connections.
//!
//! - A package with a picture in the feed: its preview (`/api/v1/packages/catalog/{id}/preview/image`).
//! - A built-in app: its Fluent Emoji, `GET /api/v1/icons/app/{id}` (the panel's set, `app-icons.json`).
//! - A connection, as the panel's `ConnectionMark` picks: the mark of its brand (`/api/v1/icons/brand/{brand}`,
//!   `brand-icons.json`), else the card's own path (`/api/v1/icons/card/{id}`), else none.
//!
//! Both sets are written by the panel's own scripts (panel/scripts/app-icons.mjs, brand-icons.mjs) beside its
//! TypeScript, so the panel and the phone show the same. A mark's colour follows the theme (`?theme=dark|light`, dark by
//! default): the brand's colour where it reads, else the text's.
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use axum::extract::{Path, Query};
use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;

use crate::core::identity::permissions::STATION_VIEW;
use crate::mcp::mcp_cards::Card;
use crate::mcp::McpService;
use crate::platform::http::{ApiError, Caller, Uses};

crate::route_needs!(Arc<McpService>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new().route("/api/v1/icons/{kind}/{key}", get(icon))
}

const BASE: &str = "/api/v1/icons";

/// The text's colour on each theme: a mark without a brand colour that reads takes it.
const TEXT_DARK: &str = "#F5F3F1";
const TEXT_LIGHT: &str = "#11100F";

#[derive(Debug, Deserialize)]
struct Shape {
    #[serde(rename = "viewBox")]
    view_box: String,
    /// Shapes with fills only: the script checked it.
    body: String,
}

#[derive(Debug, Deserialize)]
struct AppSet {
    shapes: BTreeMap<String, Shape>,
    /// A package's id (or a connection's key) → its shape.
    icons: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mark {
    path: String,
    fill_rule: Option<String>,
    view_box: Option<String>,
    dark: Option<String>,
    light: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BrandSet {
    brands: BTreeMap<String, Mark>,
}

static APPS: LazyLock<AppSet> = LazyLock::new(|| {
    serde_json::from_str(include_str!("app-icons.json"))
        .unwrap_or_else(|_| AppSet { shapes: BTreeMap::new(), icons: BTreeMap::new() })
});

static BRANDS: LazyLock<BrandSet> = LazyLock::new(|| {
    serde_json::from_str(include_str!("brand-icons.json")).unwrap_or_else(|_| BrandSet { brands: BTreeMap::new() })
});

fn app_shape(id: &str) -> Option<&'static Shape> {
    APPS.icons.get(id).and_then(|shape| APPS.shapes.get(shape))
}

/// A built-in app's icon, when the set has one: `/api/v1/icons/app/{id}?v=…`.
pub fn app_url(id: &str) -> Option<String> {
    app_shape(id).map(|_| format!("{BASE}/app/{id}?v={}", crate::VERSION))
}

/// A connection's icon, as the panel's `ConnectionMark` picks it: its brand's mark, its card's own, none.
pub fn connection_url(brand: Option<&str>, card: Option<&Card>) -> Option<String> {
    if let Some(brand) = brand.filter(|brand| BRANDS.brands.contains_key(*brand)) {
        return Some(format!("{BASE}/brand/{brand}?v={}", crate::VERSION));
    }
    let card = card.filter(|card| card.body.icon.is_some())?;
    Some(format!("{BASE}/card/{}?v={}", card.id, card.version))
}

/// The icon of a card: its brand's, else its own.
pub fn card_url(card: &Card) -> Option<String> {
    connection_url(card.body.brand.as_deref(), Some(card))
}

#[derive(Debug, Default, Deserialize)]
struct IconQuery {
    theme: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Theme {
    Dark,
    Light,
}

/// A built-in app's emoji as a whole SVG document.
fn app_svg(id: &str) -> Option<String> {
    let shape = app_shape(id)?;
    Some(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{}">{}</svg>"#, shape.view_box, shape.body))
}

/// A one-path mark in the theme's colour: the brand's where it reads, else the text's.
fn mark_svg(path: &str, view_box: Option<&str>, fill_rule: Option<&str>, colour: Option<&str>, theme: Theme) -> String {
    let fill = colour.filter(|colour| is_colour(colour)).unwrap_or(match theme {
        Theme::Dark => TEXT_DARK,
        Theme::Light => TEXT_LIGHT,
    });
    let view_box = view_box.filter(|text| is_view_box(text)).unwrap_or("0 0 24 24");
    let rule = match fill_rule {
        Some("evenodd") => r#" fill-rule="evenodd""#,
        _ => "",
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view_box}"><path fill="{fill}"{rule} d="{path}"/></svg>"#
    )
}

fn is_colour(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn is_view_box(text: &str) -> bool {
    let parts: Vec<&str> = text.split([' ', ',']).filter(|part| !part.is_empty()).collect();
    parts.len() == 4 && parts.iter().all(|part| part.parse::<f64>().is_ok_and(f64::is_finite))
}

/// Path data only: numbers, commands, separators — nothing that ends the attribute.
fn is_path(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| c.is_ascii_digit() || " ,.-+eE".contains(c) || "MmLlHhVvCcSsQqTtAaZz".contains(c))
}

fn brand_svg(brand: &str, theme: Theme) -> Option<String> {
    let mark = BRANDS.brands.get(brand).filter(|mark| is_path(&mark.path))?;
    let colour = match theme {
        Theme::Dark => mark.dark.as_deref(),
        Theme::Light => mark.light.as_deref(),
    };
    Some(mark_svg(&mark.path, mark.view_box.as_deref(), mark.fill_rule.as_deref(), colour, theme))
}

fn card_svg(card: &Card, theme: Theme) -> Option<String> {
    let icon = card.body.icon.as_ref().filter(|icon| is_path(&icon.path))?;
    let colour = match theme {
        Theme::Dark => icon.dark.as_deref(),
        Theme::Light => icon.light.as_deref(),
    };
    Some(mark_svg(&icon.path, icon.view_box.as_deref(), icon.fill_rule.as_deref(), colour, theme))
}

/// `GET /api/v1/icons/{app|brand|card}/{key}?theme=dark|light`: the icon as an SVG document. Whoever sees the station
/// sees the icons, as the catalog.
async fn icon(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path((kind, key)): Path<(String, String)>,
    Query(query): Query<IconQuery>,
) -> Result<Response, ApiError> {
    caller.permitted(STATION_VIEW)?;
    let theme = match query.theme.as_deref() {
        Some("light") => Theme::Light,
        _ => Theme::Dark,
    };
    let svg = match kind.as_str() {
        "app" => app_svg(&key),
        "brand" => brand_svg(&key, theme),
        "card" => {
            let cards = mcp.cards();
            cards.find(Some(&key)).and_then(|card| card_svg(card, theme))
        }
        _ => None,
    };
    let Some(svg) = svg else {
        return Err(ApiError::not_found(crate::tr!(plugins::no_such_icon)));
    };
    let mut response = svg.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/svg+xml"));
    // The version is in the address: a new set or card is a new address.
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=86400"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'"));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sets_read_and_hold_what_the_panel_has() {
        assert!(app_shape("p-ad07a08e06e1").is_some(), "Погода has its sun");
        assert!(app_shape("weather").is_some() && app_shape("agent").is_some());
        assert!(BRANDS.brands.contains_key("notion") && BRANDS.brands.contains_key("homeassistant"));
        for (id, shape) in &APPS.icons {
            assert!(APPS.shapes.contains_key(shape), "{id}: its shape {shape} is in the set");
        }
        for (brand, mark) in &BRANDS.brands {
            assert!(is_path(&mark.path), "{brand}: path data only");
        }
    }

    #[test]
    fn an_app_icon_is_a_whole_svg_and_an_unknown_one_none() {
        let svg = app_svg("p-ad07a08e06e1").unwrap();
        assert!(svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">"#), "{svg}");
        assert!(svg.ends_with("</svg>") && !svg.contains("<script"));
        assert_eq!(app_svg("p-000000000000"), None);
        assert_eq!(app_url("p-000000000000"), None);
        assert_eq!(app_url("p-ad07a08e06e1"), Some(format!("/api/v1/icons/app/p-ad07a08e06e1?v={}", crate::VERSION)));
    }

    #[test]
    fn a_mark_takes_the_brand_colour_where_it_reads_else_the_text() {
        // RSS: orange on the dark theme, the text's colour on the light one.
        let dark = brand_svg("rss", Theme::Dark).unwrap();
        let light = brand_svg("rss", Theme::Light).unwrap();
        assert!(dark.contains(r##"fill="#FFA500""##), "{dark}");
        assert!(light.contains(&format!(r#"fill="{TEXT_LIGHT}""#)), "{light}");
        assert_eq!(brand_svg("nobody", Theme::Dark), None);
    }

    #[test]
    fn a_mark_keeps_only_what_it_may_carry() {
        let svg = mark_svg("M0 0h24v24H0z", Some("0 0 24 24\"><script"), Some("x"), Some("red"), Theme::Dark);
        assert_eq!(
            svg,
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="{TEXT_DARK}" d="M0 0h24v24H0z"/></svg>"#
            )
        );
        assert!(!is_path("M0 0\"/><script"));
    }
}
