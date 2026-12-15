//! The relay as a helper (docs/plans/self-host-stage3.md, 2.1): one relay carries the panel and never on a station, its
//! pipes go to the outside listener only while «Внешний пульт» is on, its names and a second link of the home at it are
//! events, and the second link is told to the admins once.

use std::sync::Mutex;

use futures::SinkExt;

use super::link::{Out, Wire, WireSink};
use super::pipes::Pipes;
use super::tests::{contract, station_with, Station};
use super::*;
use crate::settings::definitions::HelperPin;

const NAME: &str = "k3xq9m2pfa.hubs.example";

/// The relay's status of 0.2: `panel`, with this home's names and links at it.
fn relay(links: u32, names: &[&str]) -> Value {
    json!({ "version": "relay 0.1.0", "contract": {
        "version": 4,
        "helper": { "id": "relay-7f3a9c2e41b0", "name": "DuoWave" },
        "abilities": [{ "id": "panel", "ready": true,
            "details": { "names": names, "pipes": 1, "window": 262144, "links": links } }],
        "link": 2
    } })
}

/// A hub on a computer.
fn computer() -> Station {
    station_with(&[("DUOWAVE_ROLE", "pc")], false)
}

/// A link's news of the entry, as its link tells it.
fn seen(hub: &Station, id: &str, status: Value) {
    let entry = hub.helpers.entry(id).expect("listed");
    hub.helpers.remote(&entry).expect("its key");
    hub.helpers.on_link(id, LinkNews::Status(status));
}

fn writer() -> (Out, futures::channel::mpsc::UnboundedReceiver<Wire>) {
    let (frames, read) = futures::channel::mpsc::unbounded::<Wire>();
    let sink: WireSink = Box::pin(frames.sink_map_err(|_| ()));
    (Out::start(sink), read)
}

