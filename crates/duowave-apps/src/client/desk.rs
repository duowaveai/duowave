//! The desk as a phone draws it itself (docs/plans/phone-cards/README.md, the contract with the phone apps):
//!
//! - `GET /api/v1/client/desk[?desk=project:<id>]` — the widgets on the desk in the phone's order and sizes. No app's
//!   code runs for it, and a widget this person may not see is not in it;
//! - `GET /api/v1/client/desk/widgets/{key}` — one card, as the app draws it (`drawn_of`), with an `ETag`;
//! - `POST /api/v1/client/tap` with `card: "desk:<key>"` — a tap in a card (`tap` here, the route is mod.rs's);
//! - `POST /api/v1/client/desk/change` — moved, sized, taken off or put back; the answer is the new list.
//!
//! What stands on a desk is the panel's word (shell/widgets.ts): the rules are ported in desk_rules.rs, and the
//! built-in widgets are listed here as panel/src/builtin.tsx has them; the cards of some are made in desk_own.rs. A widget of a panel's module (`panel.js`) is
//! known here by its key alone, so it is listed when a person put it on the desk, under its app's name.

use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::desk_own as own;
use super::desk_rules::{self as rules, Change, On, Stands};
use super::{drawn_of, Client, Tap, Tapped};
use crate::bus::{cards, Bus};
use crate::characters::CharactersService;
use crate::core::identity::permissions::{
    JOURNAL_VIEW, MEMORY_VIEW, SETTINGS_EDIT, STATION_MODE, STATION_SAY, STATION_VIEW,
};
use crate::core::identity::{can, Principal};
use crate::course::{self, kinds, Event, How};
use crate::ear::mode::ModeService;
#[cfg(feature = "yandex-station")]
use crate::gateway::debug::debug_controller as station;
#[cfg(feature = "yandex-station")]
use crate::gateway::uniproxy::session_registry::SessionRegistry;
use crate::memory::MemoryService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::plugins::catalog::PackageCatalog;
use crate::plugins::controller::PanelPart;
use crate::plugins::manifest::TileSize;
use crate::plugins::PluginHost;
use crate::requests::service::HistoryQuery;
use crate::requests::RequestsService;
use crate::screen::Screen;
use crate::settings::definitions::PanelMode;
use crate::settings::SettingsService;
use crate::skills::own::timers_skill::TimerView;
use crate::skills::skills_service::NowPlaying;
use crate::skills::SkillsService;
use crate::speech::voice_service::Whose;
use crate::storage::Db;
use crate::talk::chat::Chat;
use crate::talk::desks::{self, Row, Why};
use crate::talk::pinned::{self, Pinned};
use crate::talk::tasks::{Asked as AskedTasks, Tasks};
use crate::talk::TalkLayer;
use crate::utils::time::now_ms;

crate::route_needs!(Parts);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/client/desk", get(list))
        .route("/api/v1/client/desk/change", post(change))
        .route("/api/v1/client/desk/widgets/{key}", get(widget))
}

/// What the desk stands on.
#[derive(Clone)]
pub struct Parts {
    pub db: Arc<Db>,
    pub chat: Arc<Chat>,
    pub talk: Arc<TalkLayer>,
    pub plugins: Arc<PluginHost>,
    pub catalog: Arc<PackageCatalog>,
    pub bus: Arc<Bus>,
    pub settings: Arc<SettingsService>,
    pub screen: Arc<Screen>,
    // What the built-in widgets show (desk_own.rs).
    pub skills: Arc<SkillsService>,
    #[cfg(feature = "yandex-station")]
    pub sessions: Arc<SessionRegistry>,
    pub modes: Arc<ModeService>,
    pub requests: Arc<RequestsService>,
    pub memory: Arc<MemoryService>,
    pub characters: Arc<CharactersService>,
}

/// The built-in widgets' keys: `core.<id>`.
const CORE: &str = "core.";
/// A tap's card on the desk: `desk:<key>`.
pub const CARD: &str = "desk:";
/// The person's own desk, as the panel of the hub names it.
const OWN: &str = "gateway";
/// The cards of apps: `package.<app>.card.<id>`; their windows: `package.<app>.window`.
const PACKAGE: &str = "package.";
const APP_CARD: &str = "card.";
const WINDOW: &str = "window";
/// An app's card is not read more often by its own clock, in seconds (panel/src/cards/card.tsx, `MIN_REFRESH_S`).
const REFRESH_MIN: u64 = 10;

/// Where a widget opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Open {
    /// The place in the panel, its address after the host.
    pub panel: String,
    /// The phone's own screen instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppName {
    pub id: String,
    pub title: String,
}

/// A widget in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetView {
    pub key: String,
    /// `card`: the phone asks for its card; `open`: a tile that opens its place.
    pub draw: &'static str,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<AppName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    pub size: &'static str,
    pub sizes: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_s: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alert: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hides_empty: bool,
    pub open: Open,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeskView {
    pub desk: String,
    pub at: u64,
    pub widgets: Vec<WidgetView>,
}

