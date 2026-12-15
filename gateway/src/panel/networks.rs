//! «Сети дома» in the panel's «Доступ» (docs/plans/self-host.md, decision 6): the networks whose devices count as
//! home besides `.env`'s (HOME_NETWORKS, DEBUG_API_ALLOW), and where this hub may be reached. The hub is tied to no
//! private network: Tailscale, Headscale, NetBird, ZeroTier, WireGuard and a VPN on the router all work, because the
//! hub looks at addresses, not at products. The list is this computer's own (`transfer::LOCAL_SETTINGS`).

use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::app::App;
use crate::core::identity::permissions::SETTINGS_EDIT;
use crate::operations::networks::{exposed, invalid_networks, reaches, too_wide};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Zone};
use crate::settings::definitions::HOME_NETWORKS;

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/access/home-networks", get(read).put(change))
}

/// What «Сети дома» shows: `.env`'s networks, the added ones, where the hub may be reached and how it listens.
fn view(app: &App) -> Value {
    let all = app.home_networks.all();
    let bind = app.config.app.bind_address;
    let reaches = reaches(&crate::computer::own_networks(), &all);
    // Facing the internet only when the hub listens on every address.
    let exposed = if bind.is_none() { exposed(&reaches) } else { Vec::new() };
    json!({
        "base": app.home_networks.base(),
        "added": *app.home_networks.added(),
        "reaches": reaches,
        "exposed": exposed,
        // Every address unless BIND_ADDRESS names one: then the hub answers only there.
        "listens": bind.map(|address| address.to_string()),
        // In a container the adapters are the container's: a published port may still face the internet.
        "container": crate::computer::in_container(),
        "remote": app.config.gateway.panel_remote,
    })
}

async fn read(State(app): State<Arc<App>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(SETTINGS_EDIT)?;
    Ok(ok(view(&app)))
}

#[derive(Deserialize)]
struct Change {
    added: Vec<String>,
}

/// The admin's list, whole. Only from home: who counts as home is never widened from outside.
async fn change(State(app): State<Arc<App>>, caller: Caller, Body(change): Body<Change>) -> ApiResult<Value> {
    caller.zone_at_least(Zone::Home)?;
    caller.permitted(SETTINGS_EDIT)?;
    let added: Vec<String> =
        change.added.iter().map(|network| network.trim().to_string()).filter(|network| !network.is_empty()).collect();
    let typos = invalid_networks(&added);
    if !typos.is_empty() {
        return Err(ApiError::bad_request(crate::tr!(
            "Это не сеть: {networks}. Пишите так: 100.64.0.0/10.",
            networks = typos.join(", ")
        )));
    }
    let wide: Vec<String> = added.iter().filter(|network| too_wide(network)).cloned().collect();
    if !wide.is_empty() {
        return Err(ApiError::bad_request(crate::tr!(
            "Слишком широкая сеть: {networks}. Это часть интернета, а не своя сеть.",
            networks = wide.join(", ")
        )));
    }
    let mut kept: Vec<String> = Vec::new();
    for network in added {
        if !kept.contains(&network) {
            kept.push(network);
        }
    }
    if kept.is_empty() {
        app.settings.forget(&HOME_NETWORKS)?;
        app.events.emit(crate::core::events::GatewayEvent::SettingsChanged {
            key: HOME_NETWORKS.key.to_string(),
            user_id: None,
            actor: caller.actor(),
        });
    } else {
        app.settings.set(&HOME_NETWORKS, &kept, caller.actor())?;
    }
    app.home_networks.set_added(&kept);
    Ok(ok(view(&app)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Env};
    use crate::core::identity::principal::user_principal;
    use crate::core::identity::Role;
    use crate::operations::networks::in_networks;
    use axum::http::StatusCode;

    #[tokio::test]
    async fn the_admin_adds_a_private_network_from_home_only_and_never_the_internet() {
        let dir = tempfile::tempdir().unwrap();
        let text = |sub: &str| dir.path().join(sub).to_string_lossy().into_owned();
        let env = Env::from_pairs([
            ("STATE_DIR", String::new()),
            ("PACKAGES_DIR", text("packages")),
            ("DATA_DIR", text("data")),
            ("VOICE_LAB_DIR", text("voice-lab")),
            ("TTS_MODELS_DIR", text("voices")),
        ]);
        let app = App::build(Config::for_tests(&env)).unwrap();
        let admin = || Caller::local(app.clone(), Some(user_principal("u1", "Аня", Role::Admin, None)));
        let member = || Caller::local(app.clone(), Some(user_principal("u2", "Боря", Role::Member, None)));
        let put = |caller: Caller, added: &[&str]| {
            change(State(app.clone()), caller, Body(Change { added: added.iter().map(|n| n.to_string()).collect() }))
        };
        let refused = |answer: ApiResult<Value>| answer.err().map(|error| error.status);
        let tailnet = "100.101.102.103";
        assert!(!in_networks(tailnet, &app.home_networks.all()), "not home by default");

        let shown = put(admin(), &[" 100.64.0.0/10 ", "100.64.0.0/10"]).await.unwrap().1;
        assert_eq!(shown["added"], json!(["100.64.0.0/10"]));
        assert!(in_networks(tailnet, &app.home_networks.all()), "home at once, without a restart");
        assert_eq!(app.settings.get(&HOME_NETWORKS, None), Some(vec!["100.64.0.0/10".to_string()]));
        assert_eq!(read(State(app.clone()), admin()).await.unwrap().1["base"], json!(["private"]));

        assert_eq!(refused(put(admin(), &["100.64.0.0/40"]).await), Some(StatusCode::BAD_REQUEST));
        assert_eq!(refused(put(admin(), &["0.0.0.0/0"]).await), Some(StatusCode::BAD_REQUEST));
        assert_eq!(*app.home_networks.added(), vec!["100.64.0.0/10".to_string()], "a refused change changes nothing");

        let mut outside = admin();
        outside.zone = Zone::Remote;
        assert_eq!(refused(put(outside, &[]).await), Some(StatusCode::FORBIDDEN));
        assert_eq!(refused(put(member(), &[]).await), Some(StatusCode::FORBIDDEN));

        put(admin(), &[]).await.unwrap();
        assert!(!in_networks(tailnet, &app.home_networks.all()));
        assert_eq!(app.settings.get(&HOME_NETWORKS, None), None);
    }
}
