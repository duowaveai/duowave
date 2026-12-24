//! The pictures of the cards a phone draws itself (docs/plans/phone-cards/README.md, «Pictures»). The panel asks the
//! media engine for keys that live some hours; a phone keeps a picture for as long as it is the same, so each picture
//! in a card given to it carries its address, `url`, with the file's version inside:
//! `/api/v1/client/picture?app=…&name=…&v=…`. A file written anew under its name gets another address. A picture whose
//! file is not there has no `url`: the phone draws the thing's first letter.
//!
//! `GET /api/v1/client/picture?app=&name=|address=&v=&size=` gives the picture made small, a JPEG or a see-through PNG,
//! by the same letter `media` of the bus and the same rights as `POST /api/v1/media/links` (gateway/media/routes.rs):
//! the app whose card it is asks for the person looking, a card with no app is asked as the person. 404: no such file,
//! 403: not theirs, 415: no picture a phone draws.

use std::sync::Arc;

use axum::extract::Query;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::files::files_of;
use crate::bus::address::Address;
use crate::bus::providers::files::{path, Files};
use crate::bus::{Bus, BusError, BusFolders};
use crate::gateway::media::kind::Kind as MediaKind;
use crate::gateway::media::{engine, routes};
use crate::platform::http::{ApiError, Caller, Uses, Zone};
use crate::rights::api_error;
use crate::utils::preview;

crate::route_needs!(Arc<Bus>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new().route(PATH, get(picture))
}

const PATH: &str = "/api/v1/client/picture";
/// By an address with the file's version in it: the phone keeps the picture and never asks again.
const FOR_EVER: &str = "private, max-age=31536000, immutable";
/// By an address without it, or with an old one.
const ASK_AGAIN: &str = "private, no-cache";

/// The folders the pictures of cards lie in: what a client's cards take their pictures' addresses from.
#[derive(Clone)]
pub struct Pictures(Arc<Files>);

impl std::fmt::Debug for Pictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pictures")
    }
}

impl PartialEq for Pictures {
    fn eq(&self, other: &Pictures) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Pictures {}

/// Where a picture lies, as the panel reads it (panel/src/cards/media.tsx, `targetOf`): the home's address as it is,
/// a name in the app's own folder. A name with no app is nowhere.
fn place_of(app: Option<&str>, name: Option<&str>, address: Option<&str>) -> Option<String> {
    let given = |text: Option<&str>| text.map(str::to_string).filter(|text| !text.is_empty());
    given(address).or_else(|| Some(format!("files/app/{}/{}", given(app)?, given(name)?)))
}

impl Pictures {
    /// The pictures of the home's folders; none on a station, which keeps no such files.
    pub fn of(bus: &Bus) -> Option<Pictures> {
        bus.files().map(Pictures)
    }

    /// The file's version: it changes when the file is written anew. None: no such file.
    fn version(&self, place: &str) -> Option<String> {
        let spot = self.0.places().spot(&Address::parse(place).ok()?)?;
        let meta =
            std::fs::metadata(path::existing(&spot.root, &spot.rest).ok()?).ok().filter(|meta| meta.is_file())?;
        let at = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        Some(hex::encode(&Sha256::digest(format!("{}|{at}", meta.len()))[..8]))
    }

    /// A picture's reference with its address on this hub; as it was when there is no file.
    fn address(&self, picture: &mut Value, app: Option<&str>) {
        let Some(fields) = picture.as_object_mut() else { return };
        // The hub's word alone: what a card brought under this name is not an address of ours.
        fields.remove("url");
        let text = |key: &str| fields.get(key).and_then(Value::as_str);
        let (name, address) = (text("name"), text("address"));
        let Some(version) = place_of(app, name, address).and_then(|place| self.version(&place)) else { return };
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if let Some(app) = app {
            query.append_pair("app", app);
        }
        match address.filter(|address| !address.is_empty()) {
            Some(address) => query.append_pair("address", address),
            None => query.append_pair("name", name.unwrap_or_default()),
        };
        let url = format!("{PATH}?{}", query.append_pair("v", &version).finish());
        fields.insert("url".into(), Value::String(url));
    }

    /// Every picture of a card with its address: `picture`, `model3d.poster`, `look.picture`, the pictures of `feed`
    /// and `items`, and the sites' marks of `items`.
    pub fn give(&self, card: &mut Map<String, Value>, app: Option<&str>) {
        if let Some(picture) = card.get_mut("picture") {
            self.address(picture, app);
        }
        for (part, field) in [("model3d", "poster"), ("look", "picture")] {
            if let Some(picture) = card.get_mut(part).and_then(|part| part.get_mut(field)) {
                self.address(picture, app);
            }
        }
        for (part, field) in [("feed", "picture"), ("items", "picture"), ("items", "mark")] {
            for entry in card.get_mut(part).and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(picture) = entry.get_mut(field) {
                    self.address(picture, app);
                }
            }
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct Asked {
    #[serde(default)]
    app: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    v: Option<String>,
    /// Its longer side at most, in points of the picture.
    #[serde(default)]
    size: Option<u32>,
}

/// No picture a phone draws: a page, an icon of a tab, a sound, a broken file.
fn not_drawn(why: String) -> ApiError {
    ApiError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, why)
}

async fn picture(Uses(bus): Uses<Arc<Bus>>, caller: Caller, Query(asked): Query<Asked>) -> Result<Response, ApiError> {
    let app = asked.app.as_deref().filter(|app| !app.is_empty());
    let place = place_of(app, asked.name.as_deref(), asked.address.as_deref())
        .ok_or_else(|| ApiError::bad_request("app, name | address"))?;
    let right = routes::right_to(app, std::slice::from_ref(&place));
    let (trail, from) = routes::sender(&caller, app, &right)?;
    let to = Address::parse(&place).map_err(ApiError::bad_request)?;
    let files = files_of(&bus)?;
    let link = bus.call(trail, from, to, "media", json!({}), vec![]).await.map_err(|error| match error {
        BusError::Failed(why) => not_drawn(why),
        other => api_error(other),
    })?;
    let media = files.media_shared();
    let ticket = link.get("key").and_then(Value::as_str).and_then(|key| media.ticket(key));
    let ticket = ticket.ok_or_else(|| ApiError::not_found(crate::tr!(plugins::this_file_is)))?;
    if ticket.home_only && caller.zone == Zone::Remote {
        return Err(ApiError::forbidden(crate::tr!(plugins::this_file_is_not)));
    }
    if ticket.sniffed.kind != MediaKind::Image {
        return Err(not_drawn(crate::tr!(plugins::this_picture_cannot)));
    }
    let current = Pictures(files).version(&place);
    let cache = if current.is_some() && current == asked.v { FOR_EVER } else { ASK_AGAIN };
    let side = asked.size.unwrap_or(preview::SIDE);
    let turn = media.turn().await.map_err(ApiError::internal)?;
    let kept = media.previews().to_path_buf();
    let made = tokio::task::spawn_blocking(move || preview::clear(&ticket.path, side, &kept));
    let (bytes, mime) = made.await.map_err(|error| ApiError::internal(error.to_string()))?.map_err(not_drawn)?;
    drop(turn);
    let mut response = bytes.into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    engine::safe(response.headers_mut(), cache);
    Ok(response)
}