/// One card, as this client draws it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardView {
    pub key: String,
    pub card: Value,
    /// When it was read; a pinned card's, when its agent changed it.
    pub at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_s: Option<u64>,
    /// Nothing to draw but maybe `empty`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub nothing: bool,
}

/// A built-in widget, as panel/src/builtin.tsx has it.
struct BuiltIn {
    id: &'static str,
    title: fn() -> String,
    source: Option<fn() -> String>,
    /// Its size on the computer, and the ones it takes.
    size: TileSize,
    sizes: &'static [TileSize],
    on: On,
    start: bool,
    /// On a desk of the old start set.
    initial: bool,
    hides_empty: bool,
    /// The right to see it, when the panel asks one.
    right: Option<&'static str>,
    /// Only with a station in the home's talk (`Some(true)`), or only without one.
    station: Option<bool>,
    /// Its place in the panel; `None`: the page of the widget alone, a project's one its desk.
    place: Option<&'static str>,
    screen: Option<&'static str>,
}

const BASE: BuiltIn = BuiltIn {
    id: "",
    title: String::new,
    source: None,
    size: TileSize::Wide,
    sizes: LISTS,
    on: On::Personal,
    start: false,
    initial: true,
    hides_empty: false,
    right: None,
    station: None,
    place: None,
    screen: None,
};

const LISTS: &[TileSize] = &[TileSize::Wide, TileSize::Tall, TileSize::Large];
const FLAT: &[TileSize] = &[TileSize::Wide, TileSize::Large];
const LOW: &[TileSize] = &[TileSize::Small, TileSize::Wide];
const NOT_TALL: &[TileSize] = &[TileSize::Small, TileSize::Wide, TileSize::Large];
const NOT_LARGE: &[TileSize] = &[TileSize::Small, TileSize::Wide, TileSize::Tall];

fn speaker() -> String {
    crate::tr!(works::desk_from_speaker)
}

fn home() -> String {
    crate::tr!(works::desk_from_home)
}

fn history() -> String {
    crate::tr!(works::desk_from_history)
}

/// The hub's own: the apps' widgets stand after it, before the rest (the panel's `order`: an app's is 0).
const FIRST: BuiltIn = BuiltIn {
    id: "hub",
    title: || crate::tr!(works::desk_hub),
    size: TileSize::Large,
    sizes: NOT_TALL,
    start: true,
    place: Some("#/home"),
    ..BASE
};

/// The rest, in the panel's order.
const REST: &[BuiltIn] = &[
    BuiltIn {
        id: "now",
        title: || crate::tr!(works::desk_now),
        source: Some(home),
        size: TileSize::Large,
        start: true,
        right: Some(SETTINGS_EDIT),
        station: Some(false),
        place: Some("#/tasks"),
        screen: Some("now"),
        ..BASE
    },
    BuiltIn {
        id: "project-asking",
        title: || crate::tr!(works::desk_project_asking),
        on: On::Project,
        hides_empty: true,
        ..BASE
    },
    BuiltIn {
        id: "project-going",
        title: || crate::tr!(works::desk_project_going),
        on: On::Project,
        hides_empty: true,
        ..BASE
    },
    BuiltIn {
        id: "project-away",
        title: || crate::tr!(works::desk_project_away),
        sizes: FLAT,
        on: On::Both,
        initial: false,
        hides_empty: true,
        ..BASE
    },
    BuiltIn {
        id: "project-team",
        title: || crate::tr!(works::desk_project_team),
        on: On::Project,
        hides_empty: true,
        ..BASE
    },
    BuiltIn {
        id: "showcase",
        title: || crate::tr!(works::desk_showcase),
        size: TileSize::Large,
        sizes: FLAT,
        start: true,
        initial: false,
        hides_empty: true,
        ..BASE
    },
    BuiltIn {
        id: "project-rules",
        title: || crate::tr!(works::desk_project_rules),
        on: On::Project,
        hides_empty: true,
        ..BASE
    },
    BuiltIn {
        id: "project-files",
        title: || crate::tr!(works::desk_project_files),
        on: On::Project,
        hides_empty: true,
        ..BASE
    },
    BuiltIn {
        id: "mode",
        title: || crate::tr!(works::desk_mode),
        source: Some(speaker),
        sizes: FLAT,
        station: Some(true),
        ..BASE
    },
    BuiltIn {
        id: "music",
        title: || crate::tr!(works::desk_music),
        sizes: NOT_TALL,
        start: true,
        hides_empty: true,
        right: Some(STATION_VIEW),
        station: Some(true),
        ..BASE
    },
    BuiltIn {
        id: "timers",
        title: || crate::tr!(works::desk_timers),
        source: Some(speaker),
        size: TileSize::Small,
        sizes: NOT_LARGE,
        start: true,
        hides_empty: true,
        right: Some(STATION_VIEW),
        station: Some(true),
        ..BASE
    },
    BuiltIn {
        id: "character",
        title: || crate::tr!(works::desk_character),
        size: TileSize::Small,
        sizes: LOW,
        right: Some(STATION_VIEW),
        place: Some("#/settings/character"),
        ..BASE
    },
    BuiltIn {
        id: "memory",
        title: || crate::tr!(works::desk_memory),
        source: Some(home),
        size: TileSize::Small,
        sizes: LOW,
        initial: false,
        right: Some(MEMORY_VIEW),
        place: Some("#/settings/memory"),
        ..BASE
    },
    BuiltIn {
        id: "magicplace",
        title: || crate::tr!(works::desk_catalog),
        size: TileSize::Small,
        sizes: LOW,
        initial: false,
        right: Some(STATION_VIEW),
        place: Some("#/cube/catalog"),
        ..BASE
    },
    BuiltIn {
        id: "works",
        title: || crate::tr!(works::desk_works),
        source: Some(home),
        start: true,
        hides_empty: true,
        right: Some(SETTINGS_EDIT),
        station: Some(true),
        place: Some("#/tasks"),
        screen: Some("tasks"),
        ..BASE
    },
    BuiltIn {
        id: "recent",
        title: || crate::tr!(works::desk_recent),
        source: Some(history),
        start: true,
        hides_empty: true,
        right: Some(JOURNAL_VIEW),
        place: Some("#/settings/privacy/history"),
        ..BASE
    },
    BuiltIn {
        id: "alloc",
        title: || crate::tr!(works::desk_alloc),
        sizes: FLAT,
        station: Some(true),
        place: Some("#/home/devices"),
        ..BASE
    },
    BuiltIn {
        id: "unsupported",
        title: || crate::tr!(works::desk_unsupported),
        source: Some(history),
        start: true,
        hides_empty: true,
        right: Some(JOURNAL_VIEW),
        station: Some(true),
        place: Some("#/settings/privacy/history"),
        ..BASE
    },
];

