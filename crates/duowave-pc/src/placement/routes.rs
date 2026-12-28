//! The placement's routes with the computer's own: the moves, its stations' updates and voices, pairing a station or
//! a computer of the home, «Поиск дома»'s probe, the desktop's «не засыпать», the helper's switch.

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Query};
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Value};

pub use duowave_home::placement::routes::*;

use crate::config::Config;
use crate::core::identity::home::Identity;
use crate::core::identity::permissions::{SETTINGS_EDIT, STATIONS_MANAGE, STATION_VIEW};
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller, Uses};

pub fn router<S>() -> Router<S>
where
    S: crate::placement::RouteNeeds + duowave_home::placement::RouteNeeds,
{
    let computer = Router::new()
        .route("/api/v1/placement/move", post(pc::start_move))
        .route("/api/v1/placement/move/{id}", get(pc::move_job))
        .route("/api/v1/placement/auto-update", post(pc::auto_update))
        .route("/api/v1/placement/update-station", post(pc::update_station))
        .route("/api/v1/placement/inspect", post(pc::inspect))
        .route("/api/v1/placement/station-voice", post(pc::station_voice))
        .route("/api/v1/placement/link", post(pc::link))
        .route("/api/v1/placement/pair-station", post(pc::pair_station))
        .route("/api/v1/placement/relink-station", post(pc::relink_station))
        .route("/api/v1/placement/pair-code", post(pc::pair_code))
        .route("/api/v1/placement/pair-code/{id}", get(pc::pair_code_look).post(pc::pair_code_enter))
        .route("/api/v1/placement/pair-code/{id}/say", post(pc::pair_code_say))
        .route("/api/v1/placement/probe", get(pc::probe))
        .route("/api/v1/desktop/awake", get(pc::awake).put(pc::set_awake))
        .route("/api/v1/desktop/autostart", get(pc::autostart).put(pc::set_autostart))
        .route("/api/v1/placement/helper", post(pc::helper))
        .route("/api/v1/placement/retry", post(pc::retry));
    duowave_home::placement::routes::router::<S>().merge(computer.layer(DefaultBodyLimit::max(BODY_LIMIT)))
}

pub(crate) fn chosen(
    station_gateway: &Arc<crate::placement::watch::StationGateways>,
    pick: &Pick,
) -> Result<Arc<super::watch::StationGateway>, ApiError> {
    station_gateway
        .pick(pick.station.as_deref())
        .ok_or_else(|| ApiError::conflict(crate::tr!(placement::which_speaker_several)))
}

pub mod pc {
    use super::*;
    use crate::access::AccessService;
    use crate::core::identity::permissions::SYSTEM_UPDATE;
    use crate::home::join::Joins;
    use crate::placement::moves::{MoveJob, MoveRequest, MoveTo};
    use crate::stations::connect::quasar_config::{parse_gateway_host, parse_gateway_host_or, plain_address};

