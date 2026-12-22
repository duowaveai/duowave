//! `GET /api/v1/machine` (docs/plans/simpler-hub.md, 6a): what the hub runs on, in one answer, for the first steps and
//! the advice — `kind` (`station`, `computer`) and `place` (`home`, `own`, `cloud`; as «Где хаб», hub_move.rs) in
//! every build; a computer's build adds its facts (crates/duowave-pc/src/machine.rs): `managedBy`, `app`, `os`,
//! `arch`, `chip`, `ramGb`, `gpu`, `freeDiskGb`, `laptop`, `tier`. Anyone who sees the home may read it.

use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::Router;
use serde_json::{json, Value};

use crate::app::App;
use crate::core::identity::permissions::STATION_VIEW;
use crate::platform::http::{ok, ApiResult, Caller};

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/machine", get(read))
}

/// What the hub is: the build says station or computer.
pub fn kind() -> &'static str {
    if crate::core::build::Profile::this().station {
        "station"
    } else {
        "computer"
    }
}

async fn read(State(app): State<Arc<App>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(STATION_VIEW)?;
    let place = crate::home::hub_move::place(&app.settings, &app.config);
    let mut view = json!({ "kind": kind(), "place": place });
    if let Some(Value::Object(facts)) = crate::computer::machine(&app).await {
        if let Value::Object(view) = &mut view {
            view.extend(facts);
        }
    }
    Ok(ok(view))
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use axum::body::Body;
    use axum::extract::ConnectInfo;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use crate::config::{Config, Env};

    #[tokio::test]
    async fn the_machine_says_what_the_hub_is_and_where() {
        let app = crate::app::App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
        let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
        let request = |token: Option<&str>| {
            let mut request = Request::builder().uri("/api/v1/machine");
            if let Some(token) = token {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            let mut request = request.body(Body::empty()).unwrap();
            request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 5000))));
            request
        };
        let refused = crate::app::router(app.clone()).oneshot(request(None)).await.unwrap();
        assert!(matches!(refused.status(), StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN), "{}", refused.status());
        let response = crate::app::router(app.clone()).oneshot(request(Some(&admin))).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let view = &body["message"];
        assert_eq!(view["place"], "home", "{view}");
        if cfg!(feature = "station") {
            assert_eq!(view["kind"], "station");
            assert_eq!(view.as_object().unwrap().len(), 2, "a station says only what and where: {view}");
        } else {
            assert_eq!(view["kind"], "computer");
            for field in ["app", "os", "arch", "gpu", "tier", "laptop", "ramGb", "freeDiskGb", "chip", "managedBy"] {
                assert!(view.get(field).is_some(), "{field}: {view}");
            }
            assert!(["strong", "normal", "weak"].contains(&view["tier"].as_str().unwrap()), "{view}");
            assert!(["apple", "nvidia", "none"].contains(&view["gpu"].as_str().unwrap()), "{view}");
        }
    }
}