/// A widget with all the list says of it.
struct Listed {
    stands: Stands,
    view: WidgetView,
}

/// The page of one widget in the panel (panel/src/screens/widget-place.tsx).
fn page_of(key: &str) -> String {
    format!("#/widget/{key}")
}

fn listed(mut stands: Stands, draw: &'static str, title: String, open: Open) -> Listed {
    // A tile is a sign and a name: the small size is enough for any, whatever the widget takes on the computer.
    if draw == "open" && !stands.sizes.contains(&TileSize::Small) {
        stands.sizes.insert(0, TileSize::Small);
    }
    let view = WidgetView {
        key: stands.key.clone(),
        draw,
        title,
        source: None,
        app: None,
        icon_url: None,
        size: stands.size.as_str(),
        sizes: stands.sizes.iter().map(|size| size.as_str()).collect(),
        refresh_s: None,
        alert: None,
        // A tile has no card to say «nothing»: only one with a card may hide.
        hides_empty: stands.hides_empty && draw == "card",
        open,
    };
    Listed { stands, view }
}

/// What a card's spec in the manifest says (`contributes.panel.cards`), as the panel's loader reads it.
fn card_spec(spec: &Value) -> Option<(&str, &str)> {
    Some((spec.get("id")?.as_str()?, spec.get("function")?.as_str()?))
}

fn refresh_of(spec: &Value) -> Option<u64> {
    let every = spec.get("refreshS").and_then(Value::as_f64).filter(|every| *every > 0.0)?;
    Some((every.round() as u64).max(REFRESH_MIN))
}

impl Parts {
    /// The built-in widgets this person sees on this desk, the hub's own first.
    fn built_in(&self, row: &Row, principal: &Principal) -> Vec<Listed> {
        let station = !crate::ear::input::on_computer(&self.settings);
        let project = row.project.is_some();
        let seen = |widget: &&BuiltIn| {
            widget.right.is_none_or(|right| can(Some(principal), right))
                && widget.station.is_none_or(|with| with == station)
                // A project's desk has no showcase; a card only for projects is on theirs alone.
                && if project { widget.id != "showcase" } else { widget.on != On::Project }
        };
        std::iter::once(&FIRST)
            .chain(REST)
            .filter(seen)
            .map(|widget| {
                let stands = Stands {
                    key: format!("{CORE}{}", widget.id),
                    size: widget.size,
                    sizes: widget.sizes.to_vec(),
                    on: widget.on,
                    start: widget.start,
                    initial: widget.initial,
                    hides_empty: widget.hides_empty,
                };
                let panel = match (widget.place, &row.project) {
                    (Some(place), _) => place.to_string(),
                    // A project's own card means its project: only its desk knows which.
                    (None, Some(project)) if widget.on != On::Personal => format!("#/desk/{project}"),
                    (None, _) => page_of(&stands.key),
                };
                let refresh = own::DRAWN.iter().find(|(id, _)| *id == widget.id).map(|(_, every)| *every);
                let draw = if refresh.is_some() { "card" } else { "open" };
                let mut one = listed(stands, draw, (widget.title)(), Open { panel, screen: widget.screen });
                one.view.refresh_s = refresh;
                one.view.source = widget.source.map(|source| source());
                one
            })
            .collect()
    }

