//! The computer's timers end to end (stage 6 of docs/plans/agent-first-decisions.md): the gateway keeps them and rings
//! them itself once something rings them — the computer's voice channel, here a bell the test hangs in its place.
//! Typed to the computer, «поставь таймер на три минуты» sets a real one, backed by an ok receipt, so the check of the
//! answer stays quiet; «Сейчас» lists it and its card cancels it; the face lists them and cancels one by its name.
//! One rings at its time and waits in «Сейчас» for its «Стоп»; «стоп» or «хватит» said to the computer, the card's
//! «Стоп» or the pill's stop it. One that came due while the gateway was down rings at start, an older one is dropped.
//! Each step is an event of the course. Whatever the computer owns so is offered, and nothing in the face's prompt
//! speaks against it, with a speaker on the line or none. A station's timer still goes to the station:
//! tests/station.rs. Each test starts its own gateway with a fake brain and signs in from scratch.

mod fakes;
mod support;

use std::sync::{Arc, Mutex};

use duowave::skills::own::timers_skill::{Ringer, StoredTimer, TimerView, RINGING_MS};
use fakes::{ChatStub, Scripted};
use reqwest::StatusCode;
use serde_json::{json, Value};
use support::{bearer, message, Gateway};

const COMPUTER: &str = "computer";

trait Signed {
    fn signed(self, token: &str) -> Self;
}

impl Signed for reqwest::RequestBuilder {
    fn signed(self, token: &str) -> Self {
        let (name, value) = bearer(token);
        self.header(name, value)
    }
}

/// The computer's voice channel as the test plays it: what it was shown, and the lines it rang.
#[derive(Default)]
struct Bell {
    shown: Mutex<Vec<Vec<TimerView>>>,
    rang: Mutex<Vec<String>>,
}

impl Ringer for Bell {
    fn timers(&self, device: &str, timers: Vec<TimerView>) {
        assert_eq!(device, COMPUTER);
        self.shown.lock().unwrap().push(timers);
    }

    fn rang(&self, device: &str, _timer: &TimerView, line: &str) {
        assert_eq!(device, COMPUTER);
        self.rang.lock().unwrap().push(line.to_string());
    }
}

impl Bell {
    fn last(&self) -> Vec<TimerView> {
        self.shown.lock().unwrap().last().cloned().unwrap_or_default()
    }

    fn rang(&self) -> Vec<String> {
        self.rang.lock().unwrap().clone()
    }
}

/// The face as the test plays it: a timer's phrase gets its tool's call, by its words, and once the tool answered, the
/// tool's words — none when the tool's own line was said already (fix 4 of docs/plans/continuous-talk-b9-fixes.md: an
/// act is told by its receipt's line, never in the face's words). «Чутьё»'s check of the answer reads the claim and
/// backs it only with an ok receipt of a timer's call.
fn face_with_timers(llm: &ChatStub) {
    llm.set_responder(|request| {
        if !offers_timers(request) {
            return None;
        }
        let messages = request["messages"].as_array().cloned().unwrap_or_default();
        if let Some(answer) = messages.last().filter(|message| message["role"] == "tool") {
            let content = answer["content"].as_str().unwrap_or_default();
            let words = if content.contains("(said to the person already") { "" } else { content };
            return Some(Scripted::reply(words));
        }
        let asked = fakes::agent_asked(request).to_lowercase();
        let call = if asked.contains("сколько осталось") {
            Scripted::call("manage_timer", json!({ "action": "status" }))
        } else if asked.contains("отмени таймер на чай") {
            Scripted::call("manage_timer", json!({ "action": "cancel", "name": "чай" }))
        } else if asked.contains("на чай на пять минут") {
            Scripted::call("set_timer", json!({ "seconds": 300, "name": "чай" }))
        } else if asked.contains("на десять минут") {
            Scripted::call("set_timer", json!({ "seconds": 600 }))
        } else if asked.contains("на одну секунду") {
            Scripted::call("set_timer", json!({ "seconds": 1 }))
        } else if asked.contains("на три минуты") {
            Scripted::call("set_timer", json!({ "seconds": 180 }))
        } else {
            return None;
        };
        Some(call)
    });
    llm.set_check(|prompt| {
        let backed =
            ["- set_timer", "- manage_timer"].iter().any(|call| prompt.contains(call)) && prompt.contains(": ok,");
        json!({ "claims": true, "what": "a timer was set", "backed": backed })
    });
}

