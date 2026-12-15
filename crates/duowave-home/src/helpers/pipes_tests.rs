//! Pipes against docs/plans/self-host-server-spec.md, 0.3 and 0.10: the frames both ways, the windows and credits,
//! the half-close, the resets, a link that drops, ids with both top bits apart from `up`.

use std::sync::atomic::{AtomicBool, Ordering};

use futures::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

use super::super::link::{up_piece, WireSink};
use super::*;

/// A link's writer whose frames the test reads, as the relay would.
fn writer() -> (Out, futures::channel::mpsc::UnboundedReceiver<Wire>) {
    let (frames, read) = futures::channel::mpsc::unbounded::<Wire>();
    let sink: WireSink = Box::pin(frames.sink_map_err(|_| ()));
    (Out::start(sink), read)
}

/// The listener's side: the pipes the door took.
struct Door {
    wanted: AtomicBool,
    changes: watch::Sender<u64>,
    taken: mpsc::UnboundedSender<Pipe>,
    refuse: Option<Why>,
}

impl PipeDoor for Door {
    fn wanted(&self) -> bool {
        self.wanted.load(Ordering::SeqCst)
    }

    fn changes(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    fn take(&self, pipe: Pipe) -> Result<(), Box<Refused>> {
        if let Some(why) = self.refuse {
            return Err(Box::new(Refused { pipe, why }));
        }
        self.taken.send(pipe).map_err(|error| Box::new(Refused { pipe: error.0, why: Why::Off }))
    }
}

struct Relay {
    pipes: Arc<Pipes>,
    door: Arc<Door>,
    frames: futures::channel::mpsc::UnboundedReceiver<Wire>,
    taken: mpsc::UnboundedReceiver<Pipe>,
}

/// The relay's status of 0.2: `panel` with pipes of version 1.
fn status() -> Value {
    json!({ "contract": { "version": 4, "helper": { "id": "relay-1", "name": "DuoWave" }, "abilities": [{
        "id": "panel", "ready": true,
        "details": { "names": ["k3xq9m2pfa.hubs.example"], "pipes": 1, "window": 262144, "links": 1 }
    }], "link": 2 } })
}

fn relay_with(refuse: Option<Why>) -> Relay {
    let (out, frames) = writer();
    let (taken_tx, taken) = mpsc::unbounded_channel();
    let door =
        Arc::new(Door { wanted: AtomicBool::new(true), changes: watch::Sender::new(0), taken: taken_tx, refuse });
    let pipes = Pipes::new("cloud-1", out, door.clone());
    Relay { pipes, door, frames, taken }
}

impl Relay {
    /// The next frame the hub wrote.
    async fn next(&mut self) -> Wire {
        tokio::time::timeout(Duration::from_secs(5), self.frames.next()).await.expect("a frame in time").expect("open")
    }

    async fn next_json(&mut self) -> Value {
        match self.next().await {
            Wire::Text(text) => serde_json::from_str(&text).unwrap(),
            other => panic!("a text frame, not {other:?}"),
        }
    }

    async fn next_piece(&mut self) -> (u32, bool, Vec<u8>) {
        match self.next().await {
            Wire::Binary(bytes) => {
                let (id, end, data) = decode_chunk(&bytes).expect("a piece");
                (id, end, data.to_vec())
            }
            other => panic!("a piece, not {other:?}"),
        }
    }

    /// Nothing more written for a moment.
    async fn quiet(&mut self) {
        assert!(tokio::time::timeout(Duration::from_millis(100), self.frames.next()).await.is_err(), "nothing more");
    }

    /// Pipes on, as the relay's status allows.
    async fn on(&mut self) {
        self.pipes.say(Some(&status()));
        assert_eq!(self.next_json().await, json!({ "t": "pipes", "on": true, "window": WINDOW, "through": false }));
    }