    /// An app's widgets: its cards, its window's tile, and those of its panel module that stand on this desk.
    fn of_app(&self, part: &PanelPart, icon: Option<String>, layout: &Value) -> Vec<Listed> {
        let start = format!("{PACKAGE}{}.", part.id);
        let own_page = part.window.as_ref().is_some_and(|window| window.screen);
        let open = |key: &str| {
            let panel = if own_page { format!("#/app-{}", part.id) } else { page_of(key) };
            Open { panel, screen: None }
        };
        let stands = |id: &str, size: TileSize, sizes: Vec<TileSize>, initial: bool| Stands {
            key: format!("{start}{id}"),
            size,
            sizes,
            on: On::Personal,
            start: false,
            initial,
            hides_empty: false,
        };
        let mut out = Vec::new();
        for spec in &part.cards {
            let Some((id, _)) = card_spec(spec) else { continue };
            // An old card's `large` is wide on the grid.
            let size = match spec.get("size").and_then(Value::as_str) {
                Some("large" | "wide") => TileSize::Wide,
                Some("tall") => TileSize::Tall,
                _ => TileSize::Small,
            };
            let initial = spec.get("initial").and_then(Value::as_bool).unwrap_or(false);
            let title = spec.get("title").and_then(Value::as_str).unwrap_or(&part.title).to_string();
            let stands = stands(&format!("{APP_CARD}{id}"), size, TileSize::ALL.to_vec(), initial);
            let place = open(&stands.key);
            let mut one = listed(stands, "card", title, place);
            one.view.refresh_s = refresh_of(spec);
            one.view.alert = if !part.waits.is_empty() {
                Some(crate::tr!(works::desk_waits_key))
            } else if !part.refused.is_empty() {
                Some(crate::tr!(works::desk_key_refused))
            } else {
                None
            };
            out.push(one);
        }
        if let Some(tile) = part.window.as_ref().and_then(|window| window.tile.as_ref()) {
            // An old tile says no sizes: it was never drawn tall.
            let mut sizes =
                tile.sizes.clone().unwrap_or_else(|| vec![TileSize::Small, TileSize::Wide, TileSize::Large]);
            if !sizes.contains(&tile.size) {
                sizes.insert(0, tile.size);
            }
            let stands = stands(WINDOW, tile.size, sizes, tile.initial);
            let place = open(&stands.key);
            out.push(listed(stands, "open", part.title.clone(), place));
        }
        if part.module.is_some() {
            let known = |key: &str| out.iter().any(|one: &Listed| one.stands.key == key);
            let put = desks::added(layout);
            let of_module: Vec<Listed> = put
                .iter()
                .filter(|key| key.starts_with(&start) && !known(key))
                .map(|key| {
                    let stands = stands(&key[start.len()..], TileSize::Small, TileSize::ALL.to_vec(), false);
                    listed(stands, "open", part.title.clone(), open(key))
                })
                .collect();
            out.extend(of_module);
        }
        for one in &mut out {
            one.view.app = Some(AppName { id: part.id.clone(), title: part.title.clone() });
            one.view.icon_url = icon.clone();
        }
        out
    }

    /// The agents' cards pinned to this desk.
    fn of_agents(&self, row: &Row, layout: &Value) -> Vec<Listed> {
        let mut names = None;
        desks::added(layout)
            .iter()
            .filter_map(|key| pinned::pinned(&self.db, key.strip_prefix(pinned::KEY)?).ok().flatten())
            .filter(|card| card.desk == row.row)
            .map(|card| {
                let stands = Stands {
                    key: card.key(),
                    size: TileSize::Wide,
                    sizes: TileSize::ALL.to_vec(),
                    on: On::Personal,
                    start: false,
                    initial: false,
                    hides_empty: false,
                };
                let title = card.title.clone().unwrap_or_else(|| crate::tr!(works::desk_pinned));
                let place = Open { panel: page_of(&stands.key), screen: None };
                let mut one = listed(stands, "card", title, place);
                let names = names.get_or_insert_with(|| self.talk.system_names());
                one.view.source = names.get(&card.agent).cloned();
                one
            })
            .collect()
    }

    /// Every widget this person may have on this desk, in the panel's order: on it now or not.
    fn widgets(&self, row: &Row, principal: &Principal, layout: &Value) -> Vec<Listed> {
        let parts: Vec<PanelPart> =
            self.plugins.panel_parts().into_iter().filter(|part| self.plugins.seen_by(&part.id, principal)).collect();
        let mut icons = self.catalog.icon_urls(&parts.iter().map(|part| part.id.as_str()).collect::<Vec<_>>());
        let mut own = self.built_in(row, principal);
        let rest = own.split_off(own.len().min(1));
        own.extend(parts.iter().flat_map(|part| self.of_app(part, icons.remove(&part.id), layout)));
        own.extend(rest);
        own.extend(self.of_agents(row, layout));
        own
    }

