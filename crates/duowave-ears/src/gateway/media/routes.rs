//! `POST /api/v1/media/links`: keys to show and play, for the panel (docs/plans/feed.md, «Один движок показа»).
//!
//! A person asks for files of the home folder as themself — their role, their place (at home or away). An app's
//! window or card asks through the panel for the person looking at it (`app`): the letters go as that app, for that
//! person — its own folder always, others by its links. Either way it is the bus that checks, by the folders' letter
//! `media`, and the engine that gives the keys. `{folder, names}` asks for a page of a folder in one letter (the bus
//! lets a chain send 32); `{addresses}` — files anywhere, a letter each, up to 64.
//!
//! The panel's own asking needs the apps' right, but for a work's files alone (`files/work/<id>/…`, the pictures of an
//! agent's card in the chat, docs/plans/own-agent/result-cards.md): those need the chat's right, as the chat itself.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::core::folders::PAGE_MOST;
use crate::core::identity::permissions::use_of;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::rights::address::{Address, FILES, PERSON};
use crate::rights::api_error;
use crate::rights::{BusError, Trail};
use crate::skills::capabilities::CapabilityName;

/// Files by their addresses in one request at most.
pub const ADDRESSES_MOST: usize = 64;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinksBody {
    /// The app whose window or card asks: the letters go as it, for the person signed in.
    #[serde(default)]
    app: Option<String>,
    /// Files by their addresses: `files/home/Photos/кот.jpg`, `files/app/feed/episodes/01.mp4`.
    #[serde(default)]
    addresses: Vec<String>,
    /// Or a folder and the names of files in it.
    #[serde(default)]
    folder: Option<String>,
    #[serde(default)]
    names: Vec<String>,
    /// How long each plays too: a few kilobytes of each are read.
    #[serde(default)]
    probe: bool,
}

/// The right a request needs: the chat's when the person asks for a work's files alone (`files/work/<id>/…`, the
/// works' place of the files provider, bus/providers/files/places.rs, a floor above); the apps' for anything else. The
/// bus checks the chat's right again on each letter to a work's folder.
fn right_for(body: &LinksBody) -> String {
    let asked = match body.folder.as_deref() {
        Some(folder) => vec![folder.to_string()],
        None => body.addresses.clone(),
    };
    right_to(body.app.as_deref(), &asked)
}

/// The same of these addresses: the chat's right for a work's files alone, the apps' for anything else.
pub fn right_to(app: Option<&str>, addresses: &[String]) -> String {
    let work = |address: &String| {
        Address::parse(address).is_ok_and(|address| address.kind() == FILES && address.name() == Some("work"))
    };
    let only_work = app.is_none_or(str::is_empty) && !addresses.is_empty() && addresses.iter().all(work);
    use_of(if only_work { CapabilityName::Chat } else { CapabilityName::Plugins })
}

/// The person's chain and their letters' sender: themself, or the app whose face asks.
pub fn sender(caller: &Caller, app: Option<&str>, right: &str) -> Result<(Trail, Address), ApiError> {
    let principal = caller.permitted(right)?;
    let trail = Trail::principal(principal).from_afar(caller.zone == Zone::Remote);
    match app {
        Some(id) => {
            let from = Address::app(id);
            if from.name() != Some(id) {
                return Err(ApiError::bad_request(crate::tr!(plugins::app_app_s)));
            }
            let trail = trail.entering(id).map_err(|error| api_error(BusError::from(error)))?;
            Ok((trail, from))
        }
        None => Ok((trail, Address::new(PERSON, &principal.id).map_err(ApiError::bad_request)?)),
    }
}

/// One answer of the letter `media` as the panel reads it: the link with its address, or why not.
fn answered(address: &str, answer: Result<Value, BusError>) -> Value {
    match answer {
        Ok(mut link) => {
            link["address"] = json!(address);
            link
        }
        Err(error) => json!({ "address": address, "error": error.to_string() }),
    }
}

pub async fn links(
    Uses(bus): Uses<Arc<crate::rights::Bus>>,
    caller: Caller,
    Body(body): Body<LinksBody>,
) -> ApiResult<Value> {
    // No one signed in — no answer at all, not a list of refusals.
    let right = right_for(&body);
    caller.permitted(&right)?;
    let app_id = body.app.as_deref().filter(|id| !id.is_empty());
    let input = json!({ "probe": body.probe });
    if let Some(folder) = body.folder.as_deref() {
        if body.names.len() > PAGE_MOST {
            return Err(ApiError::bad_request(crate::tr!(plugins::names_up_to, most = PAGE_MOST)));
        }
        let to = Address::parse(folder).map_err(ApiError::bad_request)?;
        let (trail, from) = sender(&caller, app_id, &right)?;
        let mut input = input;
        input["names"] = json!(body.names);
        let answer = bus.call(trail, from, to.clone(), "media", input, vec![]).await.map_err(api_error)?;
        let links: Vec<Value> = answer
            .get("links")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|mut link| {
                let name = link.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
                link["address"] = json!(to.join(&name).map(|address| address.to_string()).unwrap_or_default());
                link
            })
            .collect();
        return Ok(ok(json!({ "links": links })));
    }
    if body.addresses.len() > ADDRESSES_MOST {
        return Err(ApiError::bad_request(crate::tr!(plugins::addresses_up_to, most = ADDRESSES_MOST)));
    }
    // A letter each, each its own chain: a chain may send 32 letters in all.
    let asked = body.addresses.iter().map(|address| {
        let (bus, input) = (bus.clone(), input.clone());
        let sent = sender(&caller, app_id, &right);
        async move {
            let to = match Address::parse(address) {
                Ok(to) => to,
                Err(error) => return json!({ "address": address, "error": error }),
            };
            match sent {
                Ok((trail, from)) => answered(address, bus.call(trail, from, to, "media", input, vec![]).await),
                Err(error) => json!({ "address": address, "error": error.to_string() }),
            }
        }
    });
    let links = futures::future::join_all(asked).await;
    Ok(ok(json!({ "links": links })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_works_files_alone_need_the_chats_right_and_anything_else_the_apps() {
        let body = |app: Option<&str>, addresses: &[&str], folder: Option<&str>| LinksBody {
            app: app.map(str::to_string),
            addresses: addresses.iter().map(|address| address.to_string()).collect(),
            folder: folder.map(str::to_string),
            ..LinksBody::default()
        };
        let chat = use_of(CapabilityName::Chat);
        let apps = use_of(CapabilityName::Plugins);
        assert_eq!(right_for(&body(None, &["files/work/17/постер.jpg", "files/work/18/a.png"], None)), chat);
        assert_eq!(right_for(&body(Some(""), &[], Some("files/work/17"))), chat);
        // Anything else asked with it, an app's face, or nothing asked: the apps' right, as before.
        assert_eq!(right_for(&body(None, &["files/work/17/a.png", "files/home/Photos/a.jpg"], None)), apps);
        assert_eq!(right_for(&body(Some("p-1"), &["files/work/17/a.png"], None)), apps);
        assert_eq!(right_for(&body(None, &["files/workshop/a.png", "files/home/Work/a.png"], None)), apps);
        assert_eq!(right_for(&body(None, &[], None)), apps);
    }
}
