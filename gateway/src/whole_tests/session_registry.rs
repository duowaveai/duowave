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

/// A gateway in our mode at a port of its own, and a way to open a station's connection to it.
async fn served() -> (std::sync::Arc<App>, u16) {
    let env = Env::from_pairs([
        ("STATE_DIR", ""),
        ("RECORDER_ENABLED", "false"),
        ("UNIPROXY_MODE", "gateway"),
        ("STATION_PAIRING", "open"),
        ("ASR_PROVIDER", "none"),
    ]);
    let app = App::build(Config::for_tests(&env)).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let serving = app.clone();
    tokio::spawn(async move { crate::app::serve(serving, listener, std::future::pending()).await });
    (app, port)
}

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// One more connection of the station on this machine, and the session it is.
async fn connect(
    app: &App,
    port: u16,
) -> (Socket, std::sync::Arc<crate::gateway::uniproxy::station_session::StationSession>) {
    use crate::gateway::uniproxy::AnySession;
    let known: Vec<String> = app.sessions.list().into_iter().map(|session| session.id).collect();
    let (socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/uni.ws")).await.unwrap();
    for _ in 0..400 {
        if let Some(new) = app.sessions.list().into_iter().find(|session| !known.contains(&session.id)) {
            let Some(AnySession::Station(session)) = app.sessions.find(&new.id) else { panic!("our mode") };
            return (socket, session);
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("not served in ten seconds");
}

fn frame(event: serde_json::Value) -> tokio_tungstenite::tungstenite::Message {
    let codec = crate::gateway::protocol::aapi_codec::AapiCodec::new();
    tokio_tungstenite::tungstenite::Message::Binary(
        codec.encode_client_object(&serde_json::json!({ "event": event })).unwrap(),
    )
}

/// After every wake the station opens one more connection, for the sound of the word alone. A word and our own
/// speech go to the one she talks through, not to that newest one, where they were lost (28.12).
#[tokio::test]
async fn the_station_here_is_the_connection_she_talks_through_not_the_newest_one_for_her_logs() {
    use futures::SinkExt;
    let (app, port) = served().await;
    let (_talks, first) = connect(&app, port).await;
    assert_eq!(app.sessions.local_station().unwrap().id, first.id);
    let (mut logs, second) = connect(&app, port).await;
    assert_eq!(app.sessions.local_station().unwrap().id, second.id, "she came back: the newest one");
    logs.send(frame(serde_json::json!({
        "header": { "messageId": "log-1", "streamId": 1 },
        "logSpotter": { "format": "audio/opus", "transcript": "Recognizer is started" },
    })))
    .await
    .unwrap();
    for _ in 0..400 {
        if second.only_logs() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(second.only_logs());
    assert_eq!(app.sessions.local_station().unwrap().id, first.id, "the newest one is for her logs");
}

/// With no recognition here Yandex hears the station: a word that woke her is told so, and is not written down as
/// one another request came before (28.12). Its character stays with the request: our router may answer it.
#[tokio::test]
async fn a_word_is_told_the_station_listens_when_yandex_hears_her() {
    use crate::activator::{Starter, Wake, WakeOutcome};
    use crate::gateway::yandex::yandex_session::{StationCredentials, YandexSession, YandexSessionOptions};
    use futures::SinkExt;
    use std::sync::Arc;

    let (app, port) = served().await;
    assert!(!app.speech.recognition_enabled());
    let (socket, session) = connect(&app, port).await;
    let link = session.link();
    // Never opened: nothing connects anywhere.
    let yandex = YandexSession::new(
        YandexSessionOptions {
            url: "ws://127.0.0.1:9/uni.ws".into(),
            tts: app.config.gateway.tts.clone(),
            ping_ms: 0,
            reconnect_ms: vec![1000],
        },
        StationCredentials { headers: Vec::new(), synchronize_state: bytes::Bytes::new() },
        session.deps.codec.clone(),
        link.clone(),
        link,
    );
    session.lock().yandex = Some(yandex);
    let socket = Arc::new(tokio::sync::Mutex::new(socket));
    let asks = |activation: &'static str| -> Starter {
        let socket = socket.clone();
        Arc::new(move || {
            let socket = socket.clone();
            Box::pin(async move {
                let request = frame(serde_json::json!({
                    "header": { "messageId": format!("woken-{activation}"), "streamId": 3 },
                    "voiceInput": { "request": { "activationType": activation } },
                }));
                socket.lock().await.send(request).await.map_err(|error| error.to_string())
            })
        })
    };
    let now = crate::utils::time::now_ms() as i64;
    let wake = Wake {
        app: "words".into(),
        word: "otto".into(),
        title: "Отто".into(),
        heard: Vec::new(),
        character: Some("otto".into()),
        check: false,
        score: 0.99,
        at_ms: now,
        audio: Vec::new(),
        audio_start_ms: now,
    };
    assert_eq!(session.wake_by_activator(wake.clone(), asks("directive")).await, WakeOutcome::Started);
    assert!(session.journal().recent(20).iter().any(|event| event.kind == "activatorWake"));
    let word = session.lock().activation("woken-directive").expect("the word that began it");
    assert_eq!((word.title.as_str(), word.character.as_deref()), ("Отто", Some("otto")));
    // Her own word came first: that request is not the word's.
    tokio::time::sleep(std::time::Duration::from_millis(1600)).await;
    let outcome = session.wake_by_activator(wake, asks("spotter")).await;
    assert_eq!(outcome, WakeOutcome::Skipped(crate::tr!(services::speaker_began_another)));
}