    fn row(&self, principal: &Principal, desk: Option<&str>) -> Result<Row, ApiError> {
        Row::of(&self.chat, principal, desk.unwrap_or(OWN))
    }

    fn layout(&self, row: &Row) -> Result<Value, ApiError> {
        let kept = desks::kept(&self.db, &row.row)?.map(|(layout, _)| layout);
        Ok(kept.filter(Value::is_object).unwrap_or_else(|| json!({})))
    }

    /// The desk's widgets as a phone shows them, in its order and sizes.
    fn view(&self, row: &Row, principal: &Principal) -> Result<DeskView, ApiError> {
        let layout = self.layout(row)?;
        let mut widgets = self.widgets(row, principal, &layout);
        let order = rules::phone_order(&keys_of(&widgets, &layout, row), &layout);
        let widgets = order
            .iter()
            .filter_map(|key| {
                let at = widgets.iter().position(|one| one.stands.key == *key)?;
                let Listed { stands, mut view } = widgets.swap_remove(at);
                let size = if view.draw == "open" { rules::tile_size } else { rules::phone_size };
                view.size = size(&stands, &layout).as_str();
                Some(view)
            })
            .collect();
        Ok(DeskView { desk: row.desk.clone(), at: now_ms(), widgets })
    }

    /// A pinned card this person sees: on the desk it stands on.
    fn pinned(&self, principal: &Principal, id: &str) -> Result<(Row, Pinned), ApiError> {
        let card = pinned::pinned(&self.db, id)?.ok_or_else(gone)?;
        let desk = match card.desk.split_once(':') {
            Some(("project", _)) => card.desk.as_str(),
            Some((role, _)) => role,
            None => return Err(gone()),
        };
        // Someone else's is told apart from none to nobody.
        let row = Row::of(&self.chat, principal, desk).map_err(|_| gone())?;
        if row.row == card.desk {
            Ok((row, card))
        } else {
            Err(gone())
        }
    }

    /// An app's card by its key: the app, and the card's spec.
    fn app_card(&self, principal: &Principal, key: &str) -> Result<(String, Value), ApiError> {
        let (app, id) = key
            .strip_prefix(PACKAGE)
            .and_then(|rest| rest.split_once('.'))
            .and_then(|(app, slot)| Some((app, slot.strip_prefix(APP_CARD)?)))
            .ok_or_else(gone)?;
        let package = self.plugins.package(app).ok_or_else(gone)?;
        if !self.plugins.seen_by(app, principal) {
            return Err(ApiError::forbidden(crate::tr!(plugins::this_app_is)));
        }
        let specs = package.manifest.cards_in(&[]);
        let spec = specs.into_iter().find(|spec| card_spec(spec).is_some_and(|(own, _)| own == id)).ok_or_else(gone)?;
        Ok((app.to_string(), spec))
    }

    /// A card as this client draws it.
    fn drawn(&self, key: &str, card: Value, app: Option<&str>, client: &Client) -> CardView {
        // Nothing in it is told as it is, whatever parts the client named: no «Открыть в пульте» over an empty card.
        let nothing = !rules::drawable(&card);
        let card = if nothing {
            card.get("empty").map_or_else(|| json!({}), |words| json!({ "empty": words }))
        } else {
            drawn_of(card, client, app)
        };
        CardView { key: key.into(), nothing, card, at: now_ms(), refresh_s: None }
    }

