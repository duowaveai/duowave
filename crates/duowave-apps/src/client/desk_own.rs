//! The built-in widgets a phone draws itself (docs/plans/phone-cards/README.md, section 10): the same data as the
//! panel's own widgets show (panel/src/builtin.tsx), put into the parts of a card. What is not here opens its place in
//! the panel. Each function takes what was read and gives the card; desk.rs reads it.

use serde_json::{json, Value};

use crate::characters::{CharacterView, CharactersView};
use crate::core::requests::{RequestKind, RequestView};
use crate::ear::mode::ModeView;
use crate::memory::service::Overview;
use crate::settings::definitions::{PanelMode, PANEL_MODES};
use crate::skills::own::timers_skill::TimerView;
use crate::skills::skill_stats::UnsupportedEntry;
use crate::skills::skills_service::NowPlaying;
use crate::talk::chat::home_zone;
use crate::talk::tasks::{TaskRow, TaskState};

/// The widgets with a card, and how often each is read again, in seconds.
pub const DRAWN: &[(&str, u64)] = &[
    ("mode", 10),
    ("music", 15),
    ("timers", 15),
    ("character", 60),
    ("memory", 60),
    ("works", 10),
    ("recent", 15),
    ("unsupported", 60),
];

/// A card shows no more rings than that (bus/cards.rs).
const RINGS: usize = 6;
/// The questions a phone gets: as many as the largest size may show.
pub const QUESTIONS: usize = 8;
const LABEL: usize = 40;
const LINE: usize = 200;

/// The tap of a chosen mode; the player's are its commands.
pub const MODE_TAP: &str = "mode";

fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.into();
    }
    let cut: String = text.chars().take(most - 1).collect();
    format!("{}…", cut.trim_end())
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// `4:05`, `1:02:09`.
fn clock_of(seconds: u64) -> String {
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes}:{rest:02}")
    }
}

/// A moment in the home's time, `HH:MM`.
fn hhmm(at: &str) -> Option<String> {
    let at = chrono::DateTime::parse_from_rfc3339(at).ok()?;
    Some(at.with_timezone(&home_zone()).format("%H:%M").to_string())
}