    async fn open(&mut self, id: u32, kind: &str) -> Pipe {
        self.pipes.open(&json!({
            "t": "pipe", "id": id, "kind": kind, "from": "203.0.113.7:51234", "sni": "K3XQ9M2PFA.hubs.example.",
            "alpn": "http/1.1"
        }));
        tokio::time::timeout(Duration::from_secs(5), self.taken.recv()).await.unwrap().expect("the door took it")
    }
}

const FIRST: u32 = 0xC000_0001;

#[test]
fn the_pieces_of_the_vectors_and_the_ids_of_pipes() {
    assert_eq!(hex::encode(encode_chunk(FIRST, false, b"hello")), "c00000010068656c6c6f");
    assert_eq!(hex::encode(encode_chunk(FIRST, true, b"")), "c000000101");
    assert!(pipe_piece(&encode_chunk(FIRST, false, b"hello")));
    assert!(!pipe_piece(&encode_chunk(0x8000_0001, false, b"up")), "a helper's own request is no pipe's");
    assert!(up_piece(&encode_chunk(0x8000_0001, false, b"up")));
    assert!(!pipe_piece(&encode_chunk(7, false, b"req")) && !pipe_piece(&Bytes::new()));
    assert!(pipe_id(FIRST) && pipe_id(0xFFFF_FFFF) && !pipe_id(0x8000_0001) && !pipe_id(1));
    for why in [Why::Busy, Why::Off, Why::Limit, Why::Idle, Why::Stall, Why::Gone, Why::Protocol] {
        assert_eq!(Why::parse(why.as_str()), Some(why));
    }
}

#[tokio::test]
async fn says_pipes_on_once_and_off_with_every_open_pipe_reset() {
    let mut relay = relay_with(None);
    relay.pipes.say(None);
    relay.quiet().await;
    relay.pipes.say(Some(&json!({ "contract": { "version": 4, "abilities": [{ "id": "hearing", "ready": true }] } })));
    relay.quiet().await;
    relay.on().await;
    relay.pipes.say(Some(&status()));
    relay.quiet().await;
    let _pipe = relay.open(FIRST, "http").await;
    relay.door.wanted.store(false, Ordering::SeqCst);
    relay.pipes.say(Some(&status()));
    assert_eq!(relay.next_json().await, json!({ "t": "pipes", "on": false, "window": WINDOW, "through": false }));
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": FIRST, "why": "off" }));
    assert_eq!(relay.pipes.open_count(), 0);
    relay.pipes.open(&json!({ "t": "pipe", "id": FIRST + 1, "kind": "tls", "sni": "k3xq9m2pfa.hubs.example" }));
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": FIRST + 1, "why": "off" }));
}

#[tokio::test]
async fn carries_bytes_both_ways_and_ends_each_side_on_its_own() {
    let mut relay = relay_with(None);
    relay.on().await;
    let pipe = relay.open(FIRST, "http").await;
    assert_eq!(
        pipe.info,
        PipeInfo {
            entry: "cloud-1".into(),
            id: FIRST,
            kind: PipeKind::Http,
            from: Some("203.0.113.7:51234".parse().unwrap()),
            sni: "k3xq9m2pfa.hubs.example".into(),
            alpn: Some("http/1.1".into()),
            names: Arc::new(vec!["k3xq9m2pfa.hubs.example".into()]),
        }
    );
    let mut stream = pipe.stream;
    assert!(relay.pipes.feed(&encode_chunk(FIRST, false, b"hello")));
    let mut read = [0u8; 5];
    stream.read_exact(&mut read).await.unwrap();
    assert_eq!(&read, b"hello");
    stream.write_all(b"world").await.unwrap();
    assert_eq!(relay.next_piece().await, (FIRST, false, b"world".to_vec()));
    // The relay's client closed its side: the hub reads the end and may still write.
    assert!(relay.pipes.feed(&encode_chunk(FIRST, true, b"")));
    let mut rest = Vec::new();
    assert_eq!(stream.read_to_end(&mut rest).await.unwrap(), 0);
    stream.write_all(b"bye").await.unwrap();
    assert_eq!(relay.next_piece().await, (FIRST, false, b"bye".to_vec()));
    stream.shutdown().await.unwrap();
    assert_eq!(relay.next_piece().await, (FIRST, true, Vec::new()));
    assert_eq!(relay.pipes.open_count(), 0, "both ends: the pipe is done");
    drop(stream);
    relay.quiet().await;
    // Pieces of a pipe that is done are passed by.
    assert!(relay.pipes.feed(&encode_chunk(FIRST, false, b"late")));
    relay.quiet().await;
}

#[tokio::test]
async fn credits_the_relay_as_bytes_are_read_and_resets_a_pipe_over_its_window() {
    let mut relay = relay_with(None);
    relay.on().await;
    let mut stream = relay.open(FIRST, "tls").await.stream;
    let quarter = vec![7u8; WINDOW / 4];
    for piece in quarter.chunks(CHUNK) {
        assert!(relay.pipes.feed(&encode_chunk(FIRST, false, piece)));
    }
    relay.quiet().await;
    let mut read = vec![0u8; WINDOW / 4];
    stream.read_exact(&mut read).await.unwrap();
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-more", "id": FIRST, "bytes": WINDOW / 4 }));
    // A whole window not read yet, then one byte more: the pipe is reset.
    for piece in vec![1u8; WINDOW].chunks(CHUNK) {
        assert!(relay.pipes.feed(&encode_chunk(FIRST, false, piece)));
    }
    assert!(relay.pipes.feed(&encode_chunk(FIRST, false, b"x")));
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": FIRST, "why": "protocol" }));
    let error = stream.read(&mut [0u8; 8]).await.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::ConnectionReset);
}

