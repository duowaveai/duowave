//! The notes' channel over the link (docs/plans/self-host.md, 2.1): the link carries no WebSocket, so a hub that reaches
//! this computer's keyboards over it hears them as lines of one long answer — the same frames as the socket's
//! (socket.rs), one JSON a line — and plays them by requests, each with its owner's token.
//!
//! The answer ends before the link's limit for one request (600 s): `renew` first, then the end. The hub asks again and
//! takes the owner over by its old token (`resume`, as a page's new socket does); the owner waits `LINGER` meanwhile, so
//! nothing is let go on the joint. A line `{"t":"ka"}` every `KEEP` says the channel is alive while nobody plays.
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use futures::Stream;
use serde_json::{json, Value};
use tokio::sync::{broadcast, mpsc};

use super::MidiService;
use crate::platform::http::Zone;

/// One answer's life: well within the link's 600 s for a request; `renew` `RENEW_BEFORE` before it.
pub const LIFETIME: Duration = Duration::from_secs(9 * 60);
pub const RENEW_BEFORE: Duration = Duration::from_secs(10);
/// A line this often while nothing else is said.
const KEEP: Duration = Duration::from_secs(20);
/// How often the channel asks whether the hub may still hear.
const CHECK: Duration = Duration::from_secs(2);

/// May the hub still hear: the home is still given the keyboard, from home (the route's own check, again).
pub type Still = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// The channel for `owner_package` (the centre's own, `@centre`): its lines, the owner detached when the hub stops
/// reading. Refused as a socket is: MIDI off, or full.
pub fn open(
    service: Arc<MidiService>,
    owner_package: &str,
    zone: Zone,
    still: Still,
) -> Result<impl Stream<Item = Result<Bytes, std::io::Error>>, String> {
    let (outbox, frames) = mpsc::channel::<Value>(256);
    let (owner, token) = service.attach(owner_package, zone, outbox)?;
    let (lines, read) = mpsc::channel::<Bytes>(256);
    tokio::spawn(serve(service, owner, token, still, frames, lines));
    Ok(futures::stream::unfold(read, |mut read| async move { read.recv().await.map(|line| (Ok(line), read)) }))
}

fn line(frame: &Value) -> Bytes {
    let mut text = serde_json::to_string(frame).unwrap_or_else(|_| "{}".into());
    text.push('\n');
    Bytes::from(text)
}

/// The channel's lines until its end or the hub's going; the owner left to linger, as a closed socket's.
async fn serve(
    service: Arc<MidiService>,
    owner: u64,
    token: String,
    still: Still,
    mut frames: mpsc::Receiver<Value>,
    lines: mpsc::Sender<Bytes>,
) {
    let mut heard = service.subscribe();
    let mut devices = service.device_changes();
    let hello = json!({ "t": "hello", "devices": service.devices(), "now": service.now_ms(), "token": token });
    if lines.send(line(&hello)).await.is_ok() {
        run(&service, owner, &still, &mut heard, &mut devices, &mut frames, &lines).await;
    }
    service.detach(owner);
}

async fn run(
    service: &Arc<MidiService>,
    owner: u64,
    still: &Still,
    heard: &mut broadcast::Receiver<super::Heard>,
    devices: &mut broadcast::Receiver<Vec<super::Device>>,
    frames: &mut mpsc::Receiver<Value>,
    lines: &mpsc::Sender<Bytes>,
) {
    let start = tokio::time::Instant::now();
    let mut keep = tokio::time::interval_at(start + KEEP, KEEP);
    let mut check = tokio::time::interval_at(start + CHECK, CHECK);
    let renew = tokio::time::sleep_until(start + LIFETIME - RENEW_BEFORE);
    let end = tokio::time::sleep_until(start + LIFETIME);
    tokio::pin!(renew, end);
    let mut renewed = false;
    let say = |frame: Value| async move { lines.send(line(&frame)).await.is_ok() };
    loop {
        let said = tokio::select! {
            event = heard.recv() => match event {
                Ok(event) if service.hears(owner, &event.port) => say(event.frame()).await,
                Ok(_) => true,
                Err(broadcast::error::RecvError::Lagged(lost)) => say(json!({ "t": "lost", "n": lost })).await,
                Err(broadcast::error::RecvError::Closed) => false,
            },
            list = devices.recv() => match list {
                Ok(list) => say(json!({ "t": "devices", "devices": list })).await,
                Err(_) => true,
            },
            frame = frames.recv() => match frame {
                Some(frame) => say(frame).await,
                None => false,
            },
            _ = check.tick() => match service.still(owner) {
                // Taken over by the hub's next answer: nothing of it here to let go.
                Err(_) => false,
                Ok(()) => match still() {
                    Ok(()) => true,
                    Err(why) => {
                        service.release(owner, &why);
                        let _ = say(json!({ "t": "why", "text": why, "end": true })).await;
                        false
                    }
                },
            },
            _ = keep.tick() => say(json!({ "t": "ka" })).await,
            _ = &mut renew, if !renewed => {
                renewed = true;
                say(json!({ "t": "renew" })).await
            }
            _ = &mut end => false,
            _ = lines.closed() => false,
        };
        if !said {
            return;
        }
    }
}

