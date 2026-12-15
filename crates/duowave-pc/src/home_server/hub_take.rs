//! `/home/v1/hub/*`: this computer takes the hub of its home (docs/plans/self-host.md, 2.3). Over the link only, from
//! its own home: `have` (whether it takes the move, the pieces it holds, its place), `piece`, `ready`, `commit` (it
//! starts again and puts the home in place), `abort`. The work is the home's `HubMove` (src/home/hub_move.rs).

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::Query;
use axum::routing::post;
use axum::Router;
use serde::Deserialize;
use serde_json::Value;

use crate::helpers::clients::Clients;
use crate::helpers::contract::HubTake;
use crate::home::hub_install::PIECE;
use crate::home::hub_move::HubMove;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, LinkOrigin, Uses};

pub fn router<S: crate::home_server::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/home/v1/hub/have", post(have))
        .route("/home/v1/hub/piece", post(piece).layer(axum::extract::DefaultBodyLimit::max(PIECE + 1024)))
        .route("/home/v1/hub/ready", post(ready))
        .route("/home/v1/hub/commit", post(commit))
        .route("/home/v1/hub/abort", post(abort))
}

/// The hub of this computer's home, over the link: a home with the same key (its own home), or the hub this computer
/// joined by its address and helps — «Помогать хабу» on (docs/plans/self-host.md, 2.1). A home it only lends its
/// muscles to never moves its hub here: that would put another home in place of this computer's own.
pub fn home_of_this_computer(caller: &Caller, clients: &Clients) -> Result<LinkOrigin, ApiError> {
    let Some(link) = caller.link() else {
        return Err(ApiError::forbidden(crate::tr!("Хаб переносится сюда только по связи Турбо.")));
    };
    match clients.hub_take(&link.client, link.own_home) {
        HubTake::Yes => Ok(link.clone()),
        HubTake::HelpOff => Err(ApiError::forbidden(crate::tr!(
            "Сначала включите «Помогать хабу» на этом компьютере: тогда хаб можно перенести сюда."
        ))),
        HubTake::OtherHome => {
            Err(ApiError::forbidden(crate::tr!("Хаб сюда переносит только хаб дома этого компьютера.")))
        }
    }
}

async fn have(
    Uses(hub): Uses<Arc<HubMove>>,
    Uses(clients): Uses<Arc<Clients>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let link = home_of_this_computer(&caller, &clients)?;
    Ok(ok(hub.take_have(&link, &body).await?))
}

#[derive(Deserialize)]
struct PieceAt {
    #[serde(rename = "move")]
    id: String,
    index: u32,
    sum: String,
}

async fn piece(
    Uses(hub): Uses<Arc<HubMove>>,
    Uses(clients): Uses<Arc<Clients>>,
    caller: Caller,
    Query(at): Query<PieceAt>,
    bytes: Bytes,
) -> ApiResult<Value> {
    let link = home_of_this_computer(&caller, &clients)?;
    Ok(ok(hub.take_piece(&link, &at.id, at.index, &at.sum, &bytes).await?))
}

async fn ready(
    Uses(hub): Uses<Arc<HubMove>>,
    Uses(clients): Uses<Arc<Clients>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let link = home_of_this_computer(&caller, &clients)?;
    Ok(ok(hub.take_ready(&link, &body).await?))
}

async fn commit(
    Uses(hub): Uses<Arc<HubMove>>,
    Uses(clients): Uses<Arc<Clients>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let link = home_of_this_computer(&caller, &clients)?;
    Ok(ok(hub.take_commit(&link, &body).await?))
}

async fn abort(
    Uses(hub): Uses<Arc<HubMove>>,
    Uses(clients): Uses<Arc<Clients>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let link = home_of_this_computer(&caller, &clients)?;
    Ok(ok(hub.take_abort(&link, &body).await?))
}