#[tokio::test]
async fn writes_within_the_relays_credit_and_waits_for_more() {
    let mut relay = relay_with(None);
    relay.pipes.say(Some(&json!({ "contract": { "version": 4, "abilities": [{
        "id": "panel", "ready": true, "details": { "pipes": 1, "window": 16384 }
    }] } })));
    relay.next_json().await;
    let mut stream = relay.open(FIRST, "tls").await.stream;
    let big = vec![3u8; 20_000];
    let writing = tokio::spawn(async move {
        stream.write_all(&big).await.unwrap();
        stream
    });
    assert_eq!(relay.next_piece().await.2.len(), 16_384, "the relay's window, no more");
    relay.quiet().await;
    relay.pipes.more(&json!({ "t": "pipe-more", "id": FIRST, "bytes": 16384 }));
    assert_eq!(relay.next_piece().await.2.len(), 20_000 - 16_384);
    let _stream = writing.await.unwrap();
}

#[tokio::test]
async fn refuses_busy_off_and_protocol_pipes() {
    let mut relay = relay_with(None);
    relay.pipes.open(&json!({ "t": "pipe", "id": FIRST, "kind": "tls" }));
    assert_eq!(relay.next_json().await["why"], "off", "before the hub said on");
    relay.on().await;
    relay.pipes.open(&json!({ "t": "pipe", "id": 5, "kind": "tls" }));
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": 5, "why": "protocol" }));
    relay.pipes.open(&json!({ "t": "pipe", "id": FIRST, "kind": "udp" }));
    assert_eq!(relay.next_json().await["why"], "protocol");
    let mut open = Vec::new();
    for n in 0..OPEN_MAX as u32 {
        open.push(relay.open(FIRST + n, "http").await);
    }
    relay.pipes.open(&json!({ "t": "pipe", "id": FIRST + 100, "kind": "http" }));
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": FIRST + 100, "why": "busy" }));
    // The same id twice: both dropped.
    relay.pipes.open(&json!({ "t": "pipe", "id": FIRST, "kind": "http" }));
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": FIRST, "why": "protocol" }));
    assert_eq!(relay.pipes.open_count(), OPEN_MAX - 1);
    let mut refused = relay_with(Some(Why::Busy));
    refused.on().await;
    refused.pipes.open(&json!({ "t": "pipe", "id": FIRST, "kind": "http" }));
    assert_eq!(refused.next_json().await, json!({ "t": "pipe-reset", "id": FIRST, "why": "busy" }));
    refused.quiet().await;
}

#[tokio::test]
async fn a_reset_either_way_a_dropped_stream_and_a_dropped_link_end_the_pipe() {
    let mut relay = relay_with(None);
    relay.on().await;
    let mut first = relay.open(FIRST, "http").await.stream;
    relay.pipes.reset_by_relay(&json!({ "t": "pipe-reset", "id": FIRST, "why": "limit" }));
    assert_eq!(first.read(&mut [0u8; 4]).await.unwrap_err().kind(), io::ErrorKind::ConnectionReset);
    assert!(first.write_all(b"x").await.is_err());
    drop(first);
    relay.quiet().await;
    let second = relay.open(FIRST + 1, "http").await.stream;
    drop(second);
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": FIRST + 1, "why": "gone" }));
    let handle = {
        let third = relay.open(FIRST + 2, "tls").await.stream;
        let handle = third.handle();
        handle.reset(Why::Off);
        drop(third);
        handle
    };
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": FIRST + 2, "why": "off" }));
    relay.quiet().await;
    drop(handle);
    let mut fourth = relay.open(FIRST + 3, "http").await.stream;
    relay.pipes.fail_all();
    assert_eq!(fourth.read(&mut [0u8; 4]).await.unwrap_err().kind(), io::ErrorKind::ConnectionAborted);
    assert!(fourth.write_all(b"x").await.is_err());
    drop(fourth);
    relay.quiet().await;
}

#[tokio::test(start_paused = true)]
async fn a_writer_without_credit_stalls_and_a_silent_pipe_goes_idle() {
    let mut relay = relay_with(None);
    relay.pipes.say(Some(&json!({ "contract": { "version": 4, "abilities": [{
        "id": "panel", "ready": true, "details": { "pipes": 1, "window": 16384 }
    }] } })));
    relay.next_json().await;
    let mut waiting = relay.open(FIRST, "tls").await.stream;
    let _idle = relay.open(FIRST + 1, "tls").await.stream;
    let writing = tokio::spawn(async move { waiting.write_all(&vec![0u8; 20_000]).await });
    relay.next_piece().await;
    tokio::time::sleep(STALL + Duration::from_secs(1)).await;
    relay.pipes.sweep();
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": FIRST, "why": "stall" }));
    assert_eq!(writing.await.unwrap().unwrap_err().kind(), io::ErrorKind::TimedOut);
    tokio::time::sleep(IDLE).await;
    relay.pipes.sweep();
    assert_eq!(relay.next_json().await, json!({ "t": "pipe-reset", "id": FIRST + 1, "why": "idle" }));
}