    /// The id of a built-in widget with a card, when this person sees it here.
    fn own_id<'a>(&self, principal: &Principal, key: &'a str) -> Result<(&'a str, u64), ApiError> {
        let id = key.strip_prefix(CORE).ok_or_else(gone)?;
        let every = own::DRAWN.iter().find(|(drawn, _)| *drawn == id).map(|(_, every)| *every).ok_or_else(gone)?;
        let right = REST.iter().find(|widget| widget.id == id).and_then(|widget| widget.right);
        if right.is_some_and(|right| !can(Some(principal), right)) {
            return Err(ApiError::forbidden(crate::tr!(services::there_is_no_such_card)));
        }
        let row = self.row(principal, None)?;
        if self.built_in(&row, principal).iter().any(|one| one.stands.key == key) {
            Ok((id, every))
        } else {
            Err(gone())
        }
    }

    #[cfg(feature = "yandex-station")]
    fn timers_now(&self) -> Vec<TimerView> {
        station::widget_timers(&self.sessions, &self.skills).1
    }

    #[cfg(feature = "yandex-station")]
    fn plays_now(&self) -> NowPlaying {
        station::widget_playing(&self.sessions, &self.skills)
    }

    /// A button of the player; the words its press was said to Alice as, when Yandex plays.
    #[cfg(feature = "yandex-station")]
    async fn press(&self, action: &str) -> Result<String, ApiError> {
        let pressed = station::press(&self.skills, &self.sessions, &self.modes, None, action).await?;
        Ok(pressed.said.map(|words| crate::tr!(works::desk_said_to_alice, words = words)).unwrap_or_default())
    }

    // A build with no station link: the computer's own timers, and no player to press.
    #[cfg(not(feature = "yandex-station"))]
    fn timers_now(&self) -> Vec<TimerView> {
        self.skills.timer_views(crate::core::origin::COMPUTER, now_ms())
    }

    #[cfg(not(feature = "yandex-station"))]
    fn plays_now(&self) -> NowPlaying {
        self.skills.now_playing(crate::core::origin::COMPUTER, now_ms())
    }

    #[cfg(not(feature = "yandex-station"))]
    async fn press(&self, _action: &str) -> Result<String, ApiError> {
        Err(ApiError::conflict(crate::tr!(placement::speaker_is_offline)))
    }

    /// A built-in widget's card, from what the panel's own widget shows.
    async fn own_card(&self, principal: &Principal, client: &Client, key: &str) -> Result<CardView, ApiError> {
        let (id, every) = self.own_id(principal, key)?;
        let mut picture = None;
        let card = match id {
            "timers" => own::timers(&self.timers_now()),
            "music" => {
                let now = self.plays_now();
                let card = own::music(&now, can(Some(principal), STATION_SAY));
                if card.get("big").is_some() {
                    picture = now.image_url.as_deref().and_then(|cover| own::picture(cover, "0"));
                }
                card
            }
            "recent" => {
                let asked = HistoryQuery { limit: Some(own::QUESTIONS as f64), ..HistoryQuery::default() };
                own::recent(&self.requests.history(&asked)?)
            }
            "works" => {
                let mut tasks = Tasks::new(&self.talk, principal).ok_or_else(gone)?;
                own::works(&tasks.page(&AskedTasks { limit: own::TASKS, ..AskedTasks::default() }).tasks)
            }
            "unsupported" => own::unsupported(&self.skills.stats.recent_unsupported(own::QUESTIONS)),
            "memory" => own::memory(&self.memory.overview(&self.memory.viewer_for(principal))?),
            "character" => {
                let view = self.characters.view().await?;
                picture = own::answering(&view).and_then(|character| {
                    let version = character.package.as_ref().map_or("0", |package| package.version.as_str());
                    own::picture(character.avatar.as_deref()?, version)
                });
                own::character(&view)
            }
            "mode" => own::mode(&self.modes.view(), can(Some(principal), STATION_MODE)),
            _ => return Err(gone()),
        };
        let mut view = self.drawn(key, card, None, client);
        // After the parts are fitted: these pictures are the hub's own files, not a card's.
        if let Some(picture) = picture.filter(|_| client.draws("picture")) {
            view.card["picture"] = picture;
        }
        view.refresh_s = Some(every);
        Ok(view)
    }

    /// A tap in a built-in widget's card, by the panel's own rights: the words to show, or the place in the panel where
    /// it is asked first.
    async fn own_tap(&self, caller: &Caller, key: &str, tap: &Tap) -> Result<(String, Option<&'static str>), ApiError> {
        let (id, _) = self.own_id(caller.signed_in()?, key)?;
        match id {
            "music" => {
                caller.permitted(STATION_SAY)?;
                Ok((self.press(&tap.tap).await?, None))
            }
            "mode" if tap.tap == own::MODE_TAP => {
                caller.permitted(STATION_MODE)?;
                let picked = tap.value.as_ref().and_then(|value| value.get("id"));
                // With Alice's voice chosen the panel warns first: in this mode it gives way to ours.
                let own_mode = picked.and_then(Value::as_str).and_then(PanelMode::parse) == Some(PanelMode::Own);
                let now = self.modes.view();
                if own_mode && now.mode != PanelMode::Own && now.voice == Whose::Yandex {
                    return Ok((String::new(), Some("panel")));
                }
                self.modes.switch(picked, caller.actor())?;
                Ok((String::new(), None))
            }
            _ => Err(ApiError::forbidden(crate::tr!(services::there_is_no_such_card))),
        }
    }

    /// One widget's card, read now.
    async fn card(&self, caller: &Caller, client: &Client, key: &str) -> Result<CardView, ApiError> {
        let principal = caller.signed_in()?;
        if let Some(id) = key.strip_prefix(pinned::KEY) {
            let (_, pinned) = self.pinned(principal, id)?;
            let mut view = self.drawn(key, pinned.card, None, client);
            view.at = ms_of(&pinned.updated_at).unwrap_or(view.at);
            return Ok(view);
        }
        if key.starts_with(CORE) {
            return self.own_card(principal, client, key).await;
        }
        let (app, spec) = self.app_card(principal, key)?;
        let function = card_spec(&spec).map(|(_, function)| function.to_string()).ok_or_else(gone)?;
        let answer = self.call(caller, &app, &function, json!({})).await?;
        let card = card_in(answer)
            .ok_or_else(|| ApiError::bad_gateway(crate::tr!(works::desk_not_a_card, function = function)))?;
        Ok(self.app_drawn(key, card, &app, &spec, client))
    }

    fn app_drawn(&self, key: &str, mut card: Value, app: &str, spec: &Value, client: &Client) -> CardView {
        // The person picked it «simple, in the theme»: without its own background.
        if spec.get("plain") == Some(&Value::Bool(true)) {
            card.as_object_mut().map(|parts| parts.remove("look"));
        }
        CardView { refresh_s: refresh_of(spec), ..self.drawn(key, card, Some(app), client) }
    }

    async fn call(&self, caller: &Caller, app: &str, function: &str, input: Value) -> Result<Value, ApiError> {
        crate::plugins::routes::call_of(&self.plugins, caller, app, function, input).await
    }

    /// A tap in a card of the desk: the app's function with what the part carries, joined as the panel joins it, and
    /// the card after it.
    pub async fn tap(&self, caller: &Caller, client: &Client, key: &str, tap: &Tap) -> Result<Tapped, ApiError> {
        let mut answer = Tapped { said: String::new(), card: None, widget: None, open: None, again: None };
        if tap.tap == "panel" {
            caller.signed_in()?;
            answer.open = Some("panel");
            return Ok(answer);
        }
        if key.starts_with(CORE) {
            (answer.said, answer.open) = self.own_tap(caller, key, tap).await?;
            answer.widget = self.card(caller, client, key).await.ok();
            return Ok(answer);
        }
        let (app, spec) = self.app_card(caller.signed_in()?, key)?;
        let after = self.call(caller, &app, &tap.tap, input_of(tap)?).await?;
        // The function may answer with the card as it is now; else the card is read again.
        answer.widget = match card_in(after) {
            Some(card) => Some(self.app_drawn(key, card, &app, &spec, client)),
            // The tap is done whatever comes of the reading: with no card, the phone reads it again itself.
            None => self.card(caller, client, key).await.ok(),
        };
        Ok(answer)
    }

    /// A change from a phone, written, told to the event log and to the open panels and phones.
    fn change(&self, principal: &Principal, row: &Row, change: &Change) -> Result<(), ApiError> {
        let layout = self.layout(row)?;
        let widgets = self.widgets(row, principal, &layout);
        let on = keys_of(&widgets, &layout, row);
        let one = |key: &str| widgets.iter().find(|one| one.stands.key == key);
        let there = |key: &str| if on.iter().any(|entry| entry == key) { Ok(()) } else { Err(gone()) };
        let (why, named) = match change {
            Change::Move { key, .. } => {
                there(key)?;
                (Some(Why::Move), vec![key.clone()])
            }
            Change::Size { key, size } => {
                there(key)?;
                if !one(key).is_some_and(|one| one.stands.sizes.contains(size)) {
                    return Err(ApiError::field("size", crate::tr!(works::field_field_is, field = "size")));
                }
                (Some(Why::Size), vec![key.clone()])
            }
            Change::Remove { key } => {
                there(key)?;
                // An agent's card off the desk is deleted, as in the panel: it cannot be put back.
                if let Some(id) = key.strip_prefix(pinned::KEY) {
                    let (row, card) = self.pinned(principal, id)?;
                    return take_off(&self.db, &self.chat, &self.screen, &row, &card);
                }
                (None, Vec::new())
            }
            Change::Add { key } => {
                let of_module = || {
                    let app = key.strip_prefix(PACKAGE).and_then(|rest| rest.split_once('.')).map(|(app, _)| app);
                    let parts = self.plugins.panel_parts();
                    app.is_some_and(|app| {
                        self.plugins.seen_by(app, principal)
                            && parts.iter().any(|part| part.id == app && part.module.is_some())
                    })
                };
                if one(key).is_none() && !(desks::hidden(&layout).contains(key) && of_module()) {
                    return Err(gone());
                }
                (None, Vec::new())
            }
        };
        let kept = desks::kept(&self.db, &row.row)?.map(|(layout, _)| layout).filter(Value::is_object);
        if kept.as_ref() == Some(&rules::changed(kept.clone(), change, &on)) {
            return Ok(());
        }
        let (old, new, at) = desks::rewrite(&self.db, &row.row, |layout| rules::changed(layout, change, &on))?;
        desks::told(&self.db, row, old.as_ref(), Some(&new), why, &named);
        self.chat.desk_written(&row.desk, &at);
        Ok(())
    }
}

