//! The list and the run without a gateway: devices as they are found, and «Обновить всё» over them step by step.

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{json, Value};

use super::list::{gather, in_order, Device, Found, Going, Kind, Reach, Release, Road, Stage};
use super::run::{call_off, next, press, Step};
use super::view::{self, State};
use crate::helpers::computer::{Reach as Led, Versions};
use crate::home::devices::{DeviceKind, DeviceState, HomeDevice};
use crate::settings::definitions::{HomeUpdate, Outcome, WaitingUpdate};
use crate::utils::time::iso;

const OLD: &str = "0.46.0";
const NEW: &str = "0.47.0";
const MAC: &str = "turbo:mac";
const SPEAKER: &str = "station:kitchen";

fn now() -> DateTime<Utc> {
    "2026-12-29T12:00:00Z".parse().unwrap()
}

fn device(id: &str, kind: Kind, version: &str, offer: Option<&str>) -> Device {
    let road = Road::Computer(id.trim_start_matches("turbo:").into());
    Device {
        version: Some(version.into()),
        offer: offer.map(str::to_string),
        ..Device::new(id.into(), kind, id.into(), road)
    }
}

/// A hub on a speaker that a Mac gives its version to, and one more computer.
fn home() -> Vec<Device> {
    let speaker = Device {
        hub: true,
        giver: Some(MAC.into()),
        seen: true,
        alone: Some(NEW.into()),
        ..device(SPEAKER, Kind::Speaker, OLD, Some(NEW))
    };
    let mac = device(MAC, Kind::Computer, OLD, Some(NEW));
    in_order(vec![speaker, device("turbo:pc", Kind::Computer, OLD, Some(NEW)), mac])
}

fn of<'a>(devices: &'a mut [Device], id: &str) -> &'a mut Device {
    devices.iter_mut().find(|device| device.id == id).unwrap()
}

fn outcomes(run: &HomeUpdate) -> Vec<Option<Outcome>> {
    run.devices.iter().map(|update| update.outcome).collect()
}

/// It has the new version now.
fn updated(devices: &mut [Device], id: &str) {
    let device = of(devices, id);
    (device.version, device.offer, device.going, device.reach) = (Some(NEW.into()), None, None, Reach::Up);
}

#[test]
fn a_computer_goes_before_the_speaker_it_gives_its_version_to_and_the_others_after() {
    let ids = |devices: &[Device]| devices.iter().map(|device| device.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&home()), [MAC, SPEAKER, "turbo:pc"]);

    // The hub on a computer: it goes first, then its helpers in the home's order.
    let hub = Device { hub: true, ..device("gateway:me", Kind::Computer, OLD, Some(NEW)) };
    let others = vec![device("turbo:pc", Kind::Computer, OLD, None), hub, device(MAC, Kind::Computer, OLD, None)];
    assert_eq!(ids(&in_order(others)), ["gateway:me", "turbo:pc", MAC]);
}

#[test]
fn every_device_is_asked_once_in_its_turn_and_the_run_goes_on_after_the_hub_started_again() {
    let mut devices = home();
    let mut at = now();
    let mut run = press(None, &devices, false, Some("anna".into()), at).unwrap();
    assert_eq!((run.version.as_str(), run.devices.len()), (NEW, 3));

    assert_eq!(next(&mut run, &devices, at), Step::Ask(MAC.into()));
    of(&mut devices, MAC).going = Some(Going { stage: Stage::Download, percent: Some(40) });
    assert_eq!(next(&mut run, &devices, at), Step::Look);
    // A slow download, then its start again: away, and not asleep.
    at += TimeDelta::minutes(20);
    assert_eq!(next(&mut run, &devices, at), Step::Look);
    (of(&mut devices, MAC).going, of(&mut devices, MAC).reach) = (None, Reach::Asleep);
    at += TimeDelta::minutes(2);
    assert_eq!(next(&mut run, &devices, at), Step::Look);

    // It is back as the new version and has not looked for the speaker yet.
    updated(&mut devices, MAC);
    of(&mut devices, SPEAKER).seen = false;
    assert_eq!(next(&mut run, &devices, at), Step::Look);
    of(&mut devices, SPEAKER).seen = true;
    assert_eq!(next(&mut run, &devices, at), Step::Ask(SPEAKER.into()));

    // The hub is the speaker: it reads the run again after its own start.
    let mut run: HomeUpdate = serde_json::from_value(serde_json::to_value(&run).unwrap()).unwrap();
    updated(&mut devices, SPEAKER);
    assert_eq!(next(&mut run, &devices, at), Step::Ask("turbo:pc".into()));
    updated(&mut devices, "turbo:pc");
    assert_eq!(next(&mut run, &devices, at), Step::Ended);
    assert_eq!(outcomes(&run), [Some(Outcome::Done); 3]);
    assert!(run.ended.is_some());
}