/// A frame the hub sent for the owner whose token it holds (`@centre`'s only): done, and the answer when it has one.
pub fn send(
    service: &Arc<MidiService>,
    owner_package: &str,
    token: &str,
    frame: &Value,
) -> Result<Option<Value>, String> {
    let owner = service.owner_of(owner_package, token).ok_or_else(|| crate::tr!(placement::previous_channel_is))?;
    Ok(super::socket::answer(service, owner, &frame.to_string()))
}

#[cfg(test)]
mod tests {
    use futures::StreamExt;

    use super::super::ports::{Fake, FakePorts};
    use super::*;

    async fn next(lines: &mut (impl Stream<Item = Result<Bytes, std::io::Error>> + Unpin)) -> Value {
        let line = tokio::time::timeout(Duration::from_secs(5), lines.next()).await.unwrap().unwrap().unwrap();
        assert!(line.ends_with(b"\n"));
        serde_json::from_slice(&line).unwrap()
    }

    /// The hub hears the keyboard as lines and plays it by requests with its token; a new answer takes the owner over
    /// by the old one's token, and a hub no longer given the keyboard is told why and the channel ends.
    #[tokio::test]
    async fn the_hub_hears_by_lines_and_plays_by_requests_with_its_token() {
        let fake = FakePorts::new();
        fake.plug("1", "Keys");
        let service = MidiService::new(Arc::new(Fake(fake.clone())), None, false);
        service.refresh();
        let allowed = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let still: Still = {
            let allowed = allowed.clone();
            Arc::new(move || match allowed.load(std::sync::atomic::Ordering::SeqCst) {
                true => Ok(()),
                false => Err("не дано".to_string()),
            })
        };
        let mut lines = Box::pin(open(service.clone(), super::super::CENTRE, Zone::Home, still.clone()).unwrap());
        let hello = next(&mut lines).await;
        assert_eq!(hello["t"], "hello");
        let token = hello["token"].as_str().unwrap().to_string();
        let centre = super::super::CENTRE;
        assert_eq!(
            send(&service, centre, &token, &json!({ "t": "listen", "d": "*" })).unwrap().unwrap()["t"],
            "listening"
        );
        assert!(fake.is_open("in-1"));
        assert_eq!(
            send(&service, centre, &token, &json!({ "t": "on", "d": "out-1", "n": 60, "v": 90 })).unwrap(),
            None
        );
        assert_eq!(fake.sent(), [("out-1".to_string(), vec![0x90, 60, 90])]);
        assert!(send(&service, centre, "not-a-token", &json!({ "t": "stop" })).is_err());
        assert!(send(&service, "teacher", &token, &json!({ "t": "stop" })).is_err(), "the centre's owner only");

        // A new answer: it takes the old owner over, which still listens.
        let mut again = Box::pin(open(service.clone(), centre, Zone::Home, still).unwrap());
        let fresh = next(&mut again).await["token"].as_str().unwrap().to_string();
        drop(lines);
        let resumed = send(&service, centre, &fresh, &json!({ "t": "resume", "token": token })).unwrap().unwrap();
        assert_eq!(resumed["t"], "resumed");
        assert!(fake.is_open("in-1"), "nothing let go on the joint");
        assert!(send(&service, centre, &token, &json!({ "t": "stop" })).is_err(), "the old token is gone");

        allowed.store(false, std::sync::atomic::Ordering::SeqCst);
        let told = loop {
            let frame = next(&mut again).await;
            if frame["t"] == "why" {
                break frame;
            }
        };
        assert_eq!((told["text"].as_str(), told["end"].as_bool()), (Some("не дано"), Some(true)));
        assert!(tokio::time::timeout(Duration::from_secs(5), again.next()).await.unwrap().is_none(), "ended");
    }
}