/// The keys of the widgets on a desk, in the desk's own order.
fn keys_of(widgets: &[Listed], layout: &Value, row: &Row) -> Vec<String> {
    let stands: Vec<Stands> = widgets.iter().map(|one| one.stands.clone()).collect();
    rules::ordered(&stands, layout, row.project.is_some()).into_iter().map(|one| one.key.clone()).collect()
}

fn gone() -> ApiError {
    ApiError::not_found(crate::tr!(services::there_is_no_such_card))
}

fn ms_of(at: &str) -> Option<u64> {
    let at = chrono::DateTime::parse_from_rfc3339(at).ok()?;
    u64::try_from(at.timestamp_millis()).ok()
}

/// A function's answer as a card: itself or its field `card`; not a card, none (panel/src/cards/parts.tsx, `cardOf`).
fn card_in(answer: Value) -> Option<Value> {
    let Value::Object(mut fields) = answer else { return None };
    let card = match fields.remove("card") {
        Some(Value::Object(card)) => card,
        Some(other) => {
            fields.insert("card".into(), other);
            fields
        }
        None => fields,
    };
    card.keys().any(|part| cards::is_part(part)).then_some(Value::Object(card))
}

/// What a tap gives the function: the part's own `with`, and over it what the person gave.
fn input_of(tap: &Tap) -> Result<Value, ApiError> {
    let fields = |field: &str, value: &Option<Value>| match value {
        None | Some(Value::Null) => Ok(Map::new()),
        Some(Value::Object(fields)) => Ok(fields.clone()),
        Some(_) => Err(ApiError::field(field, crate::tr!(works::field_field_is, field = field))),
    };
    let mut input = fields("with", &tap.with)?;
    input.extend(fields("value", &tap.value)?);
    Ok(Value::Object(input))
}

