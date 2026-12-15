//! `/home/v1/devices/*` on a computer that is a Турбо (docs/plans/turbo-devices.md): its devices for its home's centre.
//! The centre has already decided who may do what — the person, the app's links, the «да»; this computer checks only
//! that the home is one it gives devices to (`devices`, the home's key, «Кому помогаю»), that it gives this kind
//! («Что этот компьютер даёт дому», `turbo_shares`), and that a thing at hand is reached from home: at the home
//! network's address, or over a link from this computer's «Сети дома» (owner 20.11, 6; docs/plans/self-host.md, 2.1).
//!
//! - `POST /home/v1/devices/<kind>/call {handle, input}` — a letter to one of its devices, its answer back.
//! - `GET /home/v1/devices/midi/stream` — the notes' channel for the centre (src/midi/relay.rs): the same frames as a
//!   page's `/api/v1/midi/ws`, the centre's own owner; only from home — the link carries no WebSocket.
//! - `GET /home/v1/devices/midi/events` and `POST /home/v1/devices/midi/send {token, frame}` — the same channel over
//!   the link (src/midi/events.rs): the frames as lines of one long answer, the hub's by requests with its token; to a
//!   hub whose link comes from this computer's «Сети дома» (docs/plans/self-host.md, 2.1).
//! - `POST /home/v1/devices/midi/read` — a `.mid` read into tracks for a centre whose build has no MIDI.
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, WebSocketUpgrade};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;
use serde_json::Value;

use super::serve::{allowed, Door, Needs};
use crate::bus::providers::devices::{Device, Nature};
use crate::bus::Bus;
use crate::bus::BusFolders;
use crate::helpers::contract::Ability;
use crate::home::turbo_devices::HouseDevices;
use crate::midi::MidiService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::settings::SettingsService;

pub fn router<S: crate::home_server::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/home/v1/devices/{kind}/call", post(call))
        .route("/home/v1/devices/midi/stream", get(stream))
        .route("/home/v1/devices/midi/events", get(events))
        .route("/home/v1/devices/midi/send", post(send))
        .route("/home/v1/devices/midi/read", post(read))
        .route("/home/v1/files/call", post(files_call))
}

#[derive(Debug, Deserialize)]
struct FilesLetter {
    /// `files/home/…`: the household's folders only — never an app's, a person's or a project's.
    to: String,
    handle: String,
    #[serde(default)]
    input: Value,
}

/// A letter to this computer's home folder from its home's centre (the owner's decision 1, 6 of 20.11: the home's
/// folders are every place's; folders reach from afar, a flash drive only from home). The centre has decided who may;
/// this computer checks its own «Что даёт дому».
async fn files_call(
    Uses(door): Uses<Door>,
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Body(letter): Body<FilesLetter>,
) -> ApiResult<Value> {
    allowed(&door, &caller, Needs::Ability(Ability::Files))?;
    let shares = settings.get(&crate::settings::definitions::TURBO_SHARES, None).unwrap_or_default();
    if !shares.gives("folders", false) {
        return Err(ApiError::forbidden(crate::tr!(
            "Этот компьютер не даёт дому свои папки: это включают на нём, на странице «Этот компьютер»."
        )));
    }
    let to = crate::bus::Address::parse(&letter.to).map_err(ApiError::bad_request)?;
    let home = format!("{}/home/", crate::bus::address::FILES);
    if !to.as_str().starts_with(&home) {
        return Err(ApiError::forbidden(crate::tr!("Дому отдаются только папки дома.")));
    }
    let attached = format!("{home}{}", crate::bus::providers::files::ATTACHED);
    if to.as_str().starts_with(&attached) {
        if !shares.gives("storage", false) {
            return Err(ApiError::forbidden(crate::tr!(
                "Этот компьютер не даёт дому флешки: это включают на нём, на странице «Этот компьютер»."
            )));
        }
        // A drive is a thing at hand: the home's only while this computer is at home — or its link comes from this
        // computer's «Сети дома» (docs/plans/self-host.md, 2.1).
        if caller.link().is_some_and(|link| !link.near) {
            return Err(ApiError::conflict(crate::tr!(
                "Флешки этого компьютера дому не видны: он сейчас не дома, на связи не из домашней сети."
            )));
        }
    }
    let files = bus.files().ok_or_else(|| ApiError::not_found(crate::tr!("папок здесь нет")))?;
    let from = crate::bus::Address::new(crate::bus::address::GATEWAY, "centre").map_err(ApiError::internal)?;
    let letter = crate::bus::Letter {
        id: 0,
        from,
        to,
        handle: letter.handle,
        input: letter.input,
        files: Vec::new(),
        trail: crate::bus::Trail::system(),
    };
    use crate::bus::Provider;
    match files.call(letter).await {
        Ok(answer) => Ok(ok(answer)),
        Err(crate::bus::BusError::NotFound(what)) => Err(ApiError::not_found(what)),
        Err(crate::bus::BusError::Denied(why)) => Err(ApiError::forbidden(why)),
        Err(error) => Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, error.to_string())),
    }
}

#[derive(Debug, Deserialize)]
struct Letter {
    handle: String,
    #[serde(default)]
    input: Value,
}