    pub async fn start_move(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        Uses(station_connect): Uses<Arc<crate::stations::connect::station_connect::StationConnectService>>,
        Uses(moves): Uses<Arc<crate::placement::moves::MovesService>>,
        caller: Caller,
        Body(body): Body<Value>,
    ) -> ApiResult<MoveJob> {
        caller.permitted(STATIONS_MANAGE)?;
        let to: MoveTo = serde_json::from_value(body.get("to").cloned().unwrap_or(Value::Null))
            .map_err(|_| ApiError::bad_request(crate::tr!(placement::to_station_stationserver)))?;
        let picked = body.get("station").and_then(Value::as_str);
        let record = station_gateway.pick(picked).and_then(|station| station.record());
        let address = body
            .get("address")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| record.as_ref().map(|record| record.address.clone()))
            .and_then(|address| plain_address(&address))
            .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::address_speaker_s)))?;
        let gateway = match body.get("gateway").and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()) {
            // Typed without a port: this gateway's own port, not 80.
            Some(text) => Some(
                parse_gateway_host_or(text, station_connect.port())
                    .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::gateway_address_port)))?,
            ),
            // Nobody typed it: this computer's address in the station's network.
            None if !matches!(to, MoveTo::Yandex | MoveTo::Away | MoveTo::Forget) => {
                let addresses = station_connect.home_addresses(
                    &crate::stations::connect::station_connect::host_interfaces(),
                    crate::stations::connect::station_connect::in_container(),
                );
                crate::placement::watch::pick_home(&addresses, &address).and_then(|text| parse_gateway_host(&text))
            }
            None => None,
        };
        // «Убрать из дома» takes everything of ours off the station, its data too: never the home's own hub.
        if matches!(to, MoveTo::Away | MoveTo::Forget) {
            let hub = crate::home::devices::centre_elsewhere(&station_gateway).and_then(|centre| centre.record());
            if hub.is_some_and(|hub| plain_address(&hub.address).as_deref() == Some(address.as_str())) {
                return Err(ApiError::conflict(crate::tr!(placement::this_speaker_is)));
            }
        }
        // The home's settings live at its centre, never on a computer (docs/plans/home-and-devices.md, stage 3).
        let settings_home = crate::settings::definitions::SettingsHome::Station;
        // «Ещё колонка» (stage 5): the centre the new ear joins — found before the move links the station here.
        let ear_of = if to == MoveTo::Ear {
            let (address, port, key, name) = crate::home::ear::centre_for_ear(&station_gateway)?;
            Some(crate::placement::moves::EarTarget { address, port, key, name })
        } else {
            None
        };
        // An ear leans on the centre, not on this computer as its server.
        let gateway = if to == MoveTo::Ear { None } else { gateway };
        let request = MoveRequest {
            to,
            address,
            gateway,
            settings_home,
            remove: body.get("remove").and_then(Value::as_bool).unwrap_or(false),
            // «Заменить дом на колонке»: only this way a move covers a station's own home (stage 0).
            replace_home: body.get("replaceHome").and_then(Value::as_bool).unwrap_or(false),
            ear_of,
            station: picked.map(str::to_string),
        };
        Ok(created(moves.start(request, caller.actor())?))
    }

    pub async fn move_job(
        Uses(moves): Uses<Arc<crate::placement::moves::MovesService>>,
        caller: Caller,
        axum::extract::Path(id): axum::extract::Path<String>,
    ) -> ApiResult<MoveJob> {
        caller.permitted(STATION_VIEW)?;
        Ok(ok(moves.job(&id)?))
    }

    pub async fn auto_update(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        caller: Caller,
        Query(pick): Query<Pick>,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(SYSTEM_UPDATE)?;
        let on = body
            .get("on")
            .and_then(Value::as_bool)
            .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::on_true_or)))?;
        chosen(&station_gateway, &pick)?.set_auto_update(on, caller.actor())?;
        Ok(created(json!({ "on": on })))
    }

    /// «Обновить колонку»: `{version}` — what the station's own panel saw offered, when it asks through this computer.
    pub async fn update_station(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        caller: Caller,
        Query(pick): Query<Pick>,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(SYSTEM_UPDATE)?;
        let wanted = body.get("version").and_then(Value::as_str).map(str::trim).filter(|version| !version.is_empty());
        let started = chosen(&station_gateway, &pick)?.start_update(wanted, caller.actor()).await?;
        Ok(created(json!({ "updating": true, "way": started.way, "version": started.version })))
    }

    fn station_address(
        station_gateway: &Arc<crate::placement::watch::StationGateways>,
        pick: &Pick,
    ) -> Result<String, ApiError> {
        chosen(station_gateway, pick)?
            .record()
            .map(|record| record.address)
            .ok_or_else(|| ApiError::conflict(crate::tr!(placement::hub_is_not)))
    }

    /// «Что случилось»: the station's own account, over SSH.
    pub async fn inspect(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        Uses(moves): Uses<Arc<crate::placement::moves::MovesService>>,
        caller: Caller,
        Query(pick): Query<Pick>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let address = station_address(&station_gateway, &pick)?;
        Ok(created(moves.inspect(&address).await.map_err(ApiError::unavailable)?))
    }

    /// The station's voice from the computer's panel: back to its own gateway, or to Yandex — the station's gateway
    /// does it, asked with the pair's key.
    pub async fn station_voice(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        caller: Caller,
        Query(pick): Query<Pick>,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let path = match body.get("to").and_then(Value::as_str) {
            Some("local") => "/api/v1/placement/point-local",
            Some("yandex") => "/api/v1/placement/give-back",
            _ => return Err(ApiError::bad_request(crate::tr!(placement::to_local_or))),
        };
        let client = chosen(&station_gateway, &pick)?
            .client()
            .ok_or_else(|| ApiError::conflict(crate::tr!(placement::hub_is_not)))?;
        let answer = client.post(path, json!({})).await.map_err(ApiError::unavailable)?;
        Ok(created(answer))
    }

    /// A gateway put on the station by hand (yse, `duowave station install`): the computer links to it with its
    /// address and the pair's key, without SSH — it then watches it, keeps its settings' copies, updates it.
    pub async fn link(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        Uses(link_service): Uses<Arc<crate::helpers::link_serve::LinkServer>>,
        caller: Caller,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let address = body
            .get("address")
            .and_then(Value::as_str)
            .and_then(plain_address)
            .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::address_speaker_s)))?;
        let port =
            body.get("port").and_then(Value::as_u64).filter(|port| (1..=65535).contains(port)).unwrap_or(8790) as u16;
        let key = body.get("key").and_then(Value::as_str).map(str::trim).unwrap_or("");
        if key.len() < 16 {
            return Err(ApiError::bad_request(crate::tr!(placement::key_pair_key)));
        }
        link_service.door.open().await;
        let view = station_gateway.link(&address, port, key, caller.actor()).await.map_err(ApiError::conflict)?;
        Ok(created(serde_json::to_value(view)?))
    }

    /// First run with a gateway already on the station: the computer signs in to the station's panel with the admin's
    /// password, takes the pair's key (`POST /api/v1/placement/pair` there) and links — no SSH, no key copied by hand.
    /// The password goes to the station only and is not kept.
    pub async fn pair_station(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        Uses(link_service): Uses<Arc<crate::helpers::link_serve::LinkServer>>,
        caller: Caller,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let address = body
            .get("address")
            .and_then(Value::as_str)
            .and_then(plain_address)
            .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::address_speaker_s)))?;
        let port =
            body.get("port").and_then(Value::as_u64).filter(|port| (1..=65535).contains(port)).unwrap_or(8790) as u16;
        let key = take_pair_key(&address, port, &body).await?;
        link_service.door.open().await;
        let view = station_gateway.link(&address, port, &key, caller.actor()).await.map_err(ApiError::conflict)?;
        Ok(created(serde_json::to_value(view)?))
    }

    /// «Связать заново» (issue #11): a station this computer has on the station refuses its pair key — it was installed
    /// again with its data gone, or its key was changed by hand. As at the first link, the computer signs in to the
    /// station's panel with its admin's password and takes the key; it goes in place of the old one, the station's
    /// record as it is. The password goes to the station only and is not kept.
    pub async fn relink_station(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        caller: Caller,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let station = body.get("station").and_then(Value::as_str).unwrap_or("");
        let watch = station_gateway
            .find(station)
            .ok_or_else(|| ApiError::not_found(crate::tr!(placement::this_computer_has)))?;
        let record = watch.on_station().ok_or_else(|| ApiError::conflict(crate::tr!(placement::hub_is_not)))?;
        let key = take_pair_key(&record.address, record.port, &body).await?;
        let view = watch.relink(&key).await.map_err(ApiError::conflict)?;
        Ok(ok(serde_json::to_value(view)?))
    }

    /// The pair's key from the station's own panel: signed in there with its admin's password (`password`, and `name`
    /// when the panel has several people), then `POST /api/v1/placement/pair`.
    async fn take_pair_key(address: &str, port: u16, body: &Value) -> Result<String, ApiError> {
        let password = body.get("password").and_then(Value::as_str).unwrap_or("");
        if password.is_empty() {
            return Err(ApiError::bad_request(crate::tr!(placement::password_speaker_panel)));
        }
        let name = body.get("name").and_then(Value::as_str).map(str::trim).filter(|name| !name.is_empty());
        let base = format!("http://{address}:{port}");
        let client = crate::utils::http::client();
        let login = client
            .post(format!("{base}/api/v1/auth/login"))
            .json(&json!({ "name": name, "password": password }))
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await
            .map_err(|_| ApiError::unavailable(crate::tr!(placement::duowave_on_speaker_does)))?;
        let status = login.status();
        let answer: Value = login.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let said = answer
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| crate::tr!(placement::password_did_not));
            return Err(ApiError::conflict(crate::tr!(placement::speaker_s_panel, said = said)));
        }
        let token = answer
            .pointer("/message/token")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError::conflict(crate::tr!(placement::speaker_s_panel_answered)))?;
        let paired = client
            .post(format!("{base}/api/v1/placement/pair"))
            .bearer_auth(token)
            .json(&json!({}))
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await
            .map_err(|_| ApiError::unavailable(crate::tr!(placement::duowave_on_speaker_does)))?;
        let ok_pair = paired.status().is_success();
        let answer: Value = paired.json().await.unwrap_or(Value::Null);
        let Some(key) = answer.pointer("/message/key").and_then(Value::as_str).filter(|_| ok_pair) else {
            let said = answer
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| crate::tr!(placement::duowave_on_speaker_is_older));
            return Err(ApiError::conflict(crate::tr!(placement::speaker_did_not_give, said = said)));
        };
        Ok(key.to_string())
    }

    /// «Не давать компьютеру спать» of the desktop app, from the helper's panel (docs/plans/desk.md, stage 4): the
    /// app's own setting beside the gateway's data (desktop.json, `keepAwake`, on unless switched off); the app reads
    /// it again every few seconds and holds the computer awake or lets it sleep.
    fn desktop_json(config: &Arc<Config>) -> Result<std::path::PathBuf, ApiError> {
        if config.placement.managed_by.as_deref() != Some("desktop") {
            return Err(ApiError::conflict(crate::tr!(placement::this_is_setting)));
        }
        config
            .data_dir
            .as_ref()
            .map(|dir| dir.join("desktop.json"))
            .ok_or_else(|| ApiError::conflict(crate::tr!(placement::no_data_folder)))
    }

    fn read_desktop(path: &std::path::Path) -> Value {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    }

    pub async fn awake(Uses(config): Uses<Arc<Config>>, caller: Caller) -> ApiResult<Value> {
        caller.permitted(STATION_VIEW)?;
        let Ok(path) = desktop_json(&config) else { return Ok(ok(json!({ "managed": false }))) };
        let on = read_desktop(&path).get("keepAwake").and_then(Value::as_bool).unwrap_or(true);
        Ok(ok(json!({ "managed": true, "keepAwake": on })))
    }

    pub async fn set_awake(
        Uses(config): Uses<Arc<Config>>,
        caller: Caller,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(SETTINGS_EDIT)?;
        let on = body
            .get("on")
            .and_then(Value::as_bool)
            .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::on_true_or)))?;
        let path = desktop_json(&config)?;
        let mut settings = read_desktop(&path);
        settings["keepAwake"] = Value::Bool(on);
        std::fs::write(&path, format!("{}\n", serde_json::to_string_pretty(&settings).unwrap_or_default()))
            .map_err(|error| ApiError::unavailable(crate::tr!(placement::setting_was_not, error = error)))?;
        Ok(ok(json!({ "managed": true, "keepAwake": on })))
    }

    /// «Запускать при входе» of the desktop app (docs/plans/one-interface.md, stage 10): its login item through the
    /// port the app gives (placement/login.rs), read now — the tray may have switched it. Seen and changed with the
    /// same rights as «Не давать компьютеру засыпать».
    pub async fn autostart(caller: Caller) -> ApiResult<crate::placement::login::AutostartView> {
        caller.permitted(STATION_VIEW)?;
        let port = crate::placement::login::port();
        let view = tokio::task::spawn_blocking(move || crate::placement::login::read(port.as_deref()))
            .await
            .map_err(|error| ApiError::internal(error.to_string()))?;
        Ok(ok(view))
    }

    pub async fn set_autostart(
        caller: Caller,
        Body(body): Body<Value>,
    ) -> ApiResult<crate::placement::login::AutostartView> {
        use crate::placement::login::NotSwitched;
        caller.permitted(SETTINGS_EDIT)?;
        let on = body
            .get("on")
            .and_then(Value::as_bool)
            .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::on_true_or)))?;
        let port = crate::placement::login::port();
        let switched = tokio::task::spawn_blocking(move || crate::placement::login::switch(port.as_deref(), on))
            .await
            .map_err(|error| ApiError::internal(error.to_string()))?;
        match switched {
            Ok(view) => Ok(ok(view)),
            Err(NotSwitched::NoApp) => Err(ApiError::conflict(crate::tr!(placement::this_is_setting))),
            Err(NotSwitched::Refused(error)) => {
                Err(ApiError::unavailable(crate::tr!(placement::start_at_login, error = error)))
            }
        }
    }

    /// Is a DuoWave gateway on this station already? Its /health answers in our shape: the first run on a computer
    /// offers to help it rather than take its place.
    pub async fn probe(
        caller: Caller,
        Query(query): Query<std::collections::HashMap<String, String>>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let address = query
            .get("address")
            .and_then(|address| plain_address(address))
            .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::address_speaker_s)))?;
        let port = query.get("port").and_then(|port| port.parse::<u16>().ok()).unwrap_or(8790);
        let mut asked = crate::utils::http::client()
            .get(format!("http://{address}:{port}/health"))
            .timeout(std::time::Duration::from_secs(3));
        // The hub's own name comes in the reader's language.
        if let Some(language) = crate::locale::text::language_now() {
            asked = asked.header(axum::http::header::ACCEPT_LANGUAGE, language);
        }
        let answer = asked.send().await;
        let Ok(answer) = answer else { return Ok(ok(json!({ "gateway": false }))) };
        let health: Value = answer.json().await.unwrap_or(Value::Null);
        let (gateway, version) = recognise(&health);
        // A centre or an ear (stage 6): an ear's centre is the home to offer, not the ear.
        let status = health.get("message").filter(|message| message.is_object()).unwrap_or(&health);
        let ear_of = status.pointer("/placement/earOf").filter(|ear| !ear.is_null()).cloned();
        let home = status.get("home").cloned();
        let hub = hub_of(&health);
        Ok(ok(json!({
            "gateway": gateway,
            // Its own id: the panel knows by it a speaker that is in the home already, its hub above all.
            "id": status.pointer("/gateway/id").and_then(Value::as_str),
            "kind": hub.as_ref().map(|hub| hub.0),
            "name": hub.and_then(|hub| hub.1),
            "version": version,
            "port": port,
            "earOf": ear_of,
            "home": home,
        })))
    }

    /// What a DuoWave at an address is, `speaker` or `computer` (a server too), and what people call it; none — it is
    /// no DuoWave. A person who typed an address joins a home whose hub is named as it is (finding 66 of the hand
    /// checks of 28.12: a hub on a speaker was called a computer by its address).
    pub fn hub_of(health: &Value) -> Option<(&'static str, Option<String>)> {
        let status = health.get("message").filter(|message| message.is_object()).unwrap_or(health);
        let (gateway, version) = recognise(health);
        version?;
        let name = ["/placement/name", "/gateway/name"]
            .iter()
            .filter_map(|at| status.pointer(at).and_then(Value::as_str))
            .map(str::trim)
            .find(|name| !name.is_empty());
        Some((if gateway { "speaker" } else { "computer" }, name.map(str::to_string)))
    }

    /// A /health answer: a DuoWave gateway that is not a computer's, and its version. The answer comes in the API's
    /// envelope ({code, message}); a gateway from before the envelope answered bare.
    pub fn recognise(health: &Value) -> (bool, Option<&str>) {
        let status = health.get("message").filter(|message| message.is_object()).unwrap_or(health);
        let role = status.pointer("/placement/role").and_then(Value::as_str);
        let version = status.pointer("/build/version").and_then(Value::as_str);
        (version.is_some() && role != Some("pc"), version)
    }

    /// «ПК помогает колонке»: on — the station leans on this computer (a key made here first, if it has none of
    /// ours); off — it works alone, the address and the key kept.
    pub async fn helper(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        Uses(access): Uses<Arc<AccessService>>,
        caller: Caller,
        Query(pick): Query<Pick>,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let station = chosen(&station_gateway, &pick)?;
        // «Что даю колонке»: слух, голос, модель и сообщения по отдельности — без переключения самой помощи.
        if let Some(without) = body.get("without").and_then(Value::as_array) {
            let without: Vec<String> = without.iter().filter_map(Value::as_str).map(str::to_string).collect();
            station.set_helper_parts(without, caller.actor()).await.map_err(ApiError::unavailable)?;
            if body.get("on").is_none() {
                return Ok(created(serde_json::to_value(station.view())?));
            }
        }
        let on = body
            .get("on")
            .and_then(Value::as_bool)
            .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::on_true_or)))?;
        switch_helper(&access, &station, on, caller.actor()).await?;
        Ok(created(serde_json::to_value(station.view())?))
    }

    /// «ПК помогает колонке» on or off: on — a key made here first, if the station has none of ours.
    async fn switch_helper(
        access: &AccessService,
        station: &super::super::watch::StationGateway,
        on: bool,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<(), ApiError> {
        let key = if on && station.needs_home_key() {
            let created = access.keys.create(
                &serde_json::Map::from_iter([
                    ("name".into(), json!("Колонка: домашний сервер")),
                    ("grants".into(), json!(["home.models"])),
                ]),
                actor.clone(),
            )?;
            Some((created.secret, created.key.id))
        } else {
            None
        };
        station.set_helper(on, key, actor).await.map_err(ApiError::unavailable)
    }

    // ─── Into the home by a code (docs/plans/home-setup-flow.md, stages 2 and 3) ───

    /// A call to the home's centre for a request into it: its answer's `message`, or its refusal in its own words and
    /// status.
    async fn to_centre(method: reqwest::Method, url: &str, body: Option<Value>) -> Result<Value, ApiError> {
        let mut request = crate::utils::http::client().request(method, url).timeout(std::time::Duration::from_secs(15));
        if let Some(body) = body {
            request = request.json(&body);
        }
        let answer = request.send().await.map_err(|_| ApiError::unavailable(crate::tr!(placement::home_s_hub_does)))?;
        let status = answer.status();
        let value: Value = answer.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(value.get("message").cloned().unwrap_or(value));
        }
        let said = value.get("message").and_then(Value::as_str).map(str::to_string);
        Err(ApiError::new(
            status,
            said.unwrap_or_else(|| crate::tr!(placement::home_s_hub_refused, status = status.as_u16())),
        ))
    }

    /// The hub's address as a person types it (docs/plans/self-host.md, stage 1): an IPv4, an IPv6, or a name — a
    /// private network's (MagicDNS, NetBird's) or the home network's. None for anything else.
    pub fn hub_host(text: &str) -> Option<String> {
        let text = text.trim();
        if let Some(plain) = plain_address(text) {
            return Some(plain);
        }
        let bare = text.trim_start_matches('[').trim_end_matches(']');
        if let Ok(std::net::IpAddr::V6(v6)) = bare.parse::<std::net::IpAddr>() {
            return Some(v6.to_string());
        }
        let name = text.trim_end_matches('.').to_ascii_lowercase();
        let label = |label: &str| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        };
        // A name of digits and dots alone is a mistyped IPv4, not a name.
        let named = name.bytes().any(|byte| byte.is_ascii_alphabetic());
        (named && name.len() <= 253 && name.split('.').all(label)).then_some(name)
    }

    /// `http://<host>:<port>`, an IPv6 in brackets.
    pub fn hub_base(host: &str, port: u16) -> String {
        if host.contains(':') {
            format!("http://[{host}]:{port}")
        } else {
            format!("http://{host}:{port}")
        }
    }

    /// This computer's address toward the hub, as its system routes there: the adapter a packet to the hub leaves by —
    /// the home network's, or a private network's (Tailscale, NetBird, WireGuard). Nothing is sent: a UDP socket only
    /// picks its route. None when the hub is this computer itself, or its name does not resolve.
    async fn address_toward(host: &str, port: u16) -> Option<String> {
        let target = tokio::net::lookup_host((host, port)).await.ok()?.next()?;
        let socket = std::net::UdpSocket::bind(if target.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).ok()?;
        socket.connect(target).ok()?;
        let local = socket.local_addr().ok()?.ip();
        (!local.is_loopback() && !local.is_unspecified()).then(|| local.to_string())
    }

    /// The host of this computer's address in the centre's network, as `pick_home` names it with this gateway's port
    /// (`192.168.1.104:7780`): the link listens on its own port (the two-computer check 22.11 offered
    /// `https://192.168.1.104:7780:7781`, which the centre refused).
    pub fn link_host(best: &str) -> &str {
        // An IPv6 has colons of its own and no port here.
        if best.parse::<std::net::Ipv6Addr>().is_ok() {
            return best;
        }
        best.rsplit_once(':').filter(|(_, port)| port.parse::<u16>().is_ok()).map_or(best, |(host, _)| host)
    }

    /// What answers at that address: `pc` (a computer's or a server's gateway), `station`, or nothing known.
    async fn centre_role(address: &str, port: u16) -> Option<String> {
        let answer = crate::utils::http::client()
            .get(format!("{}/health", hub_base(address, port)))
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await
            .ok()?;
        let health: Value = answer.json().await.ok()?;
        let status = health.get("message").filter(|message| message.is_object()).unwrap_or(&health);
        status.pointer("/placement/role").and_then(Value::as_str).map(str::to_string)
    }

    /// The pair's key a centre gave: the station is linked as today's `pair-station` links it, and this computer
    /// helps it at once — «Что даёт этот компьютер» comes next in the panel, no switch to find.
    async fn joined(
        station_gateway: &Arc<crate::placement::watch::StationGateways>,
        events: &crate::core::events::EventBus,
        access: &AccessService,
        outgoing: &crate::home::join::Outgoing,
        grant: &Value,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<Value, ApiError> {
        // A computer centre paired with this computer over the link (its own connection key): nothing to link here —
        // the centre dials this computer, and it helps that home from now on («Помогаю»).
        if grant.get("helper").is_some() && grant.get("key").is_none() {
            return Ok(json!({ "joined": true, "helper": true, "address": outgoing.address, "port": outgoing.port }));
        }
        let key = grant
            .get("key")
            .and_then(Value::as_str)
            .filter(|key| key.len() >= 16)
            .ok_or_else(|| ApiError::conflict(crate::tr!(placement::home_s_hub_let)))?;
        if outgoing.kind == crate::home::join::JoinKind::Ear {
            return joined_as_ear(station_gateway, events, outgoing, key, actor).await;
        }
        let view = station_gateway
            .link(&outgoing.address, outgoing.port, key, actor.clone())
            .await
            .map_err(ApiError::conflict)?;
        // By the key the link gave it: two stations may share an address (a test's sockets), never a key.
        let station = station_gateway
            .find(&view.key)
            .ok_or_else(|| ApiError::conflict(crate::tr!(placement::speaker_linked_but)))?;
        // Helping on at once (stage 3): a failure leaves the link — the switch is in «Что даёт этот компьютер».
        let helping = switch_helper(access, &station, true, actor).await;
        if let Err(error) = &helping {
            tracing::warn!(target: "placement", "pair-code: linked, helping not switched on: {}", error.message);
        }
        let mut answer = serde_json::to_value(view)?;
        answer["joined"] = json!(true);
        answer["helping"] = json!(helping.is_ok());
        Ok(answer)
    }

    /// A station with DuoWave of its own let this computer in (stage 5): it is linked with its pair key and becomes the
    /// centre's ear — the centre found before the link, so the new record is never taken for it. Its settings,
    /// people and characters give way to the home's copy; its memory is merged (src/home/copy.rs).
    async fn joined_as_ear(
        station_gateway: &Arc<crate::placement::watch::StationGateways>,
        events: &crate::core::events::EventBus,
        outgoing: &crate::home::join::Outgoing,
        key: &str,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<Value, ApiError> {
        let (address, port, centre_key, name) = crate::home::ear::centre_for_ear(station_gateway)?;
        if address == outgoing.address && port == outgoing.port {
            return Err(ApiError::conflict(crate::tr!(placement::this_is_home)));
        }
        let view =
            station_gateway.link(&outgoing.address, outgoing.port, key, actor).await.map_err(ApiError::conflict)?;
        let client = station_gateway
            .find(&view.key)
            .and_then(|station| station.client())
            .ok_or_else(|| ApiError::conflict(crate::tr!(placement::speaker_linked_but)))?;
        client
            .put("/api/v1/home/ear", json!({ "address": address, "port": port, "key": centre_key, "name": name }))
            .await
            .map_err(ApiError::unavailable)?;
        events.emit(crate::core::events::GatewayEvent::HomeDevicesChanged { reason: "join".into() });
        let mut answer = serde_json::to_value(view)?;
        answer["joined"] = json!(true);
        answer["ear"] = json!(true);
        Ok(answer)
    }

    /// «Дом уже есть»: this computer asks the home's centre in as its Turbo (`POST /api/v1/home/join` there); the
    /// centre tells a code. `{address, port?}` → `{id, expiresAt, tries, told}`.
    pub async fn pair_code(
        Uses(station_connect): Uses<Arc<crate::stations::connect::station_connect::StationConnectService>>,
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        Uses(identity): Uses<Arc<Identity>>,
        Uses(link_service): Uses<Arc<crate::helpers::link_serve::LinkServer>>,
        Uses(joins): Uses<Arc<Joins>>,
        caller: Caller,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        // A station by its IPv4 on the home network; a hub on a computer or a server by any address, a private
        // network's too: an IPv6, or a name (docs/plans/self-host.md, stage 1).
        let typed = body.get("address").and_then(Value::as_str).unwrap_or_default();
        let address = hub_host(typed).ok_or_else(|| ApiError::bad_request(crate::tr!(placement::address_hub_s)))?;
        let port =
            body.get("port").and_then(Value::as_u64).filter(|port| (1..=65535).contains(port)).unwrap_or(8790) as u16;
        // «Ещё колонка» (stage 5): this computer, the home's Turbo, takes a station with DuoWave of its own in as the
        // centre's ear — that station says the code, and it asks in the home's name.
        let kind = match body.get("kind").and_then(Value::as_str) {
            Some("ear") => crate::home::join::JoinKind::Ear,
            _ => crate::home::join::JoinKind::Turbo,
        };
        let role = match kind {
            crate::home::join::JoinKind::Turbo => centre_role(&address, port).await,
            crate::home::join::JoinKind::Ear => None,
        };
        // A station is linked by its IPv4 alone.
        if role.as_deref() != Some("pc") && plain_address(&address).is_none() {
            return Err(ApiError::bad_request(crate::tr!(placement::address_speaker_s)));
        }
        // This computer's address as the hub reaches it: for a station, the home network's that matches it, with this
        // gateway's port, as always; for a hub on a computer or a server, the route the system takes there — a private
        // network's when the hub is in one —, else the same as for a station.
        let addresses = station_connect.home_addresses(
            &crate::stations::connect::station_connect::host_interfaces(),
            crate::stations::connect::station_connect::in_container(),
        );
        let matching = crate::placement::watch::pick_home(&addresses, &address);
        let mine = match role.as_deref() {
            Some("pc") => address_toward(&address, port).await.or(matching),
            _ => matching,
        };
        let name = match kind {
            crate::home::join::JoinKind::Ear => {
                let (_, _, _, centre) = crate::home::ear::centre_for_ear(&station_gateway)?;
                centre.unwrap_or_else(|| identity.home_name())
            }
            crate::home::join::JoinKind::Turbo => identity.as_helper().name,
        };
        // A centre on a computer or a server (stage 6 finds those): it pairs with this computer's own connection key
        // over the link, as «Подключить Турбо» with that key does — offered with the request, armed for its minutes.
        let link = if kind == crate::home::join::JoinKind::Turbo && role.as_deref() == Some("pc") {
            let link_port = link_service
                .port()
                .filter(|_| link_service.helps())
                .ok_or_else(|| ApiError::conflict(crate::tr!(placement::this_computer_doesn)))?;
            let host = mine
                .as_deref()
                .map(link_host)
                .ok_or_else(|| ApiError::conflict(crate::tr!(placement::couldn_t_find)))?;
            let url = if host.contains(':') {
                format!("https://[{host}]:{link_port}")
            } else {
                format!("https://{host}:{link_port}")
            };
            let key = link_service.connection_key(true);
            // A window only (docs/plans/self-host.md, stage 1): the panel asks it for a hub typed by its address, a
            // server's. The pairing that proves this key gives that hub nothing of this computer.
            if body.get("window").and_then(Value::as_bool) == Some(true) {
                link_service.window_only(&key);
            } else {
                // Asked into the home with a code: its hub is the one this computer joined, and may move here.
                link_service.joining(&key);
            }
            Some(json!({ "url": url, "key": key.shown() }))
        } else {
            None
        };
        // The hub comes to this computer: over the link before the code is typed, for its models after it. A gateway
        // that listens on this computer alone (no password yet) lets it in from here on.
        link_service.door.open().await;
        let asked = to_centre(
            reqwest::Method::POST,
            &format!("{}/api/v1/home/join", hub_base(&address, port)),
            Some(json!({ "kind": kind.as_str(), "name": name, "address": mine, "link": link })),
        )
        .await
        .map_err(|error| match error.status.as_u16() {
            // The hub takes a join only from home: this computer's network is not one of its «Сети дома».
            403 if plain_address(&address).is_none() || role.as_deref() == Some("pc") => {
                ApiError::forbidden(crate::tr!(placement::hub_does_not))
            }
            // A centre from before the codes: the panel offers the password of its panel instead.
            404 | 405 => ApiError::conflict(crate::tr!(placement::duowave_on_speaker_is_older_and)),
            _ => error,
        })?;
        let id = asked.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        let token = asked.get("token").and_then(Value::as_str).unwrap_or_default().to_string();
        if id.is_empty() || token.is_empty() {
            return Err(ApiError::conflict(crate::tr!(placement::home_s_hub_answered)));
        }
        let expires_ms = asked
            .get("expiresAt")
            .and_then(Value::as_str)
            .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
            .map(|at| at.timestamp_millis().max(0) as u64)
            .unwrap_or_else(|| crate::utils::time::now_ms() + crate::home::join::CODE_MS);
        let outgoing = crate::home::join::Outgoing { address: address.clone(), port, token, expires_ms, kind };
        joins.keep_outgoing(&id, outgoing, crate::utils::time::now_ms());
        tracing::info!(target: "placement", "pair-code: asked {address}:{port} ({})", kind.as_str());
        Ok(created(json!({
            "id": id,
            "address": address,
            "port": port,
            "expiresAt": asked.get("expiresAt"),
            "tries": asked.get("tries"),
            "told": asked.get("told"),
        })))
    }

    fn outgoing_of(joins: &Arc<Joins>, id: &str) -> Result<crate::home::join::Outgoing, ApiError> {
        joins.outgoing(id).ok_or_else(|| ApiError::not_found(crate::tr!(placement::there_is_no_such_request_ask)))
    }

    /// The code the household heard: `{code}` → the centre's answer; the right one links and helps.
    pub async fn pair_code_enter(
        Uses(joins): Uses<Arc<Joins>>,
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        Uses(events): Uses<crate::core::events::EventBus>,
        Uses(access): Uses<Arc<AccessService>>,
        caller: Caller,
        axum::extract::Path(id): axum::extract::Path<String>,
        Body(body): Body<Value>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let outgoing = outgoing_of(&joins, &id)?;
        let code = body.get("code").and_then(Value::as_str).unwrap_or_default();
        let answer = to_centre(
            reqwest::Method::POST,
            &format!("{}/api/v1/home/join/{id}/code", hub_base(&outgoing.address, outgoing.port)),
            Some(json!({ "token": outgoing.token, "code": code })),
        )
        .await?;
        let grant = answer.get("grant").cloned().unwrap_or(Value::Null);
        let view = joined(&station_gateway, &events, &access, &outgoing, &grant, caller.actor()).await?;
        joins.forget_outgoing(&id);
        Ok(created(view))
    }

    /// The asker's look while it waits for «Разрешить» in the home's panel: `{status, why?}`, and — once allowed —
    /// the station linked and helped, `joined`.
    pub async fn pair_code_look(
        Uses(joins): Uses<Arc<Joins>>,
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        Uses(events): Uses<crate::core::events::EventBus>,
        Uses(access): Uses<Arc<AccessService>>,
        caller: Caller,
        axum::extract::Path(id): axum::extract::Path<String>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let outgoing = outgoing_of(&joins, &id)?;
        let mut look = to_centre(
            reqwest::Method::GET,
            &format!("{}/api/v1/home/join/{id}?token={}", hub_base(&outgoing.address, outgoing.port), outgoing.token),
            None,
        )
        .await?;
        if let Some(grant) = look.get("grant").cloned() {
            let view = joined(&station_gateway, &events, &access, &outgoing, &grant, caller.actor()).await?;
            joins.forget_outgoing(&id);
            look["station"] = view;
            look["joined"] = json!(true);
        }
        if let Some(object) = look.as_object_mut() {
            object.remove("grant");
        }
        Ok(ok(look))
    }

    /// «Сказать ещё раз».
    pub async fn pair_code_say(
        Uses(joins): Uses<Arc<Joins>>,
        caller: Caller,
        axum::extract::Path(id): axum::extract::Path<String>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let outgoing = outgoing_of(&joins, &id)?;
        let answer = to_centre(
            reqwest::Method::POST,
            &format!("{}/api/v1/home/join/{id}/say", hub_base(&outgoing.address, outgoing.port)),
            Some(json!({ "token": outgoing.token })),
        )
        .await?;
        Ok(created(answer))
    }

    /// «Попробовать снова» after the safety net.
    pub async fn retry(
        Uses(station_gateway): Uses<Arc<crate::placement::watch::StationGateways>>,
        Uses(moves): Uses<Arc<crate::placement::moves::MovesService>>,
        caller: Caller,
        Query(pick): Query<Pick>,
    ) -> ApiResult<Value> {
        caller.permitted(STATIONS_MANAGE)?;
        let address = station_address(&station_gateway, &pick)?;
        moves.retry(&address).await.map_err(ApiError::unavailable)?;
        Ok(created(json!({ "retried": true })))
    }
}

#[cfg(test)]
mod tests {
    use super::pc::{hub_base, hub_host, link_host};

    #[test]
    fn a_hub_is_typed_as_an_ipv4_an_ipv6_or_a_name() {
        assert_eq!(hub_host(" 192.168.1.20 ").as_deref(), Some("192.168.1.20"));
        assert_eq!(hub_host("100.101.102.103").as_deref(), Some("100.101.102.103"));
        assert_eq!(hub_host("[fd7a:115c:a1e0::1]").as_deref(), Some("fd7a:115c:a1e0::1"));
        assert_eq!(hub_host("Hub.Tail1234.ts.net.").as_deref(), Some("hub.tail1234.ts.net"));
        assert_eq!(hub_host("duowave").as_deref(), Some("duowave"));
        assert_eq!(hub_host("192.168.1"), None, "a mistyped IPv4 is no name");
        assert_eq!(hub_host("hub:7780"), None, "the port goes apart");
        assert_eq!(hub_host("http://hub"), None);
        assert_eq!(hub_host("-hub"), None);
        assert_eq!(hub_host(""), None);
    }

    #[test]
    fn an_ipv6_goes_in_brackets_and_keeps_its_colons() {
        assert_eq!(hub_base("100.101.102.103", 7780), "http://100.101.102.103:7780");
        assert_eq!(hub_base("fd7a::1", 7780), "http://[fd7a::1]:7780");
        assert_eq!(link_host("192.168.1.104:7780"), "192.168.1.104");
        assert_eq!(link_host("100.101.102.103"), "100.101.102.103");
        assert_eq!(link_host("fd7a:115c:a1e0::1"), "fd7a:115c:a1e0::1");
    }
}
