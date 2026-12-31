//! «Обновления» of the whole home (`updates/home`) with a hub on each side: the list and its rights, «Обновить всё» asked
//! of a Mac the test plays (helpers_computer.rs), what a sleeping one gets later, the switch of the speaker. The order
//! and every state: crates/duowave-home/src/updates/home/tests.rs.

use std::sync::Arc;

use axum::http::StatusCode;
use serde_json::{json, Value};

use super::helpers_computer::{asleep, awake, events, hub_with, mac, until, Mac};
use super::home_character::{key, send};
use crate::app::App;
use crate::course::kinds;
use crate::platform::http::Provides;
use crate::settings::definitions::{StationSelf, COMPUTERS_WAITING, HOME_UPDATE, STATION_SELF};
use crate::updates::home::step;

const LIST: &str = "/api/v1/home/updates";
const INSTALL: &str = "/api/v1/home/updates/install";
const NEW: &str = "99.0.0";

/// The speaker as the Mac that updates it says it.
fn kitchen(plan: Value) -> Value {
    json!([{
        "key": "kitchen-key", "device": "kitchen", "version": crate::VERSION, "plan": plan, "updating": false,
        "reachable": true, "auto": false,
    }])
}

/// The hub on the speaker «Кухня», which the Mac gives its version to.
async fn speaker_hub(mac: &Arc<Mac>) -> (Arc<App>, String) {
    *mac.version.lock().unwrap() = crate::VERSION.into();
    let (app, id) = hub_with(mac, &[("DUOWAVE_ROLE", "station"), ("DUOWAVE_MANAGED", "pc")]).await;
    let me = StationSelf { device: Some("kitchen".into()), name: Some("Кухня".into()) };
    app.settings.set(&STATION_SELF, &me, None).unwrap();
    // Its models were read once: what it says of its speakers is kept beside them for when it sleeps.
    send(&app, "GET", &format!("/api/v1/helpers/{id}/computer"), &key(&app, &["*"]), Value::Null).await;
    (app, id)
}

async fn one_step(app: &Arc<App>) -> Option<std::time::Duration> {
    step(&app.provide(), &app.provide()).await
}

/// The rows as `[name, state, stage, percent]`.
fn rows(view: &Value) -> Value {
    let row = |device: &Value| json!([device["kind"], device["state"], device["stage"], device["percent"]]);
    view["devices"].as_array().unwrap().iter().map(row).collect()
}

