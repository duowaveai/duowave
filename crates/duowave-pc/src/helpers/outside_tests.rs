//! The outside listener over a link's pipes, the relay played by the test: a browser's request in an `http` pipe, our
//! app's in a `tls` pipe ended with the hub's outside key, any other ALPN refused with `off`, the key kept.

use std::sync::Mutex;

use axum::extract::Extension;
use axum::http::HeaderMap;
use axum::routing::get;
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::watch;

use super::super::link::{client_config, decode_chunk, encode_chunk, Out, Pinned, Wire, WireSink};
use super::super::pipes::{PipeDoor, Pipes, Refused};
use super::*;
use crate::secrets::SecretsService;

const NAME: &str = "k3xq9m2pfa.hubs.example";

/// The door straight to the listener, as `OutsideDoor` is while «Внешний пульт» is on.
struct ToListener(mpsc::Sender<Pipe>, watch::Sender<u64>);

impl PipeDoor for ToListener {
    fn wanted(&self) -> bool {
        true
    }

    fn changes(&self) -> watch::Receiver<u64> {
        self.1.subscribe()
    }

    fn take(&self, pipe: Pipe) -> Result<(), Box<Refused>> {
        self.0.try_send(pipe).map_err(|error| Box::new(Refused { pipe: error.into_inner(), why: Why::Busy }))
    }
}

/// What a request through the relay sees of itself.
async fn who(
    Extension(origin): Extension<RelayOrigin>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> String {
    let host = headers.get("host").and_then(|host| host.to_str().ok()).unwrap_or("");
    let from = origin.from.map(|from| from.to_string()).unwrap_or_default();
    format!("{} {from} edge={} names={:?} peer={peer} host={host}", origin.entry, origin.edge, origin.names)
}

/// A hub's link to the relay with its pipes served, and the relay's side: the pipes' bytes to the clients, the
/// control frames kept.
struct Relay {
    pipes: Arc<Pipes>,
    told: Arc<Mutex<Vec<Value>>>,
    clients: Arc<Mutex<std::collections::HashMap<u32, tokio::io::WriteHalf<DuplexStream>>>>,
    fingerprint: [u8; 32],
    _stop: tokio_util::sync::DropGuard,
}

async fn relay() -> Relay {
    let db = Arc::new(crate::storage::Db::memory());
    let secrets = SecretsService::new(db, None).unwrap();
    let (tls, fingerprint) = outside_tls(&secrets).unwrap();
    let (way, taken) = mpsc::channel(WAITING);
    let stop = tokio_util::sync::CancellationToken::new();
    let router = Router::new().route("/who", get(who));
    tokio::spawn(serve(router, taken, tls, stop.clone().cancelled_owned()));
    let (frames, mut read) = futures::channel::mpsc::unbounded::<Wire>();
    let sink: WireSink = Box::pin(frames.sink_map_err(|_| ()));
    let pipes = Pipes::new("cloud-1", Out::start(sink), Arc::new(ToListener(way, watch::Sender::new(0))));
    pipes.say(Some(&json!({ "contract": { "version": 4, "abilities": [{ "id": "panel", "ready": true,
        "details": { "names": [NAME], "pipes": 1, "window": 262144, "links": 1 } }] } })));
    let told = Arc::new(Mutex::new(Vec::new()));
    let clients: Arc<Mutex<std::collections::HashMap<u32, tokio::io::WriteHalf<DuplexStream>>>> = Arc::default();
    let (told_in, clients_in) = (told.clone(), clients.clone());
    tokio::spawn(async move {
        while let Some(wire) = read.next().await {
            match wire {
                Wire::Text(text) => {
                    let told: Value = serde_json::from_str(&text).unwrap();
                    // A reset pipe: the relay closes its client's connection.
                    if told["t"] == "pipe-reset" {
                        let id = told["id"].as_u64().unwrap_or_default() as u32;
                        let writer = clients_in.lock().unwrap().remove(&id);
                        if let Some(mut writer) = writer {
                            let _ = writer.shutdown().await;
                        }
                    }
                    told_in.lock().unwrap().push(told);
                }
                Wire::Binary(bytes) => {
                    let (id, end, data) = decode_chunk(&bytes).unwrap();
                    let writer = clients_in.lock().unwrap().remove(&id);
                    let Some(mut writer) = writer else { continue };
                    let _ = writer.write_all(&data).await;
                    if end {
                        let _ = writer.shutdown().await;
                    } else {
                        clients_in.lock().unwrap().insert(id, writer);
                    }
                }
                _ => {}
            }
        }
    });
    Relay { pipes, told, clients, fingerprint, _stop: stop.drop_guard() }
}

impl Relay {
    /// A client's connection through the relay as pipe `id` of `kind`: its end of the bytes.
    fn client(&self, id: u32, kind: &str) -> DuplexStream {
        let (client, relay_end) = tokio::io::duplex(256 * 1024);
        let (mut from_client, to_client) = tokio::io::split(relay_end);
        self.clients.lock().unwrap().insert(id, to_client);
        self.pipes.open(&json!({
            "t": "pipe", "id": id, "kind": kind, "from": "203.0.113.7:51234", "sni": NAME, "alpn": "http/1.1"
        }));
        let pipes = self.pipes.clone();
        tokio::spawn(async move {
            let mut buffer = vec![0u8; 16 * 1024];
            loop {
                match from_client.read(&mut buffer).await {
                    Ok(0) | Err(_) => {
                        pipes.feed(&encode_chunk(id, true, b""));
                        return;
                    }
                    Ok(n) => {
                        pipes.feed(&encode_chunk(id, false, &buffer[..n]));
                    }
                }
            }
        });
        client
    }

    fn told(&self) -> Vec<Value> {
        self.told.lock().unwrap().clone()
    }
}

async fn ask(mut connection: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin) -> String {
    let request = format!("GET /who HTTP/1.1\r\nHost: {NAME}\r\nConnection: close\r\n\r\n");
    connection.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), connection.read_to_end(&mut answer)).await.unwrap().unwrap();
    String::from_utf8(answer).unwrap()
}