/// A pinned card taken off its desk: it goes, and its key leaves the layout (a `desk.change`); it leaves the computer's
/// desktop too, where a person put its widget.
pub fn take_off(db: &Db, chat: &Chat, screen: &Screen, row: &Row, card: &Pinned) -> Result<(), ApiError> {
    let at = pinned::unpin(db, &card.id)?.ok_or_else(gone)?;
    let data = json!({ "desk": row.desk, "what": "unpin", "widget": card.key(), "agent": card.agent });
    let event = Event::new(course::current().unwrap_or_default(), kinds::DESK_CHANGE, row.who.clone(), How::Said);
    db.course().write(event.data(data));
    for float in screen.forget(&card.key()) {
        screen.note(row.who.clone(), "off_screen", &float);
    }
    chat.desk_written(&row.desk, &at);
    Ok(())
}

#[derive(Debug, Default, Deserialize)]
struct Asked {
    #[serde(default)]
    desk: Option<String>,
}

async fn list(Uses(parts): Uses<Parts>, caller: Caller, Query(asked): Query<Asked>) -> ApiResult<DeskView> {
    let principal = caller.permitted(STATION_VIEW)?;
    let row = parts.row(principal, asked.desk.as_deref())?;
    Ok(ok(parts.view(&row, principal)?))
}

/// The tag of a card: its parts and its pictures' versions, not when it was read.
fn tag_of(view: &CardView) -> String {
    let told = json!([view.card, view.nothing, view.refresh_s]).to_string();
    let hash = Sha256::digest(told.as_bytes());
    let hex: String = hash.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    format!("\"{hex}\"")
}

/// Whether the client has this very card (`If-None-Match`).
fn has_it(headers: &HeaderMap, tag: &str) -> bool {
    let given = headers.get(header::IF_NONE_MATCH).and_then(|value| value.to_str().ok()).unwrap_or_default();
    given.split(',').any(|one| one.trim().trim_start_matches("W/") == tag)
}

async fn widget(
    Uses(parts): Uses<Parts>,
    caller: Caller,
    headers: HeaderMap,
    Path(key): Path<String>,
) -> Result<Response, ApiError> {
    caller.permitted(STATION_VIEW)?;
    let view = parts.card(&caller, &Client::of(&headers, &parts.bus), &key).await?;
    let tag = tag_of(&view);
    let mut response =
        if has_it(&headers, &tag) { StatusCode::NOT_MODIFIED.into_response() } else { ok(view).into_response() };
    let answer = response.headers_mut();
    answer.insert(header::ETAG, HeaderValue::from_str(&tag).map_err(ApiError::internal)?);
    answer.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
    Ok(response)
}

/// `{do, key, onto?, size?, desk?}`: one change of the desk.
#[derive(Debug, Deserialize)]
struct ChangeBody {
    #[serde(rename = "do")]
    what: String,
    key: String,
    #[serde(default)]
    onto: Option<String>,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    desk: Option<String>,
}

impl ChangeBody {
    fn change(self) -> Result<Change, ApiError> {
        let key = self.key;
        Ok(match self.what.as_str() {
            "move" => Change::Move { key, onto: self.onto },
            "size" => {
                let size = self.size.as_deref().and_then(TileSize::parse);
                let size =
                    size.ok_or_else(|| ApiError::field("size", crate::tr!(works::field_field_is, field = "size")))?;
                Change::Size { key, size }
            }
            "remove" => Change::Remove { key },
            "add" => Change::Add { key },
            _ => return Err(ApiError::field("do", crate::tr!(works::field_field_is, field = "do"))),
        })
    }
}

async fn change(Uses(parts): Uses<Parts>, caller: Caller, Body(body): Body<Value>) -> ApiResult<DeskView> {
    let principal = caller.permitted(STATION_VIEW)?;
    let body: ChangeBody = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    let row = parts.row(principal, body.desk.as_deref())?;
    parts.change(principal, &row, &body.change()?)?;
    Ok(ok(parts.view(&row, principal)?))
}