#[tokio::test]
async fn a_speakers_hub_updates_its_mac_first_and_then_takes_the_version_from_it() {
    let mac = mac().await;
    let (app, id) = speaker_hub(&mac).await;
    let (viewer, owner) = (key(&app, &["station.view"]), key(&app, &["*"]));
    *mac.speakers.lock().unwrap() = kitchen(Value::Null);
    let (status, view) = send(&app, "GET", LIST, &viewer, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(rows(&view), json!([["computer", "fresh", null, null], ["speaker", "fresh", null, null]]));
    assert_eq!(view["devices"][1]["id"], "station:kitchen", "{view}");
    // Whoever may only look starts nothing, and with nothing new there is nothing to start.
    for (method, uri) in [("POST", INSTALL), ("DELETE", INSTALL), ("POST", "/api/v1/home/updates/check")] {
        let (status, _) = send(&app, method, uri, &viewer, json!({})).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let (status, _) = send(&app, "POST", INSTALL, &owner, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(one_step(&app).await, None, "nothing goes");

    *mac.offer.lock().unwrap() = Some(NEW.into());
    *mac.speakers.lock().unwrap() = kitchen(json!({ "way": "computerFirst", "version": NEW }));
    let (_, view) = send(&app, "POST", "/api/v1/home/updates/check", &owner, json!({})).await;
    assert_eq!((&view["version"], rows(&view)[1][1].clone()), (&json!(NEW), json!("new")), "{view}");
    assert_eq!(view["devices"][1]["giver"], view["devices"][0]["id"]);

    let (status, view) = send(&app, "POST", INSTALL, &owner, json!({})).await;
    assert_eq!((status, &view["run"]), (StatusCode::OK, &json!({ "done": 0, "total": 2 })), "{view}");
    assert!(one_step(&app).await.is_some());
    let asked = mac.asked().pop().unwrap();
    assert_eq!(
        (asked.0.as_str(), &asked.1["what"], &asked.1["version"]),
        ("POST /update", &json!("self"), &json!(NEW))
    );
    assert!(one_step(&app).await.is_some());
    assert_eq!(mac.asked().len(), 1, "asked once");
    // Its own page says the same.
    let waits = app.settings.get(&COMPUTERS_WAITING, None).unwrap();
    assert!(waits.values().all(|waits| waits.update.as_ref().unwrap().given.is_some()));

    // It starts again: not asleep. Back as the new version, it is asked to give it to the speaker.
    asleep(&app, &mac, &id).await;
    one_step(&app).await;
    let (_, view) = send(&app, "GET", LIST, &viewer, Value::Null).await;
    assert_eq!(rows(&view)[0], json!(["computer", "going", "restart", null]), "{view}");
    *mac.version.lock().unwrap() = NEW.into();
    *mac.offer.lock().unwrap() = None;
    *mac.speakers.lock().unwrap() = kitchen(json!({ "way": "send", "version": NEW }));
    awake(&app, &mac, &id).await;
    one_step(&app).await;
    let asked = mac.asked().pop().unwrap().1;
    assert_eq!((&asked["what"], &asked["speaker"]), (&json!("all"), &json!("kitchen-key")));

    let mut sends = kitchen(json!({ "way": "send", "version": NEW }));
    sends[0]["updating"] = json!(true);
    sends[0]["sent"] = json!(64);
    *mac.speakers.lock().unwrap() = sends.clone();
    one_step(&app).await;
    let (_, view) = send(&app, "GET", LIST, &viewer, Value::Null).await;
    assert_eq!(rows(&view), json!([["computer", "done", null, null], ["speaker", "going", "send", 64]]), "{view}");
    assert_eq!(view["run"], json!({ "done": 1, "total": 2 }));

    // The speaker's part does not go: why is in the Mac's own words, and what is done stays done.
    sends[0]["updating"] = json!(false);
    sends[0]["error"] = json!("Колонка вернулась к прежней версии.");
    *mac.speakers.lock().unwrap() = sends;
    assert_eq!(one_step(&app).await, None, "over");
    let (_, view) = send(&app, "GET", LIST, &viewer, Value::Null).await;
    assert_eq!((&view["run"], rows(&view)[0][1].clone()), (&Value::Null, json!("fresh")), "{view}");
    let speaker = &view["devices"][1];
    assert_eq!((&speaker["state"], &speaker["why"]), (&json!("failed"), &json!("Колонка вернулась к прежней версии.")));

    let told = events(&app, kinds::HOME_UPDATE);
    let outcomes: Vec<&Value> = told.iter().map(|event| &event["outcome"]).collect();
    assert_eq!(outcomes, [&json!("started"), &json!("failed")], "{told:?}");
    assert_eq!(told[1]["devices"][0]["outcome"], "done");
}

#[tokio::test]
async fn a_sleeping_mac_is_updated_at_its_return_and_can_be_called_off() {
    let mac = mac().await;
    let (app, id) = speaker_hub(&mac).await;
    let owner = key(&app, &["*"]);
    *mac.offer.lock().unwrap() = Some(NEW.into());
    *mac.speakers.lock().unwrap() = kitchen(json!({ "way": "computerFirst", "version": NEW }));
    // Which speaker it updates is known from when it was here.
    send(&app, "GET", LIST, &owner, Value::Null).await;
    asleep(&app, &mac, &id).await;

    // Nobody awake has heard of the new version, so nothing is on offer.
    one_step(&app).await;
    let (_, view) = send(&app, "POST", "/api/v1/home/updates/check", &owner, json!({})).await;
    assert_eq!(rows(&view), json!([["computer", "asleep", null, null], ["speaker", "fresh", null, null]]), "{view}");
    assert_eq!(view["devices"][1]["giver"], view["devices"][0]["id"], "{view}");

    // «Обновить» on its own page waits for it, and the list says so.
    let (status, _) = send(&app, "POST", &format!("/api/v1/helpers/{id}/computer/update"), &owner, json!({})).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (_, view) = send(&app, "POST", "/api/v1/home/updates/check", &owner, json!({})).await;
    assert_eq!(view["devices"][0]["later"], true, "{view}");
    app.helpers.call_off_left(&id).unwrap();

    awake(&app, &mac, &id).await;
    let (status, _) = send(&app, "POST", INSTALL, &owner, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    asleep(&app, &mac, &id).await;
    // The run knows the version: the Mac's update is left for it, the speaker waits.
    assert!(one_step(&app).await.is_some());
    let left = || app.settings.get(&COMPUTERS_WAITING, None).unwrap_or_default().values().any(|w| w.update.is_some());
    assert!(left() && mac.asked().is_empty());
    let (_, view) = send(&app, "GET", LIST, &owner, Value::Null).await;
    assert_eq!(rows(&view), json!([["computer", "asleep", null, null], ["speaker", "waits", null, null]]), "{view}");
    assert_eq!(view["devices"][0]["to"], NEW, "{view}");

    let (_, view) = send(&app, "DELETE", INSTALL, &owner, Value::Null).await;
    assert!(!left(), "{view}");
    assert_eq!(one_step(&app).await, None);
    assert!(app.settings.get(&HOME_UPDATE, None).unwrap().ended.is_some());

    // Once more, and it is back: what was left is given.
    awake(&app, &mac, &id).await;
    send(&app, "POST", INSTALL, &owner, json!({})).await;
    asleep(&app, &mac, &id).await;
    one_step(&app).await;
    awake(&app, &mac, &id).await;
    until("what was left is given", || !mac.asked().is_empty()).await;
    assert_eq!(mac.asked()[0].0, "POST /update");
    assert!(one_step(&app).await.is_some());
    assert_eq!(mac.asked().len(), 1, "not asked a second time by the run");
}

#[tokio::test]
async fn the_switch_of_the_speaker_is_kept_by_the_computer_that_updates_it() {
    let mac = mac().await;
    let (app, id) = speaker_hub(&mac).await;
    let owner = key(&app, &["*"]);
    *mac.speakers.lock().unwrap() = kitchen(Value::Null);
    let (_, view) = send(&app, "GET", LIST, &owner, Value::Null).await;
    assert_eq!(view["speaker"], json!({ "id": "station:kitchen", "auto": false, "alone": false }), "{view}");
    let (status, _) = send(&app, "PUT", "/api/v1/home/updates/auto", &owner, json!({ "on": true })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mac.asked(), [("PUT /speaker".into(), json!({ "speaker": "kitchen-key", "auto": true }))]);
    asleep(&app, &mac, &id).await;
    let (status, why) = send(&app, "PUT", "/api/v1/home/updates/auto", &owner, json!({ "on": true })).await;
    assert_eq!((status, why), (StatusCode::SERVICE_UNAVAILABLE, json!("«Мак в кабинете» сейчас не на связи.")));
}

/// The hub on a computer: its helper is updated from here, itself only where it runs (a gateway started by hand).
#[cfg(feature = "pc")]
#[tokio::test]
async fn a_computers_hub_updates_the_other_computer() {
    let mac = mac().await;
    let (app, _) = hub_with(&mac, &[("DUOWAVE_MANAGED", "docker")]).await;
    let owner = key(&app, &["*"]);
    *mac.version.lock().unwrap() = "0.1.0".into();
    *mac.offer.lock().unwrap() = Some(crate::VERSION.into());
    let (_, view) = send(&app, "GET", LIST, &owner, Value::Null).await;
    assert_eq!(view["devices"][0]["hub"], true, "the hub comes first: {view}");
    assert_eq!(rows(&view), json!([["computer", "fresh", null, null], ["computer", "new", null, null]]), "{view}");
    assert!(view["speaker"].is_null());

    let (status, view) = send(&app, "POST", INSTALL, &owner, json!({})).await;
    assert_eq!((status, &view["run"]["total"]), (StatusCode::OK, &json!(1)), "{view}");
    one_step(&app).await;
    assert_eq!(mac.asked().len(), 1);
    *mac.version.lock().unwrap() = crate::VERSION.into();
    *mac.offer.lock().unwrap() = None;
    assert_eq!(one_step(&app).await, None);
    assert_eq!(events(&app, kinds::HOME_UPDATE).last().unwrap()["outcome"], "done");

    // A version newer than the hub's own: the hub is updated where it runs, and the row says what to do there.
    *mac.offer.lock().unwrap() = Some(NEW.into());
    let (_, view) = send(&app, "POST", "/api/v1/home/updates/check", &owner, json!({})).await;
    assert_eq!(rows(&view)[0], json!(["computer", "hand", null, null]), "{view}");
    assert!(view["devices"][0]["why"].as_str().unwrap().contains("docker compose pull"), "{view}");
}