/// The face's request, offered the computer's timers as its hands.
fn offers_timers(request: &Value) -> bool {
    request["tools"].as_array().is_some_and(|tools| tools.iter().any(|tool| tool["function"]["name"] == "set_timer"))
}

/// The face's rounds so far.
fn rounds(llm: &ChatStub) -> usize {
    llm.requests().iter().filter(|request| offers_timers(request)).count()
}

/// A gateway whose brain is the stub, signed in as its admin, with the bell in place of the computer's voice.
async fn gateway_with_bell(llm: &ChatStub) -> (Gateway, String, Arc<Bell>) {
    let vars = [("DIALOG_PROVIDER", "openai"), ("LLM_BASE_URL", llm.url.as_str()), ("LLM_MODEL", "test-llm")];
    let gateway = Gateway::start(&vars).await;
    let setup = message(
        gateway.post("/api/v1/auth/setup").json(&json!({ "password": "admin-password-1" })),
        StatusCode::CREATED,
    );
    let admin = setup.await["token"].as_str().expect("a token").to_string();
    let bell = Arc::new(Bell::default());
    gateway.app.skills.timers.attach_ringer(bell.clone());
    (gateway, admin, bell)
}

async fn said(gateway: &Gateway, admin: &str, text: &str) -> String {
    answered(gateway, admin, text).await["said"].as_str().unwrap_or_default().to_string()
}

/// The answer as the chat shows it: a list stays in it, the voice says only its first line (dialog/voice_part.rs).
async fn shown(gateway: &Gateway, admin: &str, text: &str) -> String {
    let answer = answered(gateway, admin, text).await;
    answer["written"].as_str().or(answer["said"].as_str()).unwrap_or_default().to_string()
}

async fn answered(gateway: &Gateway, admin: &str, text: &str) -> Value {
    message(gateway.post("/api/v1/talk").signed(admin).json(&json!({ "text": text })), StatusCode::OK).await
}