/// The device of a kind this computer gives its home now; a thing at hand only to a home that reaches it from home, or
/// over a link from this computer's «Сети дома».
fn given(
    door: &Door,
    house: &HouseDevices,
    settings: &SettingsService,
    caller: &Caller,
    kind: &str,
) -> Result<Arc<dyn Device>, ApiError> {
    allowed(door, caller, Needs::Ability(Ability::Devices))?;
    let device = house
        .local()
        .get(kind)
        .ok_or_else(|| ApiError::not_found(crate::tr!("У этого компьютера нет «{kind}».", kind = kind)))?;
    let shares = settings.get(&crate::settings::definitions::TURBO_SHARES, None).unwrap_or_default();
    if !shares.gives(kind, device.sensitive()) {
        return Err(ApiError::forbidden(crate::tr!(
            "Этот компьютер не даёт дому «{title}»: это включают на нём, на странице «Этот компьютер».",
            title = device.title()
        )));
    }
    if device.nature() == Nature::Physical && caller.link().is_some_and(|link| !link.near) {
        return Err(ApiError::conflict(crate::tr!(
            "«{title}» — у этого компьютера, а он сейчас не дома: на связи не из домашней сети.",
            title = device.title()
        )));
    }
    Ok(device)
}

/// A letter to one of its devices.
async fn call(
    Uses(door): Uses<Door>,
    Uses(house): Uses<Arc<HouseDevices>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Path(kind): Path<String>,
    Body(letter): Body<Letter>,
) -> ApiResult<Value> {
    let device = given(&door, &house, &settings, &caller, &kind)?;
    match device.call(&letter.handle, letter.input).await {
        Ok(answer) => Ok(ok(answer)),
        Err(crate::bus::BusError::NotFound(what)) => {
            Err(ApiError::not_found(crate::tr!("Такого умения нет: {what}", what = what)))
        }
        Err(error) => Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, error.to_string())),
    }
}

/// The centre's channel of notes from the home network: over the link, which carries no WebSocket, `events` serves.
async fn stream(
    Uses(door): Uses<Door>,
    Uses(house): Uses<Arc<HouseDevices>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(midi): Uses<Arc<MidiService>>,
    caller: Caller,
    upgrade: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    given(&door, &house, &settings, &caller, "midi")?;
    midi.may_hear(crate::midi::CENTRE, caller.zone).map_err(ApiError::forbidden)?;
    Ok(crate::midi::socket::upgrade(upgrade, midi.clone(), crate::midi::CENTRE.to_string(), caller.zone))
}

/// The centre's channel of notes over the link: lines of one long answer, ended before the link's limit for a request
/// (src/midi/events.rs). Its hub is looked at again while it runs: a home no longer given the keyboard — «Помогать
/// хабу» off, the tick taken back — hears why, and the channel ends.
async fn events(
    Uses(door): Uses<Door>,
    Uses(house): Uses<Arc<HouseDevices>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(clients): Uses<Arc<crate::helpers::clients::Clients>>,
    Uses(midi): Uses<Arc<MidiService>>,
    caller: Caller,
) -> Result<Response, ApiError> {
    let device = given(&door, &house, &settings, &caller, "midi")?;
    // A link `given` let by comes from this computer's «Сети дома»: its hub is at home.
    let zone = if caller.link().is_some() { Zone::Home } else { caller.zone };
    midi.may_hear(crate::midi::CENTRE, zone).map_err(ApiError::forbidden)?;
    let client = caller.link().map(|link| link.client.clone());
    let sensitive = device.sensitive();
    let still: crate::midi::events::Still = Arc::new(move || {
        let shares = settings.get(&crate::settings::definitions::TURBO_SHARES, None).unwrap_or_default();
        let given = client.as_ref().is_none_or(|client| clients.gives(client, Ability::Devices));
        match given && shares.gives("midi", sensitive) {
            true => Ok(()),
            false => Err(crate::tr!("Этот компьютер больше не даёт дому клавиатуру.")),
        }
    });
    let lines =
        crate::midi::events::open(midi.clone(), crate::midi::CENTRE, zone, still).map_err(ApiError::conflict)?;
    Response::builder()
        .header(header::CONTENT_TYPE, "application/x-ndjson")
        .header(header::CACHE_CONTROL, "no-store")
        .body(axum::body::Body::from_stream(lines))
        .map_err(ApiError::internal)
}

#[derive(Debug, Deserialize)]
struct Sent {
    token: String,
    frame: Value,
}

/// A frame of the centre's for the owner of its channel over the link: its answer, when it has one.
async fn send(
    Uses(door): Uses<Door>,
    Uses(house): Uses<Arc<HouseDevices>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(midi): Uses<Arc<MidiService>>,
    caller: Caller,
    Body(sent): Body<Sent>,
) -> ApiResult<Value> {
    given(&door, &house, &settings, &caller, "midi")?;
    let answer =
        crate::midi::events::send(&midi, crate::midi::CENTRE, &sent.token, &sent.frame).map_err(ApiError::conflict)?;
    Ok(ok(serde_json::json!({ "answer": answer })))
}

/// A `.mid` read into tracks, for a centre whose build has no MIDI; the file is kept nowhere.
async fn read(Uses(door): Uses<Door>, caller: Caller, bytes: Bytes) -> ApiResult<crate::midi::file::SongView> {
    allowed(&door, &caller, Needs::Ability(Ability::Devices))?;
    if bytes.len() > crate::midi::file::FILE_MAX {
        return Err(ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, crate::tr!("Файл MIDI слишком большой.")));
    }
    let reading = tokio::task::spawn_blocking(move || crate::midi::file::read(&bytes));
    match tokio::time::timeout(std::time::Duration::from_secs(1), reading).await {
        Ok(Ok(Ok(song))) => Ok(ok(song)),
        Ok(Ok(Err(why))) => Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, why)),
        _ => Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, crate::tr!("Файл не прочитался за секунду."))),
    }
}