#[test]
fn one_that_failed_holds_up_only_its_speaker_and_a_second_press_tries_again() {
    let mut devices = home();
    let mut run = press(None, &devices, false, None, now()).unwrap();
    assert_eq!(next(&mut run, &devices, now()), Step::Ask(MAC.into()));
    of(&mut devices, MAC).failed = Some((NEW.into(), "нет места".into()));
    assert_eq!(next(&mut run, &devices, now()), Step::Ask("turbo:pc".into()));
    updated(&mut devices, "turbo:pc");
    assert_eq!(next(&mut run, &devices, now()), Step::Ended);
    assert_eq!(outcomes(&run), [Some(Outcome::Failed), Some(Outcome::Left), Some(Outcome::Done)]);
    assert_eq!(run.devices[0].why.as_deref(), Some("нет места"));

    let run = press(Some(&run), &devices, false, None, now()).unwrap();
    let ids: Vec<&str> = run.devices.iter().map(|update| update.id.as_str()).collect();
    assert_eq!(ids, [MAC, SPEAKER], "what is done stays done");
    assert_eq!(outcomes(&run), [None, None]);
}

#[test]
fn a_sleeping_computer_gets_it_at_its_return_and_holds_up_only_its_speaker() {
    let mut devices = home();
    of(&mut devices, MAC).reach = Reach::Asleep;
    of(&mut devices, SPEAKER).reach = Reach::Asleep;
    let mut run = press(None, &devices, false, None, now()).unwrap();
    assert_eq!(next(&mut run, &devices, now()), Step::Leave(MAC.into()));
    of(&mut devices, MAC).left = Some(WaitingUpdate { at: iso(now()), ..WaitingUpdate::default() });
    assert_eq!(next(&mut run, &devices, now()), Step::Ask("turbo:pc".into()));
    updated(&mut devices, "turbo:pc");
    assert_eq!(next(&mut run, &devices, now()), Step::Sleep);

    // «Обновить колонку без Мака» meanwhile: the speaker goes at once, the computer still later.
    let mut alone = press(Some(&run), &devices, true, None, now()).unwrap();
    assert_eq!(next(&mut alone, &devices, now()), Step::Ask(SPEAKER.into()));
    assert!(alone.devices[1].alone && !alone.devices[0].alone);

    // Back: what was left for it is given by the helpers, and it starts again after that.
    let given = Some(iso(now() + TimeDelta::hours(3)));
    of(&mut devices, MAC).left = Some(WaitingUpdate { given, ..WaitingUpdate::default() });
    assert_eq!(next(&mut run, &devices, now() + TimeDelta::hours(3)), Step::Look);
    updated(&mut devices, MAC);
    updated(&mut devices, SPEAKER);
    assert_eq!(next(&mut run, &devices, now() + TimeDelta::hours(4)), Step::Ended);
}

#[test]
fn what_waits_is_called_off_by_a_person_on_its_own_page_or_after_a_day() {
    let mut devices = home();
    devices.truncate(2);
    of(&mut devices, MAC).reach = Reach::Asleep;
    of(&mut devices, SPEAKER).reach = Reach::Asleep;
    let mut run = press(None, &devices, false, None, now()).unwrap();
    assert_eq!(next(&mut run, &devices, now()), Step::Leave(MAC.into()));

    // Its own page: the update left for it is there no more.
    let mut there = run.clone();
    assert_eq!(next(&mut there, &devices, now()), Step::Ended);
    assert_eq!(outcomes(&there), [Some(Outcome::CalledOff), Some(Outcome::Left)]);

    of(&mut devices, MAC).left = Some(WaitingUpdate::default());
    let mut late = run.clone();
    assert_eq!(next(&mut late, &devices, now() + TimeDelta::hours(23)), Step::Sleep);
    assert_eq!(next(&mut late, &devices, now() + TimeDelta::hours(25)), Step::Ended);
    assert_eq!(outcomes(&late), [Some(Outcome::CalledOff); 2]);

    assert_eq!(call_off(&mut run), [MAC]);
    assert_eq!(next(&mut run, &devices, now()), Step::Ended);
}

#[test]
fn an_update_that_was_lost_is_asked_again_and_not_for_ever() {
    let mut devices = home();
    devices.retain(|device| device.id == "turbo:pc");
    let mut run = press(None, &devices, false, None, now()).unwrap();
    let mut at = now();
    for _ in 0..3 {
        assert_eq!(next(&mut run, &devices, at), Step::Ask("turbo:pc".into()));
        assert_eq!(next(&mut run, &devices, at + TimeDelta::seconds(30)), Step::Look);
        at += TimeDelta::minutes(2);
    }
    assert_eq!(next(&mut run, &devices, at), Step::Ended);
    assert_eq!(outcomes(&run), [Some(Outcome::Failed)]);
}

