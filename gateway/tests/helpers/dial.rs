//! A device dials its hub through the home's relay, end to end (docs/plans/self-host-stage3.md, 2.7): the hub shows a
//! one-time key, the device pairs with the hub's line and calls it from then on, the call comes up at the hub as the
//! device's link, the device's own requests over it are outside the home there, and the hub's removal makes the device
//! forget the hub. The relay is a stand-in on 127.0.0.1 that ends our app's TLS with the hub's outside key, as the
//! hub's outside listener does with a `tls` pipe, and hands the requests to the hub's routes as the relay's.
//!
//! A phone also calls the hub's link port straight, at home and in a private network (docs/plans/self-host-phone-spec.md,
//! 10.3): the same TLS and key, no relay at all. This computer's addresses and its routers are a stand-in there
//! (`StandIn`): the test's phone is on 127.0.0.1.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ConnectInfo;
use duowave::core::events::Actor;
use duowave::core::identity::PrincipalKind;
use duowave::helpers::dial_in::StandIn;
use duowave::helpers::link::{app_client_config, client_config, ConnectionKey, LinkState, Pinned};
use duowave::platform::http::RelayOrigin;
use reqwest::header::HeaderName;
use reqwest::StatusCode;
use serde_json::{json, Value};
use tokio::net::{TcpListener, TcpStream};

use crate::phone::{addresses, ask, ask_with, call_phone, first_line, pair_phone, phone_among_devices, try_pair};
use crate::support::{bearer, message, send, until, Gateway};

type Auth = (HeaderName, String);

/// The first admin's header.
async fn admin(gateway: &Gateway) -> Auth {
    let setup = gateway.post("/api/v1/auth/setup").json(&json!({"password": "dial-admin-password"}));
    bearer(message(setup, StatusCode::CREATED).await["token"].as_str().expect("a token"))
}

/// The relay's side of our app's pipes: TLS ended with the hub's outside key, the requests the relay's.
struct RelayStandIn {
    tcp: TcpListener,
    tls: tokio_rustls::TlsAcceptor,
}

impl axum::serve::Listener for RelayStandIn {
    type Io = tokio_rustls::server::TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, SocketAddr) {
        loop {
            let Ok((tcp, from)) = self.tcp.accept().await else { continue };
            if let Ok(Ok(tls)) = tokio::time::timeout(Duration::from_secs(5), self.tls.accept(tcp)).await {
                return (tls, from);
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.tcp.local_addr()
    }
}

/// The hub reached through the stand-in: its outside host (`127.0.0.1:<port>`) and the pin of its outside key.
async fn relay_for(hub: &Gateway) -> (String, [u8; 32]) {
    let (tls, pin) = duowave::helpers::outside::outside_tls(&hub.app.secrets).expect("the hub's outside key");
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = tcp.local_addr().unwrap().to_string();
    let origin = RelayOrigin {
        entry: "relay".into(),
        from: Some("198.51.100.9:40000".parse().unwrap()),
        edge: false,
        names: Arc::new(vec![host.clone()]),
    };
    let router = duowave::app::router(hub.app.clone())
        .layer(axum::Extension(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0)))))
        .layer(axum::Extension(origin));
    let listener = RelayStandIn { tcp, tls: tokio_rustls::TlsAcceptor::from(tls) };
    tokio::spawn(async move { axum::serve(listener, router).await });
    (host, pin)
}

/// The device's hubs, as its screen reads them.
async fn dials(device: &Gateway, (header, auth): &Auth) -> Value {
    message(device.get("/api/v1/helpers/dials").header(header.clone(), auth.clone()), StatusCode::OK).await
}

