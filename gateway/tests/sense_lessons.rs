//! «Настройки → Чутьё» over HTTP (stage 7 of docs/plans/agent-first-decisions.md): a day of corrections written to the
//! event log, the night's «Чутьё учится» switched on from the page and a night started by hand. What it found waits on
//! the page until «Принять»; «Отклонить», «Убрать», «Вернуть как было» and «Откатить ночь» take it away, each an event
//! of the course, and the night's report tells which of them it was. A member who reads no journal sees none of it. Each test starts its own gateway and signs in from
//! scratch.

mod support;

use std::time::Duration;

use duowave::course::{self, kinds, Event, Filter, How};
use duowave::utils::time::now_ms;
use reqwest::StatusCode;
use serde_json::{json, Value};
use support::{bearer, message, status, Gateway};

const LESSONS: &str = "/api/v1/sense/lessons";
const HOUR: u64 = 3_600_000;

trait Signed {
    fn signed(self, token: &str) -> Self;
}

impl Signed for reqwest::RequestBuilder {
    fn signed(self, token: &str) -> Self {
        let (name, value) = bearer(token);
        self.header(name, value)
    }
}

async fn gateway() -> (Gateway, String) {
    let gateway = Gateway::start(&[]).await;
    let setup = message(
        gateway.post("/api/v1/auth/setup").json(&json!({ "password": "admin-password-1" })),
        StatusCode::CREATED,
    );
    let admin = setup.await["token"].as_str().expect("a token").to_string();
    (gateway, admin)
}

/// An hour ago on the computer: «Чутьё» gave a task away and the person cancelled it at once; it left one to the face
/// and the face gave it away; the window dropped a phrase as noise and it was said again with the wake word; a plain
/// question went fine.
fn a_day(gateway: &Gateway) {
    let t = now_ms() - HOUR;
    let sense = |at: u64, text: &str, pick: &str, p: f64| {
        Event::new(course::NONE, kinds::SENSE, course::DUOWAVE, How::Guessed)
            .text(text)
            .data(
                json!({ "question": "agent", "pick": pick, "p": p, "by": "model", "lang": "ru", "device": "computer" }),
            )
            .at(at)
    };
    let pick = |at: u64, text: &str, by: &str, work: &str| {
        Event::new(course::NONE, kinds::PICK, course::person("p1"), How::Guessed)
            .text(text)
            .work(work)
            .data(json!({ "by": by, "to": "new", "work": work, "device": "computer" }))
            .at(at)
    };
    let events = [
        sense(t, "найди билеты в Казань", "agent", 0.9),
        pick(t + 1_000, "найди билеты в Казань", "sense", "w1"),
        Event::new(course::NONE, kinds::ROUTE, course::DUOWAVE, How::Said)
            .work("w1")
            .data(json!({ "why": "cancelled", "kind": "agent" }))
            .at(t + 20_000),
        sense(t + 60_000, "собери отзывы о пылесосах", "self", 0.7),
        pick(t + 65_000, "собери отзывы о пылесосах", "face", "w2"),
        Event::new(course::NONE, kinds::WINDOW_DROPPED, course::person("p1"), How::Guessed)
            .text("добавь ещё хлеб в список")
            .data(json!({ "device": "computer", "why": "noise", "after": "ready" }))
            .at(t + 120_000),
        Event::new(course::NONE, kinds::PHRASE, course::person("p1"), How::Said)
            .text("Алиса, добавь ещё хлеб в список")
            .data(json!({ "device": "computer", "kind": "talk", "via": "voice", "activator": "word" }))
            .at(t + 128_000),
        sense(t + 180_000, "который час", "self", 0.95),
    ];
    for event in events {
        gateway.app.db.course().write(event);
    }
    course::flush(&gateway.app.db);
}