#[tokio::test]
async fn a_browsers_request_in_an_http_pipe_is_served_with_its_origin() {
    let relay = relay().await;
    let answer = ask(relay.client(0xC000_0001, "http")).await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(
        answer.ends_with(&format!("cloud-1 203.0.113.7:51234 edge=true names=[\"{NAME}\"] peer=0.0.0.0:0 host={NAME}")),
        "{answer}"
    );
}

#[tokio::test]
async fn our_apps_tls_ends_at_the_hub_with_its_outside_key_and_other_alpn_is_off() {
    let relay = relay().await;
    let mut config = (*client_config(Some(Pinned::new(relay.fingerprint)), false).unwrap()).clone();
    config.alpn_protocols = vec![APP_ALPN.to_vec()];
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config.clone()));
    let name = rustls::pki_types::ServerName::try_from(NAME).unwrap();
    let handshake = connector.connect(name.clone(), relay.client(0xC000_0002, "tls"));
    let tls = tokio::time::timeout(Duration::from_secs(5), handshake).await.unwrap().expect("the handshake");
    let answer = ask(tls).await;
    assert!(answer.starts_with("HTTP/1.1 200") && answer.contains(" edge=false "), "{answer}");

    config.alpn_protocols = vec![b"acme-tls/1".to_vec()];
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
    let refused = connector.connect(name, relay.client(0xC000_0003, "tls"));
    assert!(tokio::time::timeout(Duration::from_secs(5), refused).await.unwrap().is_err());
    for _ in 0..100 {
        if relay.told().iter().any(|told| told["t"] == "pipe-reset" && told["id"] == 0xC000_0003u32) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let reset: Vec<Value> = relay.told().into_iter().filter(|told| told["id"] == 0xC000_0003u32).collect();
    assert_eq!(reset, [json!({ "t": "pipe-reset", "id": 0xC000_0003u32, "why": "off" })]);
}

#[test]
fn the_outside_key_is_made_once_and_kept() {
    let db = Arc::new(crate::storage::Db::memory());
    let secrets = SecretsService::new(db, None).unwrap();
    let (_, first) = outside_tls(&secrets).unwrap();
    let (config, again) = outside_tls(&secrets).unwrap();
    assert_eq!(first, again);
    assert_eq!(config.alpn_protocols, [APP_ALPN.to_vec()]);
    assert!(secrets.get(OUTSIDE_TLS).is_some() && secrets.get(super::super::link_serve::TLS_SECRET).is_none());
}
