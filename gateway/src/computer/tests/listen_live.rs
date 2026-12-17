//! The phone's live ear on the hub's routes (`channel/listen_live.rs`; docs/plans/phone-ear.md, stage 1): the right of
//! «Сказать», dictation or a talk (stage 2) in PCM or Opus only, «Слух» on, and ✕ only for one's own ear.

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, Request};
use axum::http::StatusCode;
use tower::ServiceExt;

use crate::channel::listen_live::{cancel, live, LiveQuery};
use crate::core::identity::principal::user_principal;
use crate::core::identity::Role;
use crate::platform::http::{Caller, Uses};

fn dictation(format: &str) -> Query<LiveQuery> {
    Query(LiveQuery {
        mode: Some("dictate".into()),
        format: Some(format.into()),
        echo: Some("0".into()),
        ..Default::default()
    })
}

fn talk(part: Option<&str>) -> Query<LiveQuery> {
    Query(LiveQuery {
        mode: Some("talk".into()),
        format: Some("pcm".into()),
        part: part.map(str::to_string),
        ..Default::default()
    })
}

#[tokio::test]
async fn the_live_ear_needs_the_right_dictation_and_hearing_on() {
    let (app, _dir) = super::helpers_builtin::computer(&[("ASR_PROVIDER", "none")]);
    let member = || Caller::local(app.clone(), Some(user_principal("u2", "Маша", Role::Member, None)));
    let guest = || Caller::local(app.clone(), Some(user_principal("u3", "Гость", Role::Guest, None)));
    let status = |result: Result<axum::response::Response, crate::ApiError>| result.err().map(|error| error.status);
    let refused = live(Uses::of(&app), Uses::of(&app), Uses::of(&app), guest(), dictation("pcm"), Body::empty()).await;
    assert_eq!(status(refused), Some(StatusCode::FORBIDDEN));
    let refused =
        live(Uses::of(&app), Uses::of(&app), Uses::of(&app), member(), talk(Some("desk")), Body::empty()).await;
    assert_eq!(status(refused), Some(StatusCode::BAD_REQUEST), "a talk knows one part, the screen");
    let refused = live(Uses::of(&app), Uses::of(&app), Uses::of(&app), member(), talk(None), Body::empty()).await;
    assert_eq!(status(refused), Some(StatusCode::CONFLICT), "a talk needs «Слух» too");
    let refused = live(Uses::of(&app), Uses::of(&app), Uses::of(&app), guest(), talk(None), Body::empty()).await;
    assert_eq!(status(refused), Some(StatusCode::FORBIDDEN));
    let refused = live(Uses::of(&app), Uses::of(&app), Uses::of(&app), member(), dictation("wav"), Body::empty()).await;
    assert_eq!(status(refused), Some(StatusCode::BAD_REQUEST));
    let refused =
        live(Uses::of(&app), Uses::of(&app), Uses::of(&app), member(), dictation("opus"), Body::empty()).await;
    assert_eq!(status(refused), Some(StatusCode::CONFLICT), "«Слух» off");
    let gone = cancel(Uses::of(&app), member(), Path("e-000000000000".into())).await;
    assert_eq!(gone.err().map(|error| error.status), Some(StatusCode::NOT_FOUND));
    let gone = cancel(Uses::of(&app), guest(), Path("e-000000000000".into())).await;
    assert_eq!(gone.err().map(|error| error.status), Some(StatusCode::FORBIDDEN));

    // The path is on the hub's routes: a caller who did not sign in is asked to (401), not told it is unknown (404).
    let mut request = Request::builder()
        .method("POST")
        .uri("/api/v1/listen/live?mode=dictate&format=pcm")
        .body(Body::from(vec![0u8; 3200]))
        .unwrap();
    request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50_000))));
    let response = crate::app::router(app.clone()).oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}