/// «Запустить сон сейчас», and the night when it is over.
async fn a_night(gateway: &Gateway, admin: &str) -> Value {
    let started = message(gateway.post("/api/v1/sleep/run").signed(admin), StatusCode::OK).await;
    let id = started["id"].as_str().expect("a night's id").to_string();
    for _ in 0..500 {
        let run = message(gateway.get(&format!("/api/v1/sleep/runs/{id}")).signed(admin), StatusCode::OK).await;
        if run["state"] != "running" {
            return run;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the night {id} never ended");
}

fn ids(view: &Value, part: &str) -> Vec<String> {
    let examples = view["examples"].as_array().cloned().unwrap_or_default();
    examples
        .iter()
        .filter(|example| example["part"] == part)
        .map(|example| example["id"].as_str().unwrap_or_default().to_string())
        .collect()
}

fn states(view: &Value) -> Vec<String> {
    let examples = view["examples"].as_array().cloned().unwrap_or_default();
    examples.iter().map(|example| example["state"].as_str().unwrap_or_default().to_string()).collect()
}

fn reviews(gateway: &Gateway) -> Vec<String> {
    let filter = Filter { kinds: vec![kinds::SENSE_LESSON_REVIEW.to_string()], ..Filter::default() };
    let events = course::read(&gateway.app.db, &filter).expect("the event log reads");
    events.iter().map(|stored| stored.event.field("review").unwrap_or_default().to_string()).collect()
}

/// The page with the part off, a night that finds what the day showed, and a person's «Принять», «Отклонить»,
/// «Убрать» and «Вернуть как было» on it.
#[tokio::test]
async fn the_night_proposes_and_the_page_accepts_rejects_and_removes() {
    let (gateway, admin) = gateway().await;
    let view = message(gateway.get(LESSONS).signed(&admin), StatusCode::OK).await;
    assert_eq!((view["on"].as_bool(), view["apply"].as_bool()), (Some(false), Some(false)));
    assert_eq!(view["examples"], json!([]));
    let agent = &view["thresholds"][0];
    assert_eq!(agent, &json!({ "key": "agent", "code": 0.85, "tuned": null, "min": 0.75, "max": 0.95 }));
    a_day(&gateway);
    let week = &message(gateway.get(LESSONS).signed(&admin), StatusCode::OK).await["week"];
    assert_eq!(week["decisions"], 3, "{week}");
    assert_eq!(week["corrections"], json!({ "undone": 1, "gave_away": 1 }));
    assert_eq!(week["picks"], json!({ "sense": 1, "face": 1 }));
    assert_eq!(week["window"], json!({ "taken": 0, "dropped": 1, "missed": 1 }));

    let view = message(gateway.put(LESSONS).signed(&admin).json(&json!({ "on": true })), StatusCode::OK).await;
    assert_eq!(view["on"], true);
    let night = a_night(&gateway, &admin).await;
    let part = night["parts"].as_array().unwrap().iter().find(|part| part["part"] == "sense_lessons").cloned();
    let part = part.expect("the part's report");
    assert_eq!((part["state"].as_str(), part["lines"].as_array().map(Vec::len)), (Some("done"), Some(3)), "{part}");
    let items = night["details"]["sense_lessons"]["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(items.len(), 3, "{night}");
    assert!(items.iter().all(|item| item["state"] == "proposed"), "{items:?}");

    // Nothing is used before «Принять».
    let view = message(gateway.get(LESSONS).signed(&admin), StatusCode::OK).await;
    assert_eq!(states(&view), ["proposed"; 3]);
    let (sense, window) = (ids(&view, "sense"), ids(&view, "window"));
    assert_eq!((sense.len(), window.len()), (2, 1));
    let accept = |ids: Value| gateway.post(&format!("{LESSONS}/accept")).signed(&admin).json(&json!({ "ids": ids }));
    let view = message(accept(json!([sense[0]])), StatusCode::OK).await;
    let mut now = states(&view);
    now.sort();
    assert_eq!(now, ["applied", "proposed", "proposed"]);
    let view = message(
        gateway.post(&format!("{LESSONS}/reject")).signed(&admin).json(&json!({ "ids": window })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(ids(&view, "window"), Vec::<String>::new(), "rejected: gone");
    let view =
        message(gateway.post(&format!("{LESSONS}/accept")).signed(&admin).json(&json!({})), StatusCode::OK).await;
    assert_eq!(states(&view), ["applied"; 2], "all that waited");

    // «Убрать» names what; «Вернуть как было» takes all that is in use.
    let remove = gateway.post(&format!("{LESSONS}/remove")).signed(&admin).json(&json!({}));
    assert_eq!(status(remove).await, StatusCode::BAD_REQUEST);
    let remove = gateway.post(&format!("{LESSONS}/remove")).signed(&admin).json(&json!({ "ids": [sense[0]] }));
    let view = message(remove, StatusCode::OK).await;
    assert_eq!(ids(&view, "sense"), [sense[1].clone()]);
    let view = message(gateway.post(&format!("{LESSONS}/reset")).signed(&admin), StatusCode::OK).await;
    assert_eq!(view["examples"], json!([]));
    assert_eq!(reviews(&gateway), ["accepted", "rejected", "accepted", "removed", "reset"]);

    // «За ночь» tells how each went, from the record: not one «убрано» for all.
    let id = night["id"].as_str().unwrap();
    let run = message(gateway.get(&format!("/api/v1/sleep/runs/{id}")).signed(&admin), StatusCode::OK).await;
    let items = run["details"]["sense_lessons"]["items"].as_array().cloned().unwrap_or_default();
    let state_of = |id: &str| items.iter().find(|item| item["id"] == id).map(|item| item["state"].clone());
    assert_eq!(state_of(&window[0]), Some(json!("rejected")), "{items:?}");
    assert_eq!(state_of(&sense[0]), Some(json!("removed")), "{items:?}");
    assert_eq!(state_of(&sense[1]), Some(json!("reset")), "{items:?}");
}

/// «Применять самой»: the night applies what it found; «Откатить ночь» takes it away and the night's day is read again
/// by the next one. A member who reads no journal is refused the page.
#[tokio::test]
async fn a_night_applied_by_itself_is_rolled_back() {
    let (gateway, admin) = gateway().await;
    a_day(&gateway);
    let switches = json!({ "on": true, "apply": true });
    let view = message(gateway.put(LESSONS).signed(&admin).json(&switches), StatusCode::OK).await;
    assert_eq!((view["on"].as_bool(), view["apply"].as_bool()), (Some(true), Some(true)));
    let night = a_night(&gateway, &admin).await;
    let id = night["id"].as_str().unwrap().to_string();
    let view = message(gateway.get(LESSONS).signed(&admin), StatusCode::OK).await;
    assert_eq!(states(&view), ["applied"; 3]);

    message(gateway.post(&format!("/api/v1/sleep/runs/{id}/rollback")).signed(&admin), StatusCode::OK).await;
    let view = message(gateway.get(LESSONS).signed(&admin), StatusCode::OK).await;
    assert_eq!(view["examples"], json!([]));
    assert_eq!(reviews(&gateway), ["rolled_back"; 3]);
    let run = message(gateway.get(&format!("/api/v1/sleep/runs/{id}")).signed(&admin), StatusCode::OK).await;
    let items = run["details"]["sense_lessons"]["items"].as_array().cloned().unwrap_or_default();
    assert!(items.len() == 3 && items.iter().all(|item| item["state"] == "rolled_back"), "{items:?}");
    a_night(&gateway, &admin).await;
    let view = message(gateway.get(LESSONS).signed(&admin), StatusCode::OK).await;
    assert_eq!(states(&view), ["applied"; 3], "the day read again");

    let add = json!({ "name": "Аня", "password": "anya-password", "role": "member" });
    message(gateway.post("/api/v1/users").signed(&admin).json(&add), StatusCode::CREATED).await;
    let login = json!({ "name": "Аня", "password": "anya-password" });
    let anya = message(gateway.post("/api/v1/auth/login").json(&login), StatusCode::OK).await;
    let token = anya["token"].as_str().unwrap();
    assert_eq!(status(gateway.get(LESSONS).signed(token)).await, StatusCode::FORBIDDEN);
    let reset = gateway.post(&format!("{LESSONS}/reset")).signed(token);
    assert_eq!(status(reset).await, StatusCode::FORBIDDEN);
}
