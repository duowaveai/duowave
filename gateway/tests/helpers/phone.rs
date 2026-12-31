//! A phone of the app as the tests play it: it pairs with the hub's line, calls the hub and asks over its call. The
//! computer's tests (dial.rs) and the station's (tests/phones_station.rs) both take it.

use std::sync::Arc;
use std::time::Duration;

use duowave::helpers::contract::HelperIdentity;
use duowave::helpers::link::{
    call_hub, link_key_hash, link_key_id, pair_with_hub, ConnectionKey, HubDoor, LinkSocket, LinkTiming,
};
use duowave::helpers::remote::Me;
use duowave::operations::networks::OwnAddress;
use duowave::platform::http::ApiError;
use duowave::settings::definitions::HelperPin;
use futures::{SinkExt, StreamExt};
use reqwest::header::HeaderName;
use reqwest::StatusCode;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

use crate::support::{message, Gateway};

/// A phone of the app (docs/plans/self-host-phone-spec.md): its device id is its gateway and its home on the wire.
pub fn phone() -> Me {
    let me = HelperIdentity { id: "phone-7f3a9c2e41b0".into(), name: "iPhone".into() };
    Me { gateway: me.clone(), home: me, epoch: 0 }
}

/// The phone pairs with the hub's line, as the app does: its link key.
pub async fn pair_phone(host: &str, pin: [u8; 32], key: &ConnectionKey) -> String {
    try_pair(host, pin, key).await.expect("the phone pairs")
}

/// The phone's pairing, refused or not.
pub async fn try_pair(host: &str, pin: [u8; 32], key: &ConnectionKey) -> Option<String> {
    let hub = HubDoor { url: format!("https://{host}"), pin };
    let check = |_: &HelperIdentity, _: &HelperPin, _: &Value| -> Result<(), ApiError> { Ok(()) };
    let paired = pair_with_hub(&hub, key, &phone(), "", "phone", &LinkTiming::default(), &check).await;
    paired.ok().and_then(|paired| paired.key)
}

/// A call of the phone once the hub's link of it waits: the socket, with the phone's status sent, and `welcome`.
pub async fn call_phone(host: &str, pin: [u8; 32], link_key: &str) -> (LinkSocket, Value) {
    let hub = HubDoor { url: format!("https://{host}"), pin };
    let id = link_key_id(link_key).expect("the key's id");
    for _ in 0..100 {
        if let Ok((mut socket, welcome)) =
            call_hub(&hub, id, &link_key_hash(link_key), &phone(), &LinkTiming::default()).await
        {
            let me = phone().gateway;
            let contract =
                json!({ "version": 4, "helper": { "id": me.id, "name": me.name }, "abilities": [], "link": 2 });
            let status =
                json!({ "t": "event", "name": "status", "data": { "version": "ios 1.0.0", "contract": contract } });
            socket.send(Message::Text(status.to_string().into())).await.expect("the status goes");
            return (socket, welcome);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the hub takes no call of the phone");
}

/// The phone's own request (`up`) naming `person`: the answer's status and its envelope's message.
pub async fn ask(socket: &mut LinkSocket, id: u32, path: &str, person: Value) -> (u16, Value) {
    ask_with(socket, id, "GET", path, person).await
}

/// The hub's record of a paired phone among the home's devices: how the app named itself, and where it is.
pub async fn phone_among_devices(hub: &Gateway, (header, auth): (HeaderName, String)) -> (Value, Value) {
    let devices = hub.get("/api/v1/home/devices").header(header, auth);
    let devices = message(devices, StatusCode::OK).await["devices"].clone();
    let phone = devices.as_array().and_then(|devices| devices.iter().find(|device| device["kind"] == json!("phone")));
    let phone = phone.expect("the phone among the home's devices");
    (phone["os"].clone(), phone["outside"].clone())
}

/// The same with another method, and no body. It names the app, as each request of the app's own does.
pub async fn ask_with(socket: &mut LinkSocket, id: u32, method: &str, path: &str, person: Value) -> (u16, Value) {
    let up = json!({
        "t": "up", "id": id, "method": method, "path": path,
        "headers": { "accept": "application/json", "x-duowave-client": "ios/1.0; parts=big,cap,rows" },
        "body": false, "person": person,
    });
    socket.send(Message::Text(up.to_string().into())).await.expect("the request goes");
    let (mut status, mut body) = (0, Vec::new());
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(10), socket.next()).await.expect("the hub answers");
        match frame.expect("the call stays").expect("a frame") {
            Message::Text(text) => {
                let frame: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                if frame["t"] == json!("up-res") && frame["id"] == json!(id) {
                    status = frame["status"].as_u64().unwrap_or(0) as u16;
                    if frame["body"] != json!(true) {
                        break;
                    }
                }
            }
            Message::Binary(piece) if piece.len() >= 5 && piece[..4] == id.to_be_bytes() => {
                body.extend_from_slice(&piece[5..]);
                if piece[4] & 1 == 1 {
                    break;
                }
            }
            _ => {}
        }
    }
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, body.get("message").cloned().unwrap_or(body))
}

/// This computer's addresses as a Mac at home with Tailscale has them: `local` on the adapter the test's phone calls
/// (127.0.0.1), the home network's, the private network's.
pub fn addresses(local: (&str, bool)) -> Vec<OwnAddress> {
    let own = |adapter: &str, address: &str, prefix: u8, tunnel: bool| OwnAddress {
        adapter: adapter.into(),
        address: address.parse().unwrap(),
        prefix: Some(prefix),
        tunnel,
    };
    vec![
        own(local.0, "127.0.0.1", 8, local.1),
        own("en0", "192.168.1.20", 24, false),
        own("en0", "fe80::1c2b:3d4e:5f60:7182", 64, false),
        own("utun4", "100.101.102.103", 32, true),
        own("bridge100", "192.168.64.1", 24, false),
    ]
}

/// One plain request over TLS to the hub's link port: the answer's first line; none when the TLS fails.
pub async fn first_line(door: &str, config: Arc<rustls::ClientConfig>, request: &str) -> Option<String> {
    let tcp = TcpStream::connect(door).await.ok()?;
    let name = rustls::pki_types::ServerName::try_from("127.0.0.1").ok()?;
    let mut tls = tokio_rustls::TlsConnector::from(config).connect(name, tcp).await.ok()?;
    tls.write_all(request.as_bytes()).await.ok()?;
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), tls.read_to_end(&mut answer)).await;
    String::from_utf8_lossy(&answer).lines().next().map(str::to_string)
}