#[test]
fn a_device_updated_by_hand_is_not_asked_and_one_with_nothing_newer_neither() {
    let mut devices = home();
    of(&mut devices, MAC).reach = Reach::Hand("обновите там".into());
    of(&mut devices, SPEAKER).reach = Reach::Hand("обновите там".into());
    let run = press(None, &devices, false, None, now()).unwrap();
    assert_eq!(run.devices.iter().map(|update| update.id.as_str()).collect::<Vec<_>>(), ["turbo:pc"]);
    let run = press(None, &devices, true, None, now()).unwrap();
    assert_eq!(run.devices.iter().map(|update| update.id.as_str()).collect::<Vec<_>>(), [SPEAKER]);
    for id in [MAC, SPEAKER, "turbo:pc"] {
        updated(&mut devices, id);
    }
    assert_eq!(press(None, &devices, false, None, now()), None);
}

fn status(version: &str, offer: Option<&str>) -> Value {
    let offer = offer.map(|version| json!({ "version": version, "notes": "Новое", "critical": false }));
    json!({ "current": version, "feed": true, "checkedAt": iso(now()), "available": offer, "canInstall": true })
}

fn computer(id: &str, reach: Led, told: Option<Value>) -> (HomeDevice, String, Versions) {
    let mut device = HomeDevice::new(format!("turbo:{id}"), DeviceKind::Computer, id.to_string());
    device.state = if reach == Led::Up { DeviceState::Online } else { DeviceState::Asleep };
    let why = (reach == Led::Older).then(|| "старая версия".to_string());
    let known = Some(json!({ "speakers": [{ "key": "kitchen", "device": "kitchen", "version": OLD, "auto": true }] }));
    let versions = Versions { reach, told, known, program: Some(OLD.into()), update: None, why };
    (device, id.to_string(), versions)
}

fn speaker_hub(offer: Option<&str>) -> (HomeDevice, Release) {
    let mut me = HomeDevice::new(SPEAKER.into(), DeviceKind::Station, "Кухня".into());
    me.device = Some("kitchen".into());
    let mut status = status(OLD, offer);
    status["managedBy"] = json!("pc");
    status["canInstall"] = json!(false);
    status["canInstallAlone"] = json!(offer.is_some());
    status["hint"] = json!("её обновляет компьютер");
    (me, Release::of(&status))
}

/// What a computer says of the hub's speaker, with what it can do for it.
fn gives(status: Value, plan: Value) -> Value {
    json!({ "update": status, "speakers": [
        { "key": "kitchen", "device": "kitchen", "version": OLD, "plan": plan, "reachable": true, "auto": false },
    ] })
}

fn found(offer: Option<&str>, computers: Vec<(HomeDevice, String, Versions)>) -> Vec<Device> {
    let (me, release) = speaker_hub(offer);
    // A second speaker only hears for the hub: no computer names it, so it runs no DuoWave.
    let mut ear = HomeDevice::new("station:bedroom".into(), DeviceKind::Station, "Спальня".into());
    ear.device = Some("bedroom".into());
    gather(Found { me, release, computers, speakers: vec![ear] }).devices
}

#[test]
fn a_speaker_gets_what_its_computer_has_or_gets() {
    let first = gives(status(OLD, Some(NEW)), json!({ "way": "computerFirst", "version": NEW }));
    let devices = found(None, vec![computer("mac", Led::Up, Some(first))]);
    assert_eq!(devices.iter().map(|device| device.id.as_str()).collect::<Vec<_>>(), [MAC, SPEAKER]);
    let speaker = &devices[1];
    assert_eq!((speaker.offer.as_deref(), speaker.giver.as_deref(), speaker.auto), (Some(NEW), Some(MAC), Some(false)));
    assert_eq!(speaker.road, Road::Given { computer: "mac".into(), speaker: "kitchen".into() });
    assert_eq!(speaker.reach, Reach::Up);

    // The computer has it, the speaker not yet, and the archive goes over now.
    let mut sends = gives(status(NEW, None), json!({ "way": "send", "version": NEW }));
    sends["speakers"][0]["updating"] = json!(true);
    sends["speakers"][0]["sent"] = json!(64);
    let devices = found(None, vec![computer("mac", Led::Up, Some(sends))]);
    assert_eq!(devices[0].offer, None);
    assert_eq!(devices[1].going, Some(Going { stage: Stage::Send, percent: Some(64) }));

    // It cannot take that version from here at all.
    let blocked = gives(status(NEW, None), json!({ "way": "blocked", "version": NEW, "why": "нет сборки" }));
    let devices = found(None, vec![computer("mac", Led::Up, Some(blocked))]);
    assert_eq!(devices[1].reach, Reach::Hand("нет сборки".into()));

    // Because that computer is updated only where it runs: said of it by its name, not as «this computer».
    let mut there = status(OLD, Some(NEW));
    there["canInstall"] = json!(false);
    there["hint"] = json!("обновите приложение");
    let plan = json!({ "way": "blocked", "version": NEW, "why": "на этом компьютере старая версия" });
    let devices = found(None, vec![computer("mac", Led::Up, Some(gives(there, plan)))]);
    assert_eq!(devices[0].reach, Reach::Hand("обновите приложение".into()));
    assert!(matches!(&devices[1].reach, Reach::Hand(why) if why.contains("«mac»")), "{:?}", devices[1].reach);
}

