//! `/api/v1/helpers*` — with the computer's own: its connection key and its clients («Помогаю», `helping`).

use axum::routing::{get, post, put};
use axum::Router;

pub use duowave_home::helpers::routes::*;

use super::{dial_in, dial_out, helping};

pub fn router<S>() -> Router<S>
where
    S: crate::helpers::RouteNeeds + duowave_home::helpers::RouteNeeds,
{
    duowave_home::helpers::routes::router::<S>()
        .route("/api/v1/helpers/key", get(helping::key))
        .route("/api/v1/helpers/key/rotate", post(helping::rotate))
        .route("/api/v1/helpers/key/outside", put(helping::outside))
        .route("/api/v1/helpers/clients", get(helping::clients))
        .route("/api/v1/helpers/clients/{id}", put(helping::set_gives).delete(helping::remove_client))
        .route("/api/v1/helpers/dial", get(dial_in::view))
        .route("/api/v1/helpers/dial/key", post(dial_in::arm).delete(dial_in::disarm))
        .route("/api/v1/helpers/dials", get(dial_out::dials).post(dial_out::add))
        .route("/api/v1/helpers/dials/{id}", axum::routing::delete(dial_out::remove))
}
