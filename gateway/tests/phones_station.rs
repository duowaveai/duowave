//! A phone of the home on a hub that runs on a speaker (docs/plans/phones-on-a-speaker.md): it pairs with the line the
//! panel shows, calls the devices' port straight and has the hub's routes, the chat and the live talk over its call.
//! No relay there: at home only. Only the station's build has that hub; a computer's is in tests/helpers/dial.rs.
#![cfg(not(feature = "pc"))]

mod support;

#[path = "helpers/phone.rs"]
mod phone;

use duowave::helpers::dial_in::StandIn;
use duowave::helpers::link::{app_client_config, ConnectionKey, LinkState, Pinned};
use reqwest::StatusCode;
use serde_json::{json, Value};

use phone::{addresses, ask, ask_with, call_phone, first_line, pair_phone, phone_among_devices, try_pair};
use support::{bearer, message, send, until, Gateway};

/// The hub at home on its loopback, the phone's calls at home too.
fn at_home(hub: &Gateway) {
    let routers = vec!["192.168.1.1".parse().unwrap()];
    hub.app.pc.dial.stand_in(Some(StandIn { own: addresses(("lo", false)), routers, near: Some(true) }));
}

/// Where the hub's devices' port listens, as the view's first path says it; none when phones have nowhere to call.
fn door(view: &Value) -> Option<String> {
    let port = view["paths"][0]["addr"].as_str()?.rsplit(':').next()?;
    Some(format!("127.0.0.1:{port}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_phone_pairs_with_a_speakers_hub_and_has_its_panel_its_chat_and_its_talk() {
    let hub = Gateway::start(&[("ASR_PROVIDER", "none")]).await;
    let setup = hub.post("/api/v1/auth/setup").json(&json!({ "password": "dial-admin-password" }));
    let (header, auth) = bearer(message(setup, StatusCode::CREATED).await["token"].as_str().expect("a token"));
    let added = hub.post("/api/v1/users").header(header.clone(), auth.clone());
    let added = added.json(&json!({ "name": "Маша", "role": "member" }));
    let masha = message(added, StatusCode::CREATED).await["id"].as_str().expect("her id").to_string();
    at_home(&hub);

    // The window: at home only, and a line with addresses and no relay's name.
    let view = hub.get("/api/v1/helpers/dial").header(header.clone(), auth.clone());
    let view = message(view, StatusCode::OK).await;
    assert_eq!((&view["homeOnly"], view.get("name")), (&json!(true), None), "{view}");
    let door = door(&view).expect("the devices' port listens");
    let shown = hub.post("/api/v1/helpers/dial/key").header(header.clone(), auth.clone());
    let shown = message(shown.json(&json!({ "person": masha })), StatusCode::OK).await;
    assert!(shown["line"].as_str().is_some_and(|line| line.starts_with("duowave://dial?lan=")), "{shown}");
    let key = ConnectionKey::parse(shown["key"].as_str().expect("the key")).expect("a key");
    let pin: [u8; 32] = hex::decode(shown["pin"].as_str().unwrap()).unwrap().try_into().unwrap();

    // A stranger: no pairing with a guessed key or another hub's pin, and no route of the panel at that port.
    assert_eq!(try_pair(&door, pin, &ConnectionKey::new()).await, None);
    assert_eq!(try_pair(&door, [0x11; 32], &key).await, None);
    let ours = app_client_config(Pinned::new(pin)).expect("the app's TLS");
    let panel = "GET /api/v1/status HTTP/1.1\r\nhost: 127.0.0.1\r\nconnection: close\r\n\r\n";
    let line = first_line(&door, ours, panel).await.expect("the hub's outside key answers our app");
    assert!(line.starts_with("HTTP/1.1 404"), "{line}");

    // The phone pairs and calls: Маша's, at home, with the ear and the talk.
    let link_key = pair_phone(&door, pin, &key).await;
    let (mut socket, welcome) = call_phone(&door, pin, &link_key).await;
    assert_eq!(welcome["takes"], json!(["ear", "talk"]), "{welcome}");
    assert_eq!((&welcome["via"], &welcome["near"], welcome.get("host")), (&json!("lan"), &json!(true), None));
    let (status, me) = ask(&mut socket, 0x8000_0001, "/api/v1/auth/me", json!({})).await;
    assert_eq!((status, &me["id"]), (200, &json!(masha)), "{me}");
    let (status, chat) = ask(&mut socket, 0x8000_0002, "/api/v1/talk/now", json!({})).await;
    assert_eq!(status, 200, "{chat}");
    // The talk is there; with nothing that hears it is refused with words, not unknown (404).
    let talk = "/api/v1/listen/live?mode=talk&format=pcm";
    let (status, words) = ask_with(&mut socket, 0x8000_0003, "POST", talk, json!({})).await;
    assert_eq!(status, 409, "{words}");

    // The home's devices name it by its app, and it is at home (docs/plans/home-scheme.md).
    let there = phone_among_devices(&hub, (header.clone(), auth.clone())).await;
    assert_eq!(there, (json!("ios"), Value::Null));

    // The admin takes the phone away: its call ends and the list is empty.
    let entry = hub.app.helpers.list().into_iter().find(|entry| entry.dial.is_some()).expect("the phone").id;
    let up = || hub.app.helpers.link_of(&entry).is_some_and(|link| matches!(link.state(), LinkState::Up { .. }));
    assert!(until(10_000, up).await, "the phone's call is the hub's link of it");
    let removed = hub.delete(&format!("/api/v1/helpers/{entry}")).header(header.clone(), auth.clone());
    assert!(send(removed).await.0.is_success());
    let view = hub.get("/api/v1/helpers/dial").header(header, auth);
    assert_eq!(message(view, StatusCode::OK).await["devices"], json!([]));
    hub.stop().await;
}

/// The devices' port taken by another program: the hub serves all the same, and the window offers no key.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_port_taken_leaves_the_hub_serving_and_shows_no_key() {
    let taken = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let hub = Gateway::start(&[("LINK_PORT", &port)]).await;
    let setup = hub.post("/api/v1/auth/setup").json(&json!({ "password": "dial-admin-password" }));
    let (header, auth) = bearer(message(setup, StatusCode::CREATED).await["token"].as_str().expect("a token"));
    at_home(&hub);
    let view = hub.get("/api/v1/helpers/dial").header(header.clone(), auth.clone());
    let view = message(view, StatusCode::OK).await;
    assert_eq!((door(&view), &view["homeOnly"]), (None, &json!(true)), "{view}");
    let key = hub.post("/api/v1/helpers/dial/key").header(header, auth).json(&json!({}));
    assert_eq!(send(key).await.0, StatusCode::CONFLICT);
    hub.stop().await;
}