/// «Сейчас»'s cards of the computer's timers, by section.
async fn timer_cards(gateway: &Gateway, admin: &str, section: &str) -> Vec<Value> {
    let now = message(gateway.get("/api/v1/client/now").signed(admin), StatusCode::OK).await;
    now["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|one| one["id"] == section)
        .flat_map(|one| one["cards"].as_array().cloned().unwrap_or_default())
        .filter(|card| card["from"]["kind"] == "timer")
        .collect()
}

/// The course's timer events (rule 4) as `kind by`, once the writer's queue is in the table.
fn timer_events(gateway: &Gateway) -> Vec<String> {
    events(gateway, "timer.")
        .into_iter()
        .map(|event| match event.data.as_ref().and_then(|data| data["by"].as_str()) {
            Some(by) => format!("{} {by}", event.kind),
            None => event.kind,
        })
        .collect()
}

fn events(gateway: &Gateway, kind: &str) -> Vec<duowave::course::Event> {
    duowave::course::flush(&gateway.app.db);
    let filter = duowave::course::Filter { kinds: vec![kind.into()], ..duowave::course::Filter::default() };
    let mut stored = duowave::course::read(&gateway.app.db, &filter).unwrap();
    stored.sort_by_key(|stored| stored.id);
    stored.into_iter().map(|stored| stored.event).collect()
}

fn now_ms() -> u64 {
    duowave::utils::time::now_ms()
}

/// Finding 26 of the hand check of 09.12, the other half: «поставь таймер на три минуты» typed to the computer sets a
/// timer the gateway keeps — no station is told —, and the tool's own line is said (fix 4): the face adds no words of
/// its own, so the check has nothing to read. «Сейчас» counts it down with «Отменить».
#[tokio::test]
async fn a_timer_typed_to_the_computer_is_set_with_an_ok_receipt_and_counted_down_in_now() {
    let llm = ChatStub::start().await;
    face_with_timers(&llm);
    let (gateway, admin, bell) = gateway_with_bell(&llm).await;

    let answer = said(&gateway, &admin, "Поставь таймер на три минуты").await;
    assert_eq!(answer, "Хорошо. 3 минуты. Отсчёт пошёл.", "the tool's own line, nothing taken back");
    let face =
        llm.requests().into_iter().find(|request| request["tools"].as_array().is_some_and(|tools| !tools.is_empty()));
    let face = face.expect("the face's round");
    assert!(fakes::tool_answers(&face).is_empty(), "its first round");
    let offered: Vec<String> = face["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_string))
        .collect();
    assert!(offered.iter().any(|name| name == "set_timer") && offered.iter().any(|name| name == "manage_timer"));
    assert!(!offered.iter().any(|name| name == "set_alarm"), "the computer's own hands only: {offered:?}");
    // The act was told by its receipt's line and the face wrote nothing of its own: nothing for the check to read.
    assert!(llm.checked().is_empty(), "no words of the face's own, no check");

    let kept = gateway.app.skills.timers.views(COMPUTER, None, now_ms());
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!((kept[0].seconds, kept[0].source, kept[0].ringing), (180, "computer", false));
    assert_eq!(bell.last().len(), 1, "the pill is shown it at once");

    let going = timer_cards(&gateway, &admin, "going").await;
    assert_eq!(going.len(), 1, "{going:?}");
    assert_eq!(going[0]["id"], format!("timer:{}", kept[0].id));
    assert_eq!(going[0]["title"], "Таймер на 3 минуты");
    assert_eq!(
        (going[0]["card"]["rings"][0]["total"].clone(), going[0]["verb"]["tap"].clone()),
        (json!(180), json!("cancel"))
    );

    let set = events(&gateway, "timer.set");
    assert_eq!(set.len(), 1);
    let data = set[0].data.clone().unwrap_or_default();
    assert_eq!(
        (data["device"].clone(), data["seconds"].clone(), data["kept"].clone()),
        (json!(COMPUTER), json!(180), json!(true))
    );
    assert!(set[0].who.starts_with("person-"), "{:?}", set[0]);
    assert!(events(&gateway, "receipt.missing").is_empty(), "the check stays quiet");
    gateway.stop().await;
}

/// The desktop app starts its gateway again inside itself (after the first password, on a new port): the timer's line
/// stands in the chat of the gateway that answers, not of the one before.
#[tokio::test]
async fn a_timers_line_stands_in_the_chat_of_the_gateway_that_answers() {
    let llm = ChatStub::start().await;
    face_with_timers(&llm);
    let (before, _, _before_bell) = gateway_with_bell(&llm).await;
    let (gateway, admin, _bell) = gateway_with_bell(&llm).await;
    said(&gateway, &admin, "Поставь таймер на три минуты").await;

    let threads = message(gateway.get("/api/v1/talk/threads").signed(&admin), StatusCode::OK).await;
    let main = format!("/api/v1/talk/threads/{}/messages", threads["main"]["id"].as_str().expect("a general chat"));
    let mut cards = Vec::new();
    for _ in 0..300 {
        let page = message(gateway.get(&main).signed(&admin), StatusCode::OK).await;
        let lines = page["lines"].as_array().cloned().unwrap_or_default();
        cards = lines.into_iter().map(|line| line["card"].clone()).filter(|card| card["kind"] == "timer").collect();
        if !cards.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(cards.len(), 1, "the timer's line under the answer");
    before.stop().await;
    gateway.stop().await;
}

/// The face lists every timer of the computer and cancels one by its name; «Сейчас»'s card cancels the other. A
/// cancel by voice and by a button are told apart in the course.
#[tokio::test]
async fn the_face_lists_the_computers_timers_and_cancels_one_by_its_name_and_a_card_the_other() {
    let llm = ChatStub::start().await;
    face_with_timers(&llm);
    let (gateway, admin, bell) = gateway_with_bell(&llm).await;

    let tea = said(&gateway, &admin, "Поставь таймер на чай на пять минут").await;
    assert_eq!(tea, "Хорошо. Таймер «чай» на 5 минут. Отсчёт пошёл.");
    said(&gateway, &admin, "Поставь таймер на десять минут").await;
    assert_eq!(bell.last().len(), 2);

    let left = shown(&gateway, &admin, "Сколько осталось на таймере?").await;
    assert!(
        left.contains("The countdown timers here (2)") && left.contains("«чай»"),
        "the face gets every timer: {left}"
    );

    let cancelled = said(&gateway, &admin, "Отмени таймер на чай").await;
    assert_eq!(cancelled, "Таймер отменён.");
    let kept = gateway.app.skills.timers.views(COMPUTER, None, now_ms());
    assert_eq!(kept.len(), 1, "the other goes on: {kept:?}");
    assert_eq!((kept[0].seconds, kept[0].name.clone()), (600, None));

    let card = timer_cards(&gateway, &admin, "going").await.remove(0);
    let tapped = message(
        gateway.post("/api/v1/client/tap").signed(&admin).json(&json!({ "card": card["id"], "tap": "cancel" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(tapped["said"], "Таймер отменён.");
    assert!(gateway.app.skills.timers.views(COMPUTER, None, now_ms()).is_empty() && bell.last().is_empty());
    assert!(timer_cards(&gateway, &admin, "going").await.is_empty());
    let again = gateway.post("/api/v1/client/tap").signed(&admin).json(&json!({ "card": card["id"], "tap": "cancel" }));
    message(again, StatusCode::NOT_FOUND).await;
    assert_eq!(timer_events(&gateway), ["timer.set", "timer.set", "timer.cancelled voice", "timer.cancelled button"]);
    gateway.stop().await;
}

/// It rings at its time: the bell says its line once, «Сейчас» shows it waiting for its «Стоп», and «стоп» or «хватит»
/// said to the computer stops it by the router's words for a station's ringing timer — no model round.
#[tokio::test]
async fn a_timer_rings_at_its_time_and_stop_said_to_the_computer_stops_it() {
    let llm = ChatStub::start().await;
    face_with_timers(&llm);
    let (gateway, admin, bell) = gateway_with_bell(&llm).await;

    said(&gateway, &admin, "Поставь таймер на одну секунду").await;
    assert!(support::until(5_000, || !bell.rang().is_empty()).await, "it rings at its time");
    assert_eq!(bell.rang(), ["Таймер на 1 секунду: время вышло."]);
    assert!(bell.last()[0].ringing, "the pill shows it ringing");
    let asking = timer_cards(&gateway, &admin, "asking").await;
    assert_eq!(asking.len(), 1, "{asking:?}");
    assert_eq!(
        (asking[0]["card"]["cap"].clone(), asking[0]["verb"]["tap"].clone()),
        (json!("Время вышло"), json!("stop"))
    );

    let before = rounds(&llm);
    let answer = said(&gateway, &admin, "Стоп").await;
    assert_eq!(answer, "", "a ringing timer stops in silence");
    assert_eq!(rounds(&llm), before, "no model round for it");
    assert!(bell.last().is_empty(), "the ring stops");
    assert!(gateway.app.skills.timers.ringing(COMPUTER, None, now_ms()).is_empty());
    assert!(timer_cards(&gateway, &admin, "asking").await.is_empty());
    assert_eq!(timer_events(&gateway), ["timer.set", "timer.rung", "timer.stopped voice"]);
    let stopped = events(&gateway, "timer.stopped").remove(0);
    assert!(stopped.who.starts_with("person-"), "{stopped:?}");

    // «Хватит» does the same, as on a station.
    said(&gateway, &admin, "Поставь таймер на одну секунду").await;
    assert!(support::until(5_000, || bell.rang().len() == 2).await, "the next one rings");
    assert_eq!(said(&gateway, &admin, "Хватит").await, "");
    assert!(gateway.app.skills.timers.ringing(COMPUTER, None, now_ms()).is_empty() && bell.last().is_empty());
    assert_eq!(rounds(&llm), before + 2, "only the set went to the model");
    gateway.stop().await;
}

/// «Сейчас»'s «Стоп» stops the one of its card; the pill's stops what rings still.
#[tokio::test]
async fn the_cards_stop_and_the_pills_stop_a_ringing_timer() {
    let llm = ChatStub::start().await;
    face_with_timers(&llm);
    let (gateway, admin, bell) = gateway_with_bell(&llm).await;

    said(&gateway, &admin, "Поставь таймер на одну секунду").await;
    said(&gateway, &admin, "Поставь таймер на одну секунду").await;
    assert!(support::until(5_000, || bell.rang().len() == 2).await, "both ring: {:?}", bell.rang());
    let asking = timer_cards(&gateway, &admin, "asking").await;
    assert_eq!(asking.len(), 2);
    let tapped = message(
        gateway.post("/api/v1/client/tap").signed(&admin).json(&json!({ "card": asking[0]["id"], "tap": "stop" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(tapped["said"], "Таймер остановлен.");
    assert_eq!(gateway.app.skills.timers.ringing(COMPUTER, None, now_ms()).len(), 1, "the other rings on");

    let pill = message(gateway.post("/api/v1/talk/voice/timers/stop").signed(&admin).json(&json!({})), StatusCode::OK);
    assert_eq!(pill.await["stopped"], 1);
    assert!(bell.last().is_empty());
    let nothing =
        message(gateway.post("/api/v1/talk/voice/timers/stop").signed(&admin).json(&json!({})), StatusCode::OK);
    assert_eq!(nothing.await["stopped"], 0, "nothing rings");
    let stops: Vec<String> =
        timer_events(&gateway).into_iter().filter(|kind| kind.starts_with("timer.stopped")).collect();
    assert_eq!(stops, ["timer.stopped button", "timer.stopped button"]);
    gateway.stop().await;
}

/// The gateway was down: a timer that came due meanwhile rings once something rings it, as long as it is less than
/// `RINGING_MS` late; an older one is dropped without a word, `timer.missed` in the course.
#[tokio::test]
async fn after_a_restart_a_timer_due_meanwhile_rings_and_an_older_one_is_dropped() {
    let llm = ChatStub::start().await;
    let (gateway, _admin, _bell) = gateway_with_bell(&llm).await;
    let now = now_ms() / 1000;
    let timer = |id: &str, start: u64| StoredTimer {
        id: id.into(),
        start,
        seconds: 60,
        paused_at: None,
        name: None,
        language: Some("ru".into()),
        course: None,
        rang_at: None,
    };
    // As the gateway left them: one due two minutes ago, one due eleven.
    let store = duowave::storage::StateStore::<StoredTimer>::open(gateway.app.db.clone(), "timers");
    store.set(COMPUTER, vec![timer("late", now - 180), timer("old", now - 60 - (RINGING_MS / 1000) - 60)]);

    let gateway = gateway.restart().await;
    duowave::course::flush(&gateway.app.db);
    assert!(support::until(5_000, || !events(&gateway, "timer.missed").is_empty()).await, "the old one is dropped");
    let bell = Arc::new(Bell::default());
    gateway.app.skills.timers.attach_ringer(bell.clone());
    assert!(support::until(5_000, || !bell.rang().is_empty()).await, "the late one rings at once");
    assert_eq!(bell.rang(), ["Таймер на 1 минуту: время вышло."]);
    let rung = events(&gateway, "timer.rung").remove(0).data.unwrap_or_default();
    assert!(rung["late_ms"].as_u64().is_some_and(|late| (120_000..RINGING_MS).contains(&late)), "{rung}");
    let missed = events(&gateway, "timer.missed").remove(0).data.unwrap_or_default();
    assert_eq!(missed["timer"], "old");
    assert!(missed["late_ms"].as_u64().is_some_and(|late| late >= RINGING_MS), "{missed}");
    gateway.stop().await;
}

/// The face's last round with tools: the one that answers the phrase.
fn face_round(llm: &ChatStub) -> Value {
    let requests = llm.requests();
    let face = requests.iter().rev().find(|request| request["tools"].as_array().is_some_and(|tools| !tools.is_empty()));
    face.cloned().expect("the face's round")
}

/// What the face was offered and told of the computer's hands (`own`), by the rule: every tool of what it owns and of
/// what needs no speaker, nothing else of a speaker's but what plays and how loud, which a speaker on the line is told
/// from here (31.12); the picture names what it owns «here too» and the rest of a speaker's «not here» (pointing to the
/// speaker when one is on the line); no other line names what it owns.
fn owned_and_nothing_against_it(face: &Value, own: &[String], speaker: bool) {
    use duowave::core::capabilities::{is_capability, CAPABILITY_NAMES};
    let prompt = face["messages"][0]["content"].as_str().unwrap_or_default();
    let offered: Vec<&str> =
        face["tools"].as_array().into_iter().flatten().filter_map(|tool| tool["function"]["name"].as_str()).collect();
    let owns = |name: &str| own.iter().any(|own| own == name);
    let told = |name: &str| speaker && duowave::skills::media::players::away(name);
    for spec in duowave::skills::tools::TOOLS.iter() {
        let name = spec.capability.as_str();
        let ours = !spec.capability.info().station || owns(name) || told(name);
        assert_eq!(offered.contains(&spec.tool.name.as_str()), ours, "{} with {own:?}: {offered:?}", spec.tool.name);
    }
    let listed = |head: &str| -> Vec<String> {
        let Some(line) = prompt.lines().find_map(|line| line.strip_prefix(head)) else { return Vec::new() };
        line.split('.').next().unwrap_or_default().split(", ").map(str::to_string).collect()
    };
    let spoken = |name: &str| name.replace('_', " ");
    let lacks: Vec<String> = CAPABILITY_NAMES
        .iter()
        .filter(|name| name.info().station && !owns(name.as_str()) && !told(name.as_str()))
        .map(|name| spoken(name.as_str()))
        .collect();
    assert_eq!(listed("- Here too, as on the speaker: "), own.iter().map(|name| spoken(name)).collect::<Vec<_>>());
    assert_eq!(listed("- Not here, the speaker's only: "), lacks, "{prompt}");
    assert_eq!(prompt.contains("they can ask you on the speaker"), speaker, "{prompt}");
    assert_eq!(prompt.contains("- The home's players, each told from here too"), speaker, "{prompt}");
    // Nothing else speaks of what it owns: by its name, or by the first word of its title in any form («таймеров»).
    for name in own {
        let title = is_capability(name).expect("a capability").info().title.to_lowercase();
        let word = title.split(|c: char| !c.is_alphabetic()).next().unwrap_or_default();
        let stem: String = word.chars().take(word.chars().count().saturating_sub(1)).collect();
        let english = spoken(name).trim_end_matches('s').to_string();
        for line in prompt.lines().filter(|line| !line.starts_with("- Here too")) {
            let lower = line.to_lowercase();
            assert!(!lower.contains(&stem) && !lower.contains(&english), "«{line}» speaks of {name}");
        }
    }
}

/// The hand check of 11.12 (docs/reviews/2026-12-11-stage-hand-check.md, finding 1): typed to the computer with a
/// station on the line, «поставь таймер на три минуты» was answered «Таймеры на этом компьютере мне пока не
/// подвластны — только на колонке», with `set_timer` offered. The computer's line of the prompt (the talk pack's
/// `here`) listed what a computer lacks, timers among them, against the picture. The owner's rule for the fix: what a
/// device has and lacks is said in one place, its picture, built from the hands it declares. So, with no speaker in
/// the home and with one on the line, whatever the computer owns is offered and nothing in its prompt speaks
/// against it. The stub face calls nothing: the prompt and the tools are what is checked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_the_computer_owns_is_offered_and_nothing_in_its_prompt_speaks_against_it() {
    let llm = ChatStub::start().await;
    llm.set_reply("Скажу, что здесь можно.");
    let yandex = fakes::gateway_yandex::GatewayYandex::start().await;
    let yandex_url = yandex.url();
    let gateway = Gateway::start(&[
        ("UNIPROXY_MODE", "gateway"),
        ("DIALOG_PROVIDER", "openai"),
        ("LLM_BASE_URL", &llm.url),
        ("LLM_MODEL", "test-llm"),
        ("YANDEX_UNIPROXY_URL", &yandex_url),
        ("STATION_PAIRING", "open"),
    ])
    .await;
    let setup = message(
        gateway.post("/api/v1/auth/setup").json(&json!({ "password": "admin-password-1" })),
        StatusCode::CREATED,
    );
    let admin = setup.await["token"].as_str().expect("a token").to_string();
    // Its voice rings its timers: the computer owns a capability of a speaker's.
    gateway.app.skills.timers.attach_ringer(Arc::new(Bell::default()));
    let own = duowave::talk::recent::own_of(&gateway.app.talk.home_devices(), COMPUTER);
    assert!(!own.is_empty(), "the computer owns none of a speaker's capabilities");

    said(&gateway, &admin, "Что ты здесь умеешь?").await;
    owned_and_nothing_against_it(&face_round(&llm), &own, false);

    let headers: &[(&str, &str)] =
        &[("user-agent", "WebSocket++/0.8.2"), ("x-uprx-oauth-token", "y0_test-secret"), ("x-uprx-uid", "123456")];
    let station = fakes::StationClient::connect(&format!("ws://127.0.0.1:{}/uni.ws", gateway.port), headers)
        .await
        .expect("the station connects");
    station.synchronize("sync-own").await;
    said(&gateway, &admin, "А что умеет колонка?").await;
    owned_and_nothing_against_it(&face_round(&llm), &own, true);
    station.close();
    gateway.stop().await;
}