#[test]
fn a_computer_that_sleeps_or_is_older_is_told_apart_and_gets_the_newest_the_home_knows() {
    let devices = found(Some(NEW), vec![computer("mac", Led::Away, None)]);
    assert_eq!((devices[0].reach.clone(), devices[0].offer.as_deref()), (Reach::Asleep, Some(NEW)));
    assert_eq!((devices[1].reach.clone(), devices[1].alone.as_deref()), (Reach::Asleep, Some(NEW)));
    assert_eq!(devices[1].auto, Some(true), "as it said last");

    let devices = found(Some(NEW), vec![computer("mac", Led::Older, None)]);
    assert_eq!(devices[0].reach, Reach::Hand("старая версия".into()));
    assert!(devices.iter().all(|device| !device.can()), "nothing can be asked of it, the speaker takes it alone");
}

#[test]
fn the_rows_say_what_goes_and_what_waits() {
    let first = gives(status(OLD, Some(NEW)), json!({ "way": "computerFirst", "version": NEW }));
    let (me, release) = speaker_hub(Some(NEW));
    let mut seen =
        gather(Found { me, release, computers: vec![computer("mac", Led::Up, Some(first))], speakers: vec![] });
    let states = |view: &view::HomeUpdatesView| view.devices.iter().map(|device| device.state).collect::<Vec<_>>();

    let told = view::of(None, &seen, now());
    assert_eq!((told.version.as_deref(), told.notes.as_deref()), (Some(NEW), Some("Новое")));
    assert_eq!(states(&told), [State::New, State::New]);
    assert_eq!(told.run, None);

    let mut run = press(None, &seen.devices, false, None, now()).unwrap();
    next(&mut run, &seen.devices, now());
    of(&mut seen.devices, MAC).going = Some(Going { stage: Stage::Download, percent: Some(64) });
    let told = view::of(Some(&run), &seen, now());
    assert_eq!(states(&told), [State::Going, State::Waits]);
    assert_eq!(told.devices[0].percent, Some(64));

    // It starts again: that is not sleep.
    (of(&mut seen.devices, MAC).going, of(&mut seen.devices, MAC).reach) = (None, Reach::Asleep);
    let told = view::of(Some(&run), &seen, now());
    assert_eq!((told.devices[0].state, told.devices[0].stage), (State::Going, Some(Stage::Restart)));

    updated(&mut seen.devices, MAC);
    next(&mut run, &seen.devices, now());
    let told = view::of(Some(&run), &seen, now());
    assert_eq!(states(&told), [State::Done, State::Going]);
    assert_eq!(told.run.map(|run| (run.done, run.total)), Some((1, 2)));

    updated(&mut seen.devices, SPEAKER);
    assert_eq!(next(&mut run, &seen.devices, now()), Step::Ended);
    let told = view::of(Some(&run), &seen, now());
    assert_eq!((told.version, states(&view::of(Some(&run), &seen, now()))), (None, vec![State::Fresh; 2]));
}

#[test]
fn a_failure_stays_on_its_row_until_another_version_comes() {
    let first = gives(status(OLD, Some(NEW)), json!({ "way": "computerFirst", "version": NEW }));
    let (me, release) = speaker_hub(None);
    let mut seen =
        gather(Found { me, release, computers: vec![computer("mac", Led::Up, Some(first))], speakers: vec![] });
    let mut run = press(None, &seen.devices, false, None, now()).unwrap();
    next(&mut run, &seen.devices, now());
    run.devices[0].why = Some("нет места".into());
    assert_eq!(next(&mut run, &seen.devices, now()), Step::Ended);
    let told = view::of(Some(&run), &seen, now());
    assert_eq!((told.devices[0].state, told.devices[0].why.as_deref()), (State::Failed, Some("нет места")));
    assert_eq!(told.devices[1].state, State::New);

    of(&mut seen.devices, MAC).offer = Some("0.48.0".into());
    assert_eq!(view::of(Some(&run), &seen, now()).devices[0].state, State::New);
}