/// Waits for the device's first hub to be at `state`.
async fn dial_state(device: &Gateway, auth: &Auth, state: &str) -> bool {
    for _ in 0..300 {
        if dials(device, auth).await[0]["state"] == json!(state) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// The hub's entry of the device, once there is one.
fn dialing_entry(hub: &Gateway) -> Option<String> {
    hub.app.helpers.list().into_iter().find(|entry| entry.dial.is_some()).map(|entry| entry.id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_device_pairs_through_the_relay_calls_its_hub_and_is_outside_there_until_the_hub_removes_it() {
    let hub = Gateway::start(&[]).await;
    let hub_admin = admin(&hub).await;
    let device = Gateway::start(&[]).await;
    let device_admin = admin(&device).await;
    let (host, pin) = relay_for(&hub).await;

    // A line that is not the hub's: refused before anything is dialed.
    let (header, auth) = &device_admin;
    let wrong =
        device.post("/api/v1/helpers/dials").header(header.clone(), auth.clone()).json(&json!({ "line": "hello" }));
    assert_eq!(send(wrong).await.0, StatusCode::BAD_REQUEST);
    // A key the hub never showed: refused, and nothing is kept on either side.
    let guessed = duowave::helpers::dial_in::dial_line(&host, &pin, &ConnectionKey::new());
    let (status, body) = send(
        device.post("/api/v1/helpers/dials").header(header.clone(), auth.clone()).json(&json!({ "line": guessed })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(dialing_entry(&hub).is_none());
    assert_eq!(dials(&device, &device_admin).await, json!([]));

    // «Подключить устройство» on the hub: the key the device takes from the line.
    let key = hub.app.pc.dial.arm(None, None);
    let line = duowave::helpers::dial_in::dial_line(&host, &pin, &key);
    let paired = message(
        device.post("/api/v1/helpers/dials").header(header.clone(), auth.clone()).json(&json!({ "line": line })),
        StatusCode::CREATED,
    )
    .await;
    let client = paired["dial"]["id"].as_str().expect("the hub's client id").to_string();
    assert!(client.starts_with("link:"), "{paired}");
    let entry = dialing_entry(&hub).expect("the hub keeps the device");
    let kept = hub.app.helpers.entry(&entry).unwrap();
    let mark = kept.dial.clone().unwrap();
    assert_eq!((mark.own_home, kept.url.as_str()), (false, ""), "another home's device, reached by its own call");
    assert_eq!(mark.person, None, "a computer with a key shown for nobody names its people itself");
    assert_eq!(kept.helper_id, device.app.identity.gateway().map(|me| me.id));
    // The key was one-time: the same line pairs no more.
    let again =
        send(device.post("/api/v1/helpers/dials").header(header.clone(), auth.clone()).json(&json!({ "line": line })))
            .await;
    assert_eq!(again.0, StatusCode::CONFLICT, "{}", again.1);

    // The device calls: its link comes up at the hub, and the device sees its call on the line.
    let up = until(20_000, || {
        hub.app.helpers.link_of(&entry).is_some_and(|link| matches!(link.state(), LinkState::Up { .. }))
    })
    .await;
    assert!(up, "the device's call is the hub's link of it");
    assert!(dial_state(&device, &device_admin, "up").await, "{}", dials(&device, &device_admin).await);
    // A window: the hub takes nothing of it until «Помогать хабу».
    assert_eq!(dials(&device, &device_admin).await[0]["helps"], json!(false));

    // The device's own request over its call is outside the home at the hub, though «Внешний пульт» is off there:
    // let in as the device, refused where home is asked.
    let through = format!("/station/{client}/api/v1/auth/factor/begin");
    let (status, body) = send(device.post(&through).header(header.clone(), auth.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["message"], json!("Только из домашней сети."), "{body}");

    // The hub removes the device: it says `bye`, and the device forgets the hub.
    let (hub_header, hub_auth) = &hub_admin;
    let removed =
        send(hub.delete(&format!("/api/v1/helpers/{entry}")).header(hub_header.clone(), hub_auth.clone())).await;
    assert!(removed.0.is_success(), "{}", removed.1);
    let mut forgotten = false;
    for _ in 0..300 {
        if dials(&device, &device_admin).await == json!([]) {
            forgotten = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(forgotten, "the device forgets the hub that removed it");
    assert!(!device.app.pc.clients.alive(&client));

    // Both events are in the hub's journal.
    duowave::course::flush(&hub.app.db);
    let kinds: Vec<String> = hub
        .app
        .db
        .with(|c| {
            let mut statement = c.prepare("SELECT kind FROM course_events WHERE kind LIKE 'device.%' ORDER BY id")?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<String>, _>>()
        })
        .unwrap();
    assert_eq!(kinds, vec!["device.paired".to_string(), "device.removed".to_string()]);

    device.stop().await;
    hub.stop().await;
}

/// Whose phone it is (docs/plans/self-host-phone-spec.md, 10.1, the owner's answer Б): the admin picks the person
/// when they show the key, and the phone that pairs with it acts as that person whatever its requests name. A key
/// shown for nobody in particular makes a phone the admin's. A person who leaves the home takes their phone's
/// requests with them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_phone_acts_as_the_person_the_admin_picked_whatever_its_requests_name() {
    let hub = Gateway::start(&[]).await;
    let (header, auth) = &admin(&hub).await;
    let added = hub
        .post("/api/v1/users")
        .header(header.clone(), auth.clone())
        .json(&json!({ "name": "Маша", "role": "member" }));
    let masha = message(added, StatusCode::CREATED).await["id"].as_str().expect("her id").to_string();
    let me = message(hub.get("/api/v1/auth/me").header(header.clone(), auth.clone()), StatusCode::OK).await;
    let admin_id = me["id"].as_str().expect("the admin's id").to_string();
    let (host, pin) = relay_for(&hub).await;

    // No key for a person the home does not have.
    let (status, body) = send(
        hub.post("/api/v1/helpers/dial/key").header(header.clone(), auth.clone()).json(&json!({ "person": "nobody" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // «Чей телефон»: Маша. The phone that pairs with the key is hers.
    let key = hub.app.pc.dial.arm(None, Some(masha.clone()));
    let link_key = pair_phone(&host, pin, &key).await;
    let entry = dialing_entry(&hub).expect("the hub keeps the phone");
    let mark = hub.app.helpers.entry(&entry).unwrap().dial.unwrap();
    assert_eq!((mark.device.as_str(), mark.person.as_deref()), ("phone", Some(masha.as_str())));

    // Its call: `welcome` names her, and a request that names the admin is hers all the same. Through the relay the
    // call is outside; the hub on the loopback alone has no address for the phone.
    let (mut socket, welcome) = call_phone(&host, pin, &link_key).await;
    assert_eq!(welcome["up"], json!(true), "{welcome}");
    assert_eq!((&welcome["via"], &welcome["near"], &welcome["paths"]), (&json!("relay"), &json!(false), &json!([])));
    assert_eq!(welcome["person"], json!({ "id": masha, "name": "Маша", "role": "member" }));
    let claimed = json!({ "name": "Админ", "role": "admin", "id": admin_id });
    let (status, there) = ask(&mut socket, 0x8000_0001, "/api/v1/auth/me", claimed.clone()).await;
    assert_eq!(status, 200, "{there}");
    assert_eq!(
        (&there["id"], &there["role"], &there["name"]),
        (&json!(masha), &json!("member"), &json!("Телефон (Маша)"))
    );
    let (status, there) = ask(&mut socket, 0x8000_0002, "/api/v1/auth/me", json!({})).await;
    assert_eq!((status, &there["id"]), (200, &json!(masha)), "naming nobody: hers too");
    // The live ear and the talk (docs/plans/phone-ear.md, stages 1 and 2): `welcome` names them, and the ear's path
    // goes over the line to the hub's ear — here with «Слух» off, so it is refused with 409 and words, not unknown (404).
    assert_eq!(welcome["takes"], json!(["ear", "talk"]), "{welcome}");
    let live = "/api/v1/listen/live?mode=dictate&format=opus";
    let (status, words) = ask_with(&mut socket, 0x8000_0010, "POST", live, json!({})).await;
    assert_eq!(status, 409, "{words}");
    // The home's devices say it: an iPhone, on the line by the relay (docs/plans/home-scheme.md).
    let there = phone_among_devices(&hub, (header.clone(), auth.clone())).await;
    assert_eq!(there, (json!("ios"), json!("relay")));

    // Маша leaves the home: her phone acts as nobody.
    let removed = send(hub.delete(&format!("/api/v1/users/{masha}")).header(header.clone(), auth.clone())).await;
    assert!(removed.0.is_success(), "{}", removed.1);
    let (status, _) = ask(&mut socket, 0x8000_0003, "/api/v1/auth/me", claimed).await;
    assert_eq!(status, 403);
    drop(socket);

    // Paired again with a key the admin showed for nobody in particular: the same entry, and the phone is theirs.
    let by = Actor { kind: PrincipalKind::User, id: admin_id.clone(), name: "Админ".into() };
    let key = hub.app.pc.dial.arm(Some(by), None);
    let link_key = pair_phone(&host, pin, &key).await;
    assert_eq!(dialing_entry(&hub), Some(entry.clone()));
    let (mut socket, welcome) = call_phone(&host, pin, &link_key).await;
    assert_eq!(welcome["person"]["id"], json!(admin_id), "{welcome}");
    let (status, there) =
        ask(&mut socket, 0x8000_0001, "/api/v1/auth/me", json!({ "name": "Гость", "role": "guest" })).await;
    assert_eq!((status, &there["role"]), (200, &json!("admin")), "{there}");
    drop(socket);

    // The journal says whose phone each pairing made it.
    duowave::course::flush(&hub.app.db);
    let people: Vec<Option<String>> = hub
        .app
        .db
        .with(|c| {
            let mut statement = c.prepare(
                "SELECT json_extract(data, '$.person') FROM course_events WHERE kind = 'device.paired' ORDER BY id",
            )?;
            let rows = statement.query_map([], |row| row.get::<_, Option<String>>(0))?;
            rows.collect::<Result<Vec<_>, _>>()
        })
        .unwrap();
    assert_eq!(people, vec![Some(format!("person-{masha}")), Some(format!("person-{admin_id}"))]);

    hub.stop().await;
}

/// The paths of the device's last call and of its pairings, as the hub's list and its journal say them.
async fn ways(hub: &Gateway, (header, auth): &Auth) -> (Value, Vec<String>) {
    let view = message(hub.get("/api/v1/helpers/dial").header(header.clone(), auth.clone()), StatusCode::OK).await;
    duowave::course::flush(&hub.app.db);
    let paired: Vec<String> = hub
        .app
        .db
        .with(|c| {
            let mut statement = c.prepare(
                "SELECT json_extract(data, '$.via') FROM course_events WHERE kind = 'device.paired' ORDER BY id",
            )?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()
        })
        .unwrap();
    (view["devices"][0]["via"].clone(), paired)
}

/// A phone at home with no relay at all (docs/plans/self-host-phone-spec.md, 10.3): the hub's line names its
/// addresses, the phone pairs and calls the link port straight with the same TLS and key, `welcome` gives the paths
/// and how the call came, and the call is at home only when it comes from the home (the owner's variant Б): from
/// this computer's own address it is not. A private network's call says so. A key the hub never showed, a pin that
/// is not the hub's, and anything but a device's call are refused at that door.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_phone_pairs_and_calls_the_hub_straight_at_home_and_in_a_private_network_with_no_relay() {
    let hub = Gateway::start(&[]).await;
    let hub_admin = admin(&hub).await;
    let (header, auth) = &hub_admin;
    let added = hub
        .post("/api/v1/users")
        .header(header.clone(), auth.clone())
        .json(&json!({ "name": "Маша", "role": "member" }));
    let masha = message(added, StatusCode::CREATED).await["id"].as_str().expect("her id").to_string();
    let listening = hub.app.pc.link.direct().expect("the direct entry listens beside the link");
    let (door, port) = (listening.to_string(), listening.port());
    assert_eq!(Some(port), hub.link_port(), "the link's own port");
    let (_, pin) = duowave::helpers::outside::outside_tls(&hub.app.secrets).expect("the hub's outside key");

    // On the loopback alone and with no relay, the phone has nowhere to call: no key is shown.
    let (status, body) =
        send(hub.post("/api/v1/helpers/dial/key").header(header.clone(), auth.clone()).json(&json!({}))).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // At home: the paths are the home network's address, then the private network's. Neither the loopback, nor a
    // link-local address, nor a virtual machine's bridge.
    let at_home = StandIn { own: addresses(("lo0", false)), routers: vec!["192.168.1.1".parse().unwrap()], near: None };
    hub.app.pc.dial.stand_in(Some(at_home.clone()));
    let paths = json!([
        { "kind": "lan", "addr": format!("192.168.1.20:{port}") },
        { "kind": "private", "addr": format!("100.101.102.103:{port}") },
    ]);
    let view = message(hub.get("/api/v1/helpers/dial").header(header.clone(), auth.clone()), StatusCode::OK).await;
    assert_eq!((&view["paths"], view.get("name")), (&paths, None), "{view}");

    // «Подключить телефон» for Маша: the line names the addresses and no relay's name.
    let shown = message(
        hub.post("/api/v1/helpers/dial/key").header(header.clone(), auth.clone()).json(&json!({ "person": masha })),
        StatusCode::OK,
    )
    .await;
    let key = ConnectionKey::parse(shown["key"].as_str().expect("the key")).expect("a key");
    let pin_hex: String = pin.iter().map(|byte| format!("{byte:02x}")).collect();
    let typed = key.shown().replace('-', "");
    assert_eq!(
        shown["line"],
        json!(format!(
            "duowave://dial?lan=192.168.1.20:{port}&private=100.101.102.103:{port}&pin={pin_hex}&key={typed}"
        ))
    );

    // A key the hub never showed, and a pin that is not the hub's: no pairing, and the shown key is not spent.
    assert_eq!(try_pair(&door, pin, &ConnectionKey::new()).await, None);
    assert_eq!(try_pair(&door, [0x11; 32], &key).await, None);
    // The phone pairs straight, with the key the line gave.
    let link_key = pair_phone(&door, pin, &key).await;
    let entry = dialing_entry(&hub).expect("the hub keeps the phone");
    let mark = hub.app.helpers.entry(&entry).unwrap().dial.unwrap();
    assert_eq!((mark.device.as_str(), mark.person.as_deref()), ("phone", Some(masha.as_str())));

    // Its call: the paths, no relay's name, the home network's path. The call comes from this computer's own
    // address, so it is not at home, and what is for home only is refused.
    let (mut socket, welcome) = call_phone(&door, pin, &link_key).await;
    assert_eq!(welcome["paths"], paths, "{welcome}");
    assert_eq!(welcome.get("host"), None, "{welcome}");
    assert_eq!((&welcome["via"], &welcome["near"]), (&json!("lan"), &json!(false)), "{welcome}");
    assert_eq!(welcome["person"]["id"], json!(masha), "{welcome}");
    let (status, there) = ask_with(&mut socket, 0x8000_0001, "POST", "/api/v1/auth/factor/begin", json!({})).await;
    assert_eq!((status, &there), (403, &json!("Только из домашней сети.")));
    let (status, there) = ask(&mut socket, 0x8000_0002, "/api/v1/auth/me", json!({})).await;
    assert_eq!((status, &there["id"]), (200, &json!(masha)), "{there}");
    drop(socket);

    // A phone on the home Wi-Fi: its call is at home, and so are its requests.
    hub.app.pc.dial.stand_in(Some(StandIn { near: Some(true), ..at_home.clone() }));
    let (mut socket, welcome) = call_phone(&door, pin, &link_key).await;
    assert_eq!((&welcome["via"], &welcome["near"]), (&json!("lan"), &json!(true)), "{welcome}");
    let (status, there) = ask_with(&mut socket, 0x8000_0001, "POST", "/api/v1/auth/factor/begin", json!({})).await;
    assert_eq!(status, 200, "{there}");
    let there = phone_among_devices(&hub, (header.clone(), auth.clone())).await;
    assert_eq!(there, (json!("ios"), Value::Null), "at home");
    drop(socket);

    // Over a private network: the address the call came to is a tunnel's.
    hub.app.pc.dial.stand_in(Some(StandIn { own: addresses(("utun9", true)), routers: Vec::new(), near: None }));
    let (socket, welcome) = call_phone(&door, pin, &link_key).await;
    assert_eq!((&welcome["via"], &welcome["near"]), (&json!("private"), &json!(false)), "{welcome}");
    let online = until(10_000, || {
        hub.app.helpers.link_of(&entry).is_some_and(|link| matches!(link.state(), LinkState::Up { .. }))
    })
    .await;
    assert!(online, "the phone's call is the hub's link of it");
    let (via, paired) = ways(&hub, &hub_admin).await;
    assert_eq!(
        (via, paired),
        (json!("private"), vec!["lan".to_string()]),
        "the list's last call, the journal's pairing"
    );
    let there = phone_among_devices(&hub, (header.clone(), auth.clone())).await;
    assert_eq!(there, (json!("ios"), json!("private")), "on the line from its owner's own network");
    drop(socket);

    // At that door nothing but a device's call: the panel's routes are not there, nor the link without its mark.
    let ours = app_client_config(Pinned::new(pin)).expect("the app's TLS");
    let panel = "GET /api/v1/status HTTP/1.1\r\nhost: 127.0.0.1\r\nconnection: close\r\n\r\n";
    let line = first_line(&door, ours.clone(), panel).await.expect("the hub's outside key answers our app");
    assert!(line.starts_with("HTTP/1.1 404"), "{line}");
    let unmarked = "GET /home/v1/link HTTP/1.1\r\nhost: 127.0.0.1\r\nconnection: close\r\n\r\n";
    let line = first_line(&door, ours, unmarked).await.expect("the hub's outside key answers our app");
    assert!(line.starts_with("HTTP/1.1 404"), "{line}");
    // Another protocol gets the link's own certificate there, never the hub's outside key.
    let pinned: Arc<dyn rustls::client::danger::ServerCertVerifier> = Pinned::new(pin);
    let other = client_config(Some(pinned), false).expect("a TLS client");
    assert_eq!(first_line(&door, other, panel).await, None, "the link's certificate is not the pin's");

    hub.stop().await;
}