/// The timers: a ring for each that goes, a line for each on pause.
pub fn timers(timers: &[TimerView]) -> Value {
    if timers.is_empty() {
        return json!({ "empty": crate::tr!(works::desk_no_timers) });
    }
    let name = |timer: &TimerView| match timer.name.as_deref() {
        Some(name) if !name.is_empty() => short(&capital(name), LABEL),
        _ => crate::tr!(works::desk_timer),
    };
    let ends = |timer: &TimerView| {
        let at = chrono::DateTime::from_timestamp_millis(i64::try_from(timer.ends_at).ok()?)?;
        Some(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    };
    let rings: Vec<Value> = timers
        .iter()
        .filter(|timer| !timer.paused)
        .filter_map(|timer| Some(json!({ "label": name(timer), "endsAt": ends(timer)?, "total": timer.seconds })))
        .take(RINGS)
        .collect();
    let paused: Vec<Value> = timers
        .iter()
        .filter(|timer| timer.paused)
        .map(|timer| {
            json!({ "text": name(timer), "value": clock_of(timer.left), "time": crate::tr!(works::desk_on_pause) })
        })
        .collect();
    let mut card = json!({});
    for (part, list) in [("rings", rings), ("rows", paused)] {
        if !list.is_empty() {
            card[part] = Value::Array(list);
        }
    }
    card
}

/// What plays. `control`: this person may press the player's buttons. The cover is given apart (`cover`).
pub fn music(now: &NowPlaying, control: bool) -> Value {
    let Some(title) = now.title.as_deref().filter(|title| !title.is_empty() && now.source != "none") else {
        return json!({ "empty": crate::tr!(works::desk_nothing_plays) });
    };
    let playing = now.state == "playing";
    let state = match now.state {
        "playing" => None,
        "paused" => Some(crate::tr!(works::desk_on_pause)),
        _ => Some(crate::tr!(works::desk_stopped)),
    };
    let under: Vec<String> = now.subtitle.clone().filter(|text| !text.is_empty()).into_iter().chain(state).collect();
    let mut card = json!({ "big": short(title, LABEL) });
    if !under.is_empty() {
        card["cap"] = json!(short(&under.join(" · "), LINE));
    }
    if control {
        // A live radio has no pause: it is stopped, and played again from where it is.
        let on_air = now.kind.as_deref() == Some("FmRadio");
        let (play, word) = match (playing, on_air) {
            (true, true) => ("stop", crate::tr!(works::desk_stop)),
            (true, false) => ("pause", crate::tr!(works::desk_pause)),
            (false, _) => ("resume", crate::tr!(works::desk_play)),
        };
        let mut buttons = vec![
            json!({ "text": crate::tr!(works::desk_previous), "tap": "previous" }),
            json!({ "text": word, "tap": play, "ink": true }),
            json!({ "text": crate::tr!(works::desk_next), "tap": "next" }),
        ];
        if !on_air && matches!(now.source, "own" | "station") {
            buttons.push(json!({ "text": crate::tr!(works::desk_like), "tap": "like" }));
        }
        card["buttons"] = Value::Array(buttons);
    }
    card
}

/// The last questions of the home, the newest first.
pub fn recent(requests: &[RequestView]) -> Value {
    if requests.is_empty() {
        return json!({ "empty": crate::tr!(works::desk_no_questions) });
    }
    let rows: Vec<Value> = requests
        .iter()
        .take(QUESTIONS)
        .map(|request| {
            let text = match request.text.as_deref() {
                Some(text) if !text.trim().is_empty() => short(text.trim(), LINE),
                _ if request.kind == RequestKind::Say => crate::tr!(works::desk_said_itself),
                _ => crate::tr!(works::desk_voice_question),
            };
            let mut row = json!({ "text": text });
            if let Some(time) = hhmm(&request.started_at) {
                row["time"] = json!(time);
            }
            row
        })
        .collect();
    json!({ "rows": rows })
}

/// The tasks a phone gets: as many as the largest size may show.
pub const TASKS: usize = 8;

/// The person's tasks that are not over, each with how it stands; with none, the last one that ended.
pub fn works(tasks: &[TaskRow]) -> Value {
    let Some(last) = tasks.iter().filter(|task| task.state.over()).max_by_key(|task| task.ended_at) else {
        return works_open(tasks).unwrap_or_else(|| json!({ "empty": crate::tr!(works::desk_nothing_goes) }));
    };
    works_open(tasks).unwrap_or_else(|| {
        let mut row = json!({ "text": short(&last.title, LINE) });
        let at = last.ended_at.and_then(|at| chrono::DateTime::from_timestamp_millis(i64::try_from(at).ok()?));
        if let Some(at) = at {
            row["time"] = json!(at.with_timezone(&home_zone()).format("%H:%M").to_string());
        }
        json!({ "cap": crate::tr!(works::desk_nothing_goes), "rows": [row] })
    })
}

fn works_open(tasks: &[TaskRow]) -> Option<Value> {
    let mut open: Vec<&TaskRow> = tasks.iter().filter(|task| !task.state.over()).collect();
    // What waits for the person first, as many as fit.
    open.sort_by_key(|task| match task.state {
        TaskState::Asking => 0,
        TaskState::Queued => 2,
        TaskState::Paused => 3,
        _ => 1,
    });
    let rows: Vec<Value> = open
        .into_iter()
        .take(TASKS)
        .map(|task| {
            let mut row = json!({ "text": short(&task.title, LINE) });
            let stands = match task.state {
                TaskState::Asking => Some(crate::tr!(works::desk_waits_answer)),
                TaskState::Queued => Some(crate::tr!(works::desk_in_queue)),
                TaskState::Paused => Some(crate::tr!(works::desk_on_pause)),
                _ => task.line.as_deref().map(str::trim).filter(|line| !line.is_empty()).map(|line| short(line, LABEL)),
            };
            if let Some(stands) = stands {
                row["time"] = json!(stands);
            }
            row
        })
        .collect();
    (!rows.is_empty()).then(|| json!({ "rows": rows }))
}

/// What was asked and nobody could answer, the newest first.
pub fn unsupported(entries: &[UnsupportedEntry]) -> Value {
    if entries.is_empty() {
        return json!({ "empty": crate::tr!(works::desk_all_supported) });
    }
    let rows: Vec<Value> = entries
        .iter()
        .take(QUESTIONS)
        .map(|entry| {
            let mut row = json!({ "text": short(&entry.text, LINE) });
            if let Some(time) = hhmm(&entry.at) {
                row["time"] = json!(time);
            }
            row
        })
        .collect();
    json!({ "rows": rows })
}

/// The home's memory: whether it is on, how many records, the newest one.
pub fn memory(overview: &Overview) -> Value {
    let state = &overview.state;
    let word = match (&state.paused_until, state.enabled, state.paused) {
        (_, false, _) => crate::tr!(works::desk_memory_off),
        (Some(until), _, true) => match hhmm(until) {
            Some(time) => crate::tr!(works::desk_memory_paused_until, time = time),
            None => crate::tr!(works::desk_memory_paused),
        },
        (None, _, true) => crate::tr!(works::desk_memory_paused),
        _ => crate::tr!(works::desk_memory_on),
    };
    let mut rows = vec![json!({ "text": word, "value": overview.counts.home.to_string() })];
    if let Some(latest) = overview.recent.iter().find(|item| item.view.fact.valid_to.is_none()) {
        rows.push(json!({ "text": short(&latest.view.fact.text, LINE) }));
    }
    json!({ "rows": rows })
}

/// The character that answers now, when it is one of the cards.
pub fn answering(view: &CharactersView) -> Option<&CharacterView> {
    let id = view.active.id.as_deref()?;
    view.characters.iter().find(|character| character.id == id)
}

/// Who answers now. Its picture is given apart.
pub fn character(view: &CharactersView) -> Value {
    let name = match (answering(view), &view.active.id) {
        (Some(character), _) => character.title.clone(),
        (None, Some(id)) => id.clone(),
        (None, None) => capital(&crate::tr!(works::desk_own_character)),
    };
    json!({ "big": short(&name, LABEL), "cap": crate::tr!(works::desk_answers_now) })
}

fn mode_word(mode: PanelMode) -> String {
    match mode {
        PanelMode::Relay => crate::tr!(works::desk_mode_relay),
        PanelMode::Gateway => crate::tr!(works::desk_mode_gateway),
        PanelMode::Own => crate::tr!(works::desk_mode_own),
    }
}

/// Who answers on the speaker. `pick`: this person may choose it.
pub fn mode(view: &ModeView, pick: bool) -> Value {
    if !pick {
        return json!({ "big": mode_word(view.mode), "cap": short(&view.note, LINE) });
    }
    let options: Vec<Value> =
        PANEL_MODES.iter().map(|mode| json!({ "id": mode.as_str(), "text": mode_word(*mode) })).collect();
    json!({
        "cap": short(&view.note, LINE),
        "choice": { "options": options, "selected": view.mode.as_str(), "tap": MODE_TAP },
    })
}

/// A picture of this hub's own by its address (`/media/packages/…`); another's cover is not given: a phone asks only
/// the hub for pictures.
pub fn picture(address: &str, version: &str) -> Option<Value> {
    let path = match address.strip_prefix("http://").or_else(|| address.strip_prefix("https://")) {
        Some(rest) => &rest[rest.find('/')?..],
        None => address,
    };
    let path = path.split(['?', '#']).next()?;
    let rest = path.strip_prefix("/media/packages/").filter(|rest| !rest.contains(".."))?;
    let name = rest.rsplit('/').next().filter(|name| !name.is_empty())?;
    let query = url::form_urlencoded::Serializer::new(String::new()).append_pair("v", version).finish();
    Some(json!({ "name": name, "url": format!("{path}?{query}") }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::cards;
    use crate::settings::definitions::ModeBy;
    use crate::speech::voice_service::Whose;

    fn fits(card: &Value) {
        assert_eq!(cards::check(card), Vec::<String>::new(), "{card}");
    }

    fn timer(name: Option<&str>, paused: bool) -> TimerView {
        TimerView {
            id: "t-1".into(),
            name: name.map(str::to_string),
            seconds: 300,
            left: 65,
            paused,
            ends_at: 1_798_009_260_000,
            source: "own",
            ringing: false,
        }
    }

    #[test]
    fn a_timer_that_goes_is_a_ring_and_a_paused_one_is_a_line() {
        let card = timers(&[timer(Some("паста"), false), timer(None, true)]);
        fits(&card);
        assert_eq!(card["rings"], json!([{ "label": "Паста", "endsAt": "2026-12-23T07:01:00.000Z", "total": 300 }]));
        assert_eq!((&card["rows"][0]["value"], card["rows"].as_array().unwrap().len()), (&json!("1:05"), 1));
        assert!(timers(&[timer(None, false)]).get("rows").is_none());
        let many: Vec<TimerView> = (0..9).map(|_| timer(Some(&"о".repeat(90)), false)).collect();
        fits(&timers(&many));
        let none = timers(&[]);
        fits(&none);
        assert_eq!(none.as_object().unwrap().keys().collect::<Vec<_>>(), ["empty"]);
    }

    fn playing(source: &'static str, state: &'static str, kind: &str) -> NowPlaying {
        NowPlaying {
            source,
            state,
            title: Some("Ночной поезд".into()),
            subtitle: Some("Сборник".into()),
            image_url: None,
            kind: Some(kind.into()),
            duration_ms: None,
            position_ms: None,
            since: None,
        }
    }

    #[test]
    fn the_players_buttons_are_those_of_the_panel() {
        let taps = |card: &Value| -> Vec<String> {
            fits(card);
            let buttons = card["buttons"].as_array().cloned().unwrap_or_default();
            buttons.iter().map(|button| button["tap"].as_str().unwrap().to_string()).collect()
        };
        let card = music(&playing("own", "playing", "Track"), true);
        assert_eq!((&card["big"], &card["cap"]), (&json!("Ночной поезд"), &json!("Сборник")));
        assert_eq!(taps(&card), ["previous", "pause", "next", "like"]);
        assert_eq!(taps(&music(&playing("station", "paused", "Track"), true)), ["previous", "resume", "next", "like"]);
        assert_eq!(taps(&music(&playing("own", "playing", "FmRadio"), true)), ["previous", "stop", "next"]);
        assert_eq!(taps(&music(&playing("app", "playing", "Track"), true)), ["previous", "pause", "next"]);
        assert!(taps(&music(&playing("own", "playing", "Track"), false)).is_empty(), "no right to say");
        let silent = music(&playing("none", "idle", "Track"), true);
        assert_eq!(silent.as_object().unwrap().keys().collect::<Vec<_>>(), ["empty"]);
    }

    #[test]
    fn the_last_questions_are_lines_with_their_time() {
        let request = |kind: &str, text: Value| -> RequestView {
            serde_json::from_value(json!({ "id": "r", "device": "d", "kind": kind, "mode": "own", "status": "answered",
                "startedAt": "2026-12-24T07:05:00.000Z", "text": text }))
            .unwrap()
        };
        let list = [
            request("voice", json!("какая погода")),
            request("say", Value::Null),
            request("voice", json!("д".repeat(900))),
        ];
        let card = recent(&list);
        fits(&card);
        assert_eq!(card["rows"][0]["text"], "какая погода");
        assert!(card["rows"][0]["time"].as_str().unwrap().ends_with(":05"));
        assert_eq!(card["rows"][1]["text"], json!(crate::tr!(works::desk_said_itself)));
        let many: Vec<RequestView> = (0..30).map(|_| request("voice", json!("да"))).collect();
        assert_eq!(recent(&many)["rows"].as_array().unwrap().len(), QUESTIONS);
        fits(&recent(&[]));
    }

    fn task(title: &str, state: TaskState, ended_at: Option<u64>) -> TaskRow {
        let agent = crate::talk::board::Leader {
            id: "agent:a".into(),
            kind: "agent",
            title: "Агент".into(),
            mark: "duowave".into(),
            place: None,
        };
        TaskRow {
            id: title.into(),
            title: title.into(),
            project: None,
            state,
            check: None,
            line: Some("читает сайт".into()),
            doing: None,
            plan: None,
            marks: None,
            at: 0,
            started_at: 0,
            ended_at,
            work: title.into(),
            agent,
            timer: None,
            results: Vec::new(),
            made: 0,
            fresh: false,
            said: 0,
            talk: true,
            can: Default::default(),
        }
    }

    #[test]
    fn tasks_say_how_they_stand_what_waits_for_the_person_first() {
        let list = [
            task("Отчёт", TaskState::Going, None),
            task("Письмо", TaskState::Asking, None),
            task("Старое", TaskState::Done, Some(1_798_009_260_000)),
        ];
        let card = works(&list);
        fits(&card);
        assert_eq!(
            card,
            json!({ "rows": [
                { "text": "Письмо", "time": crate::tr!(works::desk_waits_answer) },
                { "text": "Отчёт", "time": "читает сайт" },
            ] })
        );
        // Nothing goes on: the last one that ended, with its time.
        let older = task("Ещё старее", TaskState::Failed, Some(1_798_009_000_000));
        let idle = works(&[older, list[2].clone()]);
        fits(&idle);
        assert_eq!(
            (&idle["cap"], &idle["rows"][0]["text"]),
            (&json!(crate::tr!(works::desk_nothing_goes)), &json!("Старое"))
        );
        assert!(idle["rows"][0]["time"].is_string());
        let none = works(&[]);
        assert_eq!(none.as_object().unwrap().keys().collect::<Vec<_>>(), ["empty"]);
        let many: Vec<TaskRow> = (0..30).map(|_| task(&"о".repeat(900), TaskState::Going, None)).collect();
        fits(&works(&many));
    }

    #[test]
    fn what_nobody_could_answer_is_lines_with_their_time() {
        let entry = UnsupportedEntry {
            at: "2026-12-24T07:05:00.000Z".into(),
            device: "d".into(),
            capability: crate::core::capabilities::CapabilityName::Weather,
            text: "закажи пиццу".into(),
            route: "off".into(),
            reason: "выключено".into(),
        };
        let card = unsupported(&[entry]);
        fits(&card);
        assert_eq!(card["rows"][0]["text"], "закажи пиццу");
        assert!(card["rows"][0]["time"].as_str().unwrap().ends_with(":05"));
        assert_eq!(unsupported(&[]).as_object().unwrap().keys().collect::<Vec<_>>(), ["empty"]);
    }

    #[test]
    fn who_may_not_choose_the_mode_reads_it() {
        let view = ModeView {
            mode: PanelMode::Gateway,
            note: "Отвечают оба".into(),
            voice: Whose::Own,
            speaking: Whose::Own,
            by: ModeBy::Person,
            auto: None,
            yandex_ear: false,
        };
        let card = mode(&view, true);
        fits(&card);
        assert_eq!((&card["choice"]["selected"], &card["choice"]["tap"]), (&json!("gateway"), &json!("mode")));
        assert_eq!(card["choice"]["options"].as_array().unwrap().len(), 3);
        let read = mode(&view, false);
        fits(&read);
        assert!(read.get("choice").is_none() && read.get("big").is_some());
    }

    #[test]
    fn only_a_picture_of_this_hub_is_given_with_its_version() {
        let given =
            |address: &str| picture(address, "1.2.0").map(|picture| picture["url"].as_str().unwrap().to_string());
        let own = Some("/media/packages/p-1/avatar.webp?v=1.2.0".to_string());
        assert_eq!(given("/media/packages/p-1/avatar.webp"), own);
        assert_eq!(given("http://192.0.2.7:3000/media/packages/p-1/avatar.webp?x=1"), own);
        for other in
            ["https://covers.example/a.jpg", "/media/v/key", "/media/packages/../secrets", "data:image/png;x", ""]
        {
            assert_eq!(given(other), None, "{other}");
        }
    }
}