/// The `outside.name` events written, as their data.
fn outside_events(hub: &Station) -> Vec<Value> {
    crate::course::flush(&hub.db);
    hub.db
        .with(|c| {
            let mut rows = c.prepare("SELECT data FROM course_events WHERE kind = 'outside.name' ORDER BY id")?;
            let data = rows.query_map([], |row| row.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>();
            data
        })
        .unwrap()
        .iter()
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

#[derive(Default)]
struct Told(Mutex<Vec<(String, String, String)>>);

impl AdminNotices for Told {
    fn tell_admins(&self, key: &str, idem: &str, text: &str) {
        self.0.lock().unwrap().push((key.into(), idem.into(), text.into()));
    }
}

async fn until(what: &str, check: impl Fn() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{what}: not in time");
}

#[tokio::test]
async fn one_relay_carries_the_panel_and_a_hub_on_a_station_takes_none() {
    let pin = HelperPin { sha256: Some("ab".repeat(32)), public: None, since: String::new() };
    let ours = HelperIdentity { id: "relay-7f3a9c2e41b0".into(), name: "DuoWave".into() };
    let another = HelperIdentity { id: "relay-0d1e2f3a4b5c".into(), name: "DuoWave".into() };
    let words = |result: Result<(), ApiError>| result.map_err(|error| (error.status.as_u16(), error.message));

    let station = station_with(&[], false);
    let (status, words_of) = words(station.helpers.pair_check(None)(&ours, &pin, &relay(1, &[NAME]))).unwrap_err();
    assert_eq!(status, 409);
    assert!(words_of.contains("на колонке"), "{words_of}");
    let turbo = contract("turbo-1", &[("hearing", true)]);
    assert!(station.helpers.pair_check(None)(&ours, &pin, &turbo).is_ok(), "a helper that is no relay");
    station.put("cloud-1", "https://relay.example", HelperKind::Cloud);
    assert!(station.helpers.pipe_door(&station.helpers.entry("cloud-1").unwrap()).is_none(), "no pipes asked for");

    let hub = computer();
    assert!(hub.helpers.pair_check(None)(&ours, &pin, &relay(1, &[NAME])).is_ok(), "the first relay");
    hub.put("own-t", "https://192.0.2.10:7781", HelperKind::Own);
    seen(&hub, "own-t", turbo.clone());
    hub.put("cloud-1", "https://relay.example", HelperKind::Cloud);
    hub.helpers
        .write(None, |list| {
            list[1].helper_id = Some(ours.id.clone());
            Ok(Some(()))
        })
        .unwrap();
    assert_eq!(hub.helpers.outside_relay(), None, "not read yet");
    seen(&hub, "cloud-1", relay(1, &[NAME]));
    assert_eq!(hub.helpers.outside_relay().as_deref(), Some("cloud-1"), "the Турбо before it is no relay");
    let (status, words_of) = words(hub.helpers.pair_check(None)(&another, &pin, &relay(1, &[NAME]))).unwrap_err();
    assert_eq!(status, 409);
    assert!(words_of.contains("«Турбо cloud-1»"), "{words_of}");
    assert!(hub.helpers.pair_check(None)(&another, &pin, &turbo).is_ok(), "a Турбо is no second relay");
    assert!(hub.helpers.pair_check(Some("cloud-1".into()))(&another, &pin, &relay(1, &[NAME])).is_ok(), "in its place");
    hub.change("cloud-1", Change { enabled: Some(false), ..Change::default() });
    assert_eq!(hub.helpers.outside_relay(), None, "switched off: no relay carries the panel");
}

#[tokio::test]
async fn a_relay_is_asked_for_only_by_a_hub_on_a_computer_without_one() {
    // Before the trip to the DuoWave site for a key: a station never carries the panel.
    let station = station_with(&[], false);
    let refused = station.helpers.relay_wanted().unwrap_err();
    assert_eq!(refused.status.as_u16(), 409);
    assert!(refused.message.contains("на колонке"), "{}", refused.message);

    let hub = computer();
    assert!(hub.helpers.relay_wanted().is_ok(), "no relay yet");
    hub.put("own-t", "https://192.0.2.10:7781", HelperKind::Own);
    seen(&hub, "own-t", contract("turbo-1", &[("hearing", true)]));
    assert!(hub.helpers.relay_wanted().is_ok(), "a Турбо is no relay");
    hub.put("cloud-1", "https://relay.example", HelperKind::Cloud);
    seen(&hub, "cloud-1", relay(1, &[NAME]));
    let refused = hub.helpers.relay_wanted().unwrap_err();
    assert_eq!(refused.status.as_u16(), 409);
    assert!(refused.message.contains("«Турбо cloud-1»"), "{}", refused.message);
    // Switched off, it is still the home's one relay: remove it first.
    hub.change("cloud-1", Change { enabled: Some(false), ..Change::default() });
    assert!(hub.helpers.relay_wanted().is_err(), "a relay switched off is still listed");
}

/// The relay is told apart from a Турбо by its status (it serves `panel`), on or off: its view is marked for the panel's
/// window of its own, and the hub never moves to it (home/hub_move.rs asks `is_relay`).
#[tokio::test]
async fn the_relay_is_told_apart_from_a_turbo_on_or_off() {
    let hub = computer();
    hub.put("own-t", "https://192.0.2.10:7781", HelperKind::Own);
    seen(&hub, "own-t", contract("turbo-1", &[("hearing", true)]));
    hub.put("cloud-1", "https://relay.example", HelperKind::Cloud);
    assert!(!hub.helpers.is_relay("cloud-1"), "nothing said yet: not a relay");
    seen(&hub, "cloud-1", relay(1, &[NAME]));
    let marked = |hub: &Station| -> Vec<(String, bool)> {
        hub.helpers.views().into_iter().filter(|view| !view.builtin).map(|view| (view.id, view.relay)).collect()
    };
    assert_eq!(marked(&hub), [("own-t".to_string(), false), ("cloud-1".to_string(), true)]);
    assert!(hub.helpers.is_relay("cloud-1") && !hub.helpers.is_relay("own-t") && !hub.helpers.is_relay("gone"));
    let json = serde_json::to_value(hub.helpers.views()).unwrap();
    let of = |id: &str| json.as_array().unwrap().iter().find(|view| view["id"] == id).cloned().unwrap();
    assert_eq!(of("cloud-1")["relay"], json!(true));
    assert!(of("own-t").get("relay").is_none(), "a Турбо's view says nothing of it");
    hub.change("cloud-1", Change { enabled: Some(false), ..Change::default() });
    assert!(hub.helpers.is_relay("cloud-1"), "switched off, it is still the relay");
}

#[test]
fn a_relay_key_is_taken_as_the_site_shows_it_and_a_person_pastes_it() {
    let key = super::link::ConnectionKey::from_bytes([7; 16]);
    let shown = key.shown();
    for pasted in [shown.clone(), shown.replace('-', ""), format!("  {}\n", shown.to_lowercase())] {
        assert_eq!(super::routes::relay_key(&pasted).unwrap().bytes(), key.bytes(), "{pasted:?}");
    }
    for wrong in ["", "ABCDE-FGHJK", "https://relay.duowave.app", &format!("{shown}X")] {
        let refused = super::routes::relay_key(wrong).unwrap_err();
        assert_eq!(refused.status.as_u16(), 400, "{wrong:?}");
        assert!(refused.message.contains("Ключ с сайта"), "{}", refused.message);
    }
}

#[tokio::test]
async fn the_relays_pipes_go_to_the_listener_only_while_the_switch_is_on() {
    let hub = computer();
    hub.put("home-t", "http://192.168.1.20:7780", HelperKind::Home);
    hub.put("own-t", "https://192.0.2.10:7781", HelperKind::Own);
    hub.put("cloud-1", "https://relay.example", HelperKind::Cloud);
    seen(&hub, "own-t", contract("turbo-1", &[("hearing", true)]));
    seen(&hub, "cloud-1", relay(1, &[NAME]));
    let door = |id: &str| hub.helpers.pipe_door(&hub.helpers.entry(id).unwrap());
    assert!(door("home-t").is_none(), "a helper at home carries no pipes");
    let (relay_door, turbo_door) = (door("cloud-1").unwrap(), door("own-t").unwrap());
    let mut changes = relay_door.changes();
    changes.borrow_and_update();
    assert!(!relay_door.wanted(), "no listener, the switch off");
    let (way, mut taken) = mpsc::channel(4);
    hub.helpers.attach_outside(way);
    assert!(changes.has_changed().unwrap(), "the link hears of the listener");
    changes.borrow_and_update();
    assert!(!relay_door.wanted(), "the switch off");

    hub.settings.set(&OUTSIDE_PANEL, &true, None).unwrap();
    until("the switch followed", || relay_door.wanted()).await;
    assert!(hub.helpers.outside_on() && changes.has_changed().unwrap());
    assert!(!turbo_door.wanted(), "a Турбо is no relay");
    let (out, _frames) = writer();
    let pipes = Pipes::new("cloud-1", out, relay_door.clone());
    pipes.say(Some(&relay(1, &[NAME])));
    assert!(pipes.on());
    pipes.open(&json!({ "t": "pipe", "id": 0xC000_0001u32, "kind": "http", "sni": NAME }));
    let pipe = taken.try_recv().expect("the listener took it");
    assert_eq!((pipe.info.entry.as_str(), pipe.info.sni.as_str()), ("cloud-1", NAME));

    hub.settings.set(&OUTSIDE_PANEL, &false, None).unwrap();
    until("the switch followed", || !relay_door.wanted()).await;
    pipes.say(Some(&relay(1, &[NAME])));
    assert!(!pipes.on() && pipes.open_count() == 0, "off: every pipe reset");
    // «Только дома» keeps the relay out: its link stops, and its pipes with it.
    hub.settings.set(&OUTSIDE_PANEL, &true, None).unwrap();
    until("the switch followed", || relay_door.wanted()).await;
    hub.helpers.set_away(Away::Home, None).unwrap();
    assert!(!relay_door.wanted());
    let view = hub.helpers.outside_view().expect("the relay");
    assert!(view.kept_out && !view.carries && view.details.name() == Some(NAME), "{view:?}");
    hub.helpers.set_away(Away::Any, None).unwrap();
    assert!(relay_door.wanted());
    // A listener gone takes nothing.
    drop(taken);
    pipes.say(Some(&relay(1, &[NAME])));
    pipes.open(&json!({ "t": "pipe", "id": 0xC000_0002u32, "kind": "http", "sni": NAME }));
    assert_eq!(pipes.open_count(), 0, "a listener gone takes nothing");
}

#[tokio::test(start_paused = true)]
async fn a_second_link_of_the_home_at_the_relay_is_told_to_the_admins_once_it_outlives_its_grace() {
    let hub = computer();
    let told = Arc::new(Told::default());
    hub.helpers.set_notices(told.clone());
    hub.put("cloud-1", "https://relay.example", HelperKind::Cloud);
    seen(&hub, "cloud-1", relay(1, &[NAME]));
    // The hub's own link from before a reconnect: gone within the grace, nothing told.
    seen(&hub, "cloud-1", relay(2, &[NAME]));
    tokio::time::sleep(Duration::from_secs(30)).await;
    seen(&hub, "cloud-1", relay(1, &[NAME]));
    tokio::time::sleep(SECOND_LINK_GRACE).await;
    assert!(told.0.lock().unwrap().is_empty());
    // Someone else's: told after its grace, once.
    seen(&hub, "cloud-1", relay(2, &[NAME]));
    tokio::time::sleep(SECOND_LINK_GRACE + Duration::from_secs(1)).await;
    seen(&hub, "cloud-1", relay(2, &[NAME]));
    tokio::time::sleep(SECOND_LINK_GRACE + Duration::from_secs(1)).await;
    let notices = told.0.lock().unwrap().clone();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!((notices[0].0.as_str(), notices[0].1.as_str()), ("outside", "second-link:cloud-1"));
    assert!(notices[0].2.contains("«Турбо cloud-1»"), "{}", notices[0].2);
    // A name the relay gave anew is an event; the first names of a run are only kept.
    seen(&hub, "cloud-1", relay(1, &["p7w2n4b8xq.hubs.example"]));
    seen(&hub, "cloud-1", relay(1, &[]));
    let events = outside_events(&hub);
    let changes: Vec<&str> = events.iter().map(|event| event["change"].as_str().unwrap()).collect();
    assert_eq!(changes, ["second_link", "given", "removed"], "{events:?}");
    assert_eq!(events[0]["links"], 2);
    assert_eq!(events[1]["name"], "p7w2n4b8xq.hubs.example");
    // After the second link went, a new one is told again.
    seen(&hub, "cloud-1", relay(2, &[NAME]));
    tokio::time::sleep(SECOND_LINK_GRACE + Duration::from_secs(1)).await;
    assert_eq!(told.0.lock().unwrap().len(), 2);
}
