//! The event log at the gateway's stop: what was queued in the last second reaches the table before `serve` returns.

use crate::app::App;
use crate::config::{Config, Env};
use crate::course::{kinds, Event, How, NONE};

#[tokio::test]
async fn an_event_queued_just_before_the_stop_is_written_when_serve_returns() {
    // Not started: no writer runs once a second here, so only the stop can write the queue.
    let app = App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(crate::app::serve(app.clone(), listener, async move {
        let _ = stopped.await;
    }));
    app.db.course().write(
        Event::new(NONE, kinds::ACCESS_FACTOR, "household", How::Said)
            .data(serde_json::json!({ "user": "u", "change": "on" })),
    );
    let _ = stop.send(());
    serving.await.unwrap().unwrap();
    let written: i64 = app
        .db
        .with(|c| c.query_row("SELECT COUNT(*) FROM course_events WHERE kind = 'access.factor'", [], |row| row.get(0)))
        .unwrap();
    assert_eq!(written, 1);
}
