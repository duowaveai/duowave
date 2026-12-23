//! The tests of `gateway/uniproxy/session_registry.rs` that need the whole gateway (`App`): its crate does not have it,
//! the program does.

use crate::app::App;
use crate::config::{Config, Env};

#[tokio::test]
async fn counts_a_socket_from_its_upgrade_on_until_its_session_is_served_or_its_slot_goes() {
    let app = App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
    let sessions = &app.sessions;
    let first = sessions.reserve("192.168.1.50", 2, 3).unwrap();
    let _second = sessions.reserve("192.168.1.50", 2, 3).unwrap();
    // Neither is served yet, and a third from that address is already one too many.
    assert_eq!(sessions.reserve("192.168.1.50", 2, 3).err(), Some((2, 2)));
    let _other = sessions.reserve("192.168.1.51", 2, 3).unwrap();
    assert_eq!(sessions.reserve("192.168.1.52", 2, 3).err(), Some((3, 0)), "in all");
    // An upgrade that never completed gives its place back.
    drop(first);
    assert!(sessions.reserve("192.168.1.50", 2, 3).is_ok());
}

#[tokio::test]
async fn lets_through_no_more_than_the_limit_of_upgrades_that_come_at_once() {
    let app = App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
    let sessions = &app.sessions;
    let slots: Vec<_> = std::thread::scope(|scope| {
        let burst: Vec<_> = (0..40).map(|_| scope.spawn(|| sessions.reserve("192.168.1.60", 16, 64).ok())).collect();
        burst.into_iter().map(|upgrade| upgrade.join().unwrap()).collect()
    });
    assert_eq!(slots.iter().flatten().count(), 16);
}

/// Of a closed session its end and its journal stay, not the session: its frames and audio took memory for nothing
/// until 23.12.2026, twenty sessions of them.
#[tokio::test]
async fn a_closed_session_leaves_its_summary_and_its_journal_and_goes_itself() {
    use crate::gateway::uniproxy::AnySession;
    use std::time::Duration;

    let root = tempfile::tempdir().unwrap();
    let recorder = root.path().to_string_lossy().into_owned();
    let env = Env::from_pairs([
        ("STATE_DIR", ""),
        ("RECORDER_DIR", recorder.as_str()),
        ("UNIPROXY_MODE", "gateway"),
        ("STATION_PAIRING", "open"),
    ]);
    let app = App::build(Config::for_tests(&env)).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let serving = app.clone();
    tokio::spawn(async move { crate::app::serve(serving, listener, std::future::pending()).await });
    let sessions = &app.sessions;
    let until = |what: &'static str, done: Box<dyn Fn() -> bool + Send>| async move {
        for _ in 0..400 {
            if done() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("not in ten seconds: {what}");
    };

    let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/uni.ws")).await.unwrap();
    let registry = sessions.clone();
    until("the session is served", Box::new(move || registry.active_count() == 1)).await;
    let id = sessions.list()[0].id.clone();
    let Some(AnySession::Station(live)) = sessions.find(&id) else { panic!("our mode") };
    let session = std::sync::Arc::downgrade(&live);
    drop(live);
    socket.close(None).await.unwrap();
    let registry = sessions.clone();
    until("the session is closed", Box::new(move || registry.active_count() == 0)).await;
    until("the session is freed", Box::new(move || session.upgrade().is_none())).await;

    let closed = sessions.find(&id).expect("a closed session is still found");
    assert!(matches!(closed, AnySession::Closed(_)));
    let end = &sessions.list()[0];
    assert_eq!((end.id.as_str(), end.yandex_connected), (id.as_str(), Some(false)));
    assert!(end.closed_at.is_some() && end.events > 0);
    let events = closed.journal().recent(100);
    assert_eq!(events.len(), end.events);
    assert_eq!(events.last().unwrap().kind, "disconnected");
}
