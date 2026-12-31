//! Whose «да» allows a dangerous step, on a whole gateway (docs/plans/dangerous-yes.md): typed words, the setting «Кто
//! может разрешать», and the other settings that hand out as much as a yes does.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};

use super::phone_samples::{are_kept, before, Sample, PARTS};
use super::results_routes::{Answer as Got, Home, ANYA, BOSS};
use crate::core::danger::Danger;
use crate::core::identity::principal::{api_key_principal, Principal};
use crate::course::{self, kinds, Filter};
use crate::mcp::sheet;
use crate::platform::http::UpOrigin;
use crate::talk::system::stand_in::StandIn;
use crate::talk::system::Question;
use crate::talk::works::Work;
use crate::talk::COMPUTER;
use crate::utils::time::now_ms;

/// Where a request comes from, of the places a person may be at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    /// The panel at home.
    Window,
    /// The panel over the internet.
    Outside,
    /// The phone's app: at home, and away.
    Phone,
    PhoneAway,
    /// The tab «Пульт» of the phone's app.
    PhonePage,
}

impl Home {
    async fn from(&self, at: At, who: Principal, method: &str, path: &str, body: Value) -> Got {
        let sent = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let request = Request::builder().method(method).uri(format!("/api/v1/{path}"));
        let mut request = request.header("content-type", "application/json").header("accept-language", "ru");
        if matches!(at, At::Phone | At::PhoneAway) {
            request = request.header("x-duowave-client", PARTS);
        }
        let mut request = request.body(sent).unwrap();
        request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0))));
        let phone = matches!(at, At::Phone | At::PhoneAway | At::PhonePage);
        let near = !matches!(at, At::Outside | At::PhoneAway);
        request.extensions_mut().insert(UpOrigin { entry: "p-1".into(), principal: who, near, phone });
        self.send(request).await
    }

    /// The home's agent asks to allow a step of this kind in a chat of its own: the work, and the chat.
    async fn risky(&self, danger: Danger) -> (Arc<StandIn>, Work, String) {
        let hub = sheet::Hub::command("ДиВи".into(), None, "send".into(), None);
        let title = format!("Дело {}", crate::utils::ids::random_hex(3));
        self.asked_with(&title, danger, sheet::build(None, hub)).await
    }

    /// The same with this sheet, said aloud at the computer: a «да» there is an answer to it.
    async fn asked_with(&self, title: &str, danger: Danger, sheet: Value) -> (Arc<StandIn>, Work, String) {
        let made = json!({ "title": title });
        let project = self.from(At::Window, BOSS.principal(), "POST", "talk/threads", made).await.said();
        let project = project["id"].as_str().unwrap().to_string();
        let agent = self.leads(&format!("agent-{project}"), "Агент", StandIn::full("").can);
        let work = self.begins(&agent, "сделай дело", &project, None, title);
        self.asks_more(&agent, &work, "a-1", danger, sheet).await;
        (agent, work, project)
    }

    /// One more question of the same work, said aloud at the computer.
    async fn asks_more(&self, agent: &StandIn, work: &Work, id: &str, danger: Danger, sheet: Value) {
        let asked = Question { danger: Some(danger), sheet: Some(sheet), ..before(id, "send", "") };
        self.asks(agent, work, asked).await;
        self.app.talk.said_on(&work.id, COMPUTER);
    }

    fn waits(&self, work: &Work) -> bool {
        self.app.talk.works().get(&work.id).unwrap().question.is_some_and(|asked| asked.outcome.is_none())
    }

    /// Words typed in a chat, and what the chat answered.
    async fn types(&self, at: At, thread: &str, words: &str, more: Value) -> String {
        let mut body = json!({ "text": words, "via": "text", "thread": thread });
        body.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        let said = self.from(at, BOSS.principal(), "POST", "talk", body).await.said();
        said["said"].as_str().unwrap_or_default().to_string()
    }
}

/// Fault 2 of the plan: a typed «да» went round the check. It is a tap at the place it is typed at: the ordinary one
/// counts there, the most dangerous one only in the window at home, and words nobody typed never.
#[tokio::test]
async fn a_typed_yes_counts_where_a_tap_would() {
    let home = Home::new();
    home.app.chat.start();
    for (danger, at, more, counts) in [
        (Danger::Money, At::PhoneAway, json!({}), false),
        (Danger::Money, At::Outside, json!({}), false),
        (Danger::Money, At::Window, json!({ "ready": true }), false),
        (Danger::Money, At::Window, json!({}), true),
        (Danger::Command, At::Window, json!({ "ready": true }), false),
        (Danger::Command, At::PhoneAway, json!({}), true),
        (Danger::Outside, At::Outside, json!({}), true),
        (Danger::Outside, At::PhonePage, json!({}), true),
    ] {
        let (_, work, chat) = home.risky(danger).await;
        let said = home.types(at, &chat, "да", more.clone()).await;
        assert_eq!(!home.waits(&work), counts, "{danger:?} from {at:?} {more}: {said}");
        // A no counts from everywhere, and frees the home for the next.
        home.types(at, &chat, "нет", json!({})).await;
        assert!(!home.waits(&work), "a no to {danger:?} from {at:?}");
    }
}

/// «Кто может разрешать»: whoever sees the people reads it, a signed-in admin changes it in the window at home, and
/// nobody else does. Each change is in the event log.
#[tokio::test]
async fn who_may_allow_is_changed_only_by_an_admin_at_home() {
    let home = Home::new();
    let (boss, key) = (BOSS.principal(), api_key_principal("k1", "script", &["*".into()]));
    let path = "household/yes";
    let first = json!({ "phone": "all", "computer_voice": "but_most", "speaker": "none", "outside": "but_most",
        "desk_by_voice": true, "change": true });
    assert_eq!(home.from(At::Window, boss.clone(), "GET", path, Value::Null).await.said(), first);
    let speaker = json!({ "speaker": "all" });
    for (at, who) in [
        (At::Outside, boss.clone()),
        (At::Phone, boss.clone()),
        (At::PhoneAway, boss.clone()),
        (At::PhonePage, boss.clone()),
        (At::Window, ANYA.principal()),
        (At::Window, key),
    ] {
        let seen = home.from(at, who.clone(), "GET", path, Value::Null).await.said();
        assert_eq!((&seen["speaker"], &seen["change"]), (&json!("none"), &json!(false)), "{at:?} {}", who.name);
        let refused = home.from(at, who, "PUT", path, speaker.clone()).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{at:?}: {}", refused.text());
    }
    let put = |body: Value| home.from(At::Window, boss.clone(), "PUT", path, body);
    let wrong = put(json!({ "speaker": "everything" })).await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST, "{}", wrong.text());
    let changed = put(speaker).await.said();
    assert_eq!((&changed["speaker"], &changed["phone"]), (&json!("all"), &json!("all")), "the others stay");
    assert_eq!(home.app.talk.yes_from().speaker, crate::core::danger::Allows::All, "the rule reads it at once");
    put(json!({ "speaker": "all" })).await.said();
    put(json!({ "desk_by_voice": false })).await.said();

    course::flush(&home.app.db);
    let filter = Filter { kinds: vec![kinds::SETTINGS_YES.into()], ..Filter::default() };
    let kept = course::read(&home.app.db, &filter).unwrap();
    assert_eq!(kept.len(), 2, "the same again changes nothing");
    let speaker = kept.iter().map(|kept| kept.event.data.clone().unwrap()).find(|data| data["to"]["speaker"] == "all");
    assert_eq!(speaker.unwrap()["from"]["speaker"], json!("none"));
    assert!(kept.iter().all(|kept| kept.event.who == "person-p-boss"));
}

/// Fault 7: what a voice may give an agent, and what an agent may do in a folder, were changed from anywhere.
#[tokio::test]
async fn what_hands_out_as_much_as_a_yes_is_changed_only_at_home() {
    let home = Home::new();
    let folder = json!({ "path": "/nowhere" });
    for (method, path, body) in [
        ("PUT", "household", json!({ "agent": "all" })),
        ("POST", "work-folders", folder.clone()),
        ("PUT", "work-folders/f-1", folder),
    ] {
        for at in [At::Outside, At::Phone, At::PhonePage] {
            let refused = home.from(at, BOSS.principal(), method, path, body.clone()).await;
            assert_eq!(refused.status, StatusCode::FORBIDDEN, "{method} {path} from {at:?}: {}", refused.text());
        }
        let taken = home.from(At::Window, BOSS.principal(), method, path, body).await;
        assert_ne!(taken.status, StatusCode::FORBIDDEN, "{method} {path}: {}", taken.text());
    }
}

/// What the agent was told, once it was told this many answers: an answer goes to it on its own, after the question has
/// closed.
async fn told(agent: &StandIn, answers: usize) -> Vec<(String, crate::talk::system::Reply)> {
    for _ in 0..200 {
        if agent.replies().len() >= answers {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    agent.replies()
}

/// The question's own system hears the yes.
#[tokio::test]
async fn a_yes_that_counts_reaches_the_one_who_asked() {
    let home = Home::new();
    home.app.chat.start();
    let (agent, work, chat) = home.risky(Danger::Outside).await;
    home.types(At::Window, &chat, "да", json!({})).await;
    assert!(!home.waits(&work));
    assert_eq!(told(&agent, 1).await, [("a-1".to_string(), crate::talk::system::Reply::Yes)]);
}

/// «Чутьё» as a test gives it: how each phrase is read, and the questions it was asked.
struct Reads {
    picks: &'static [(&'static str, &'static str)],
    /// How long it thinks.
    waits: std::sync::Mutex<Option<std::time::Duration>>,
    asked: std::sync::Mutex<Vec<duowave_brain::sense::Question>>,
}

#[async_trait::async_trait]
impl duowave_brain::sense::ModelStep for Reads {
    fn by(&self) -> duowave_brain::sense::By {
        duowave_brain::sense::By::Model
    }

    fn mode(&self, kind: duowave_brain::sense::Kind) -> duowave_brain::sense::Mode {
        match kind {
            duowave_brain::sense::Kind::Allow => duowave_brain::sense::Mode::On,
            _ => duowave_brain::sense::Mode::Off,
        }
    }

    async fn ask(
        &self,
        question: &duowave_brain::sense::Question,
    ) -> Result<duowave_brain::sense::Answer, duowave_brain::sense::Missed> {
        self.asked.lock().unwrap().push(question.clone());
        let waits = *self.waits.lock().unwrap();
        if let Some(waits) = waits {
            tokio::time::sleep(waits).await;
        }
        let pick = self.picks.iter().find(|(said, _)| *said == question.text).map_or("other", |(_, pick)| pick);
        let p = vec![(pick.to_string(), 0.97)];
        Ok(duowave_brain::sense::Answer { pick: Some(pick.into()), p, ..duowave_brain::sense::Answer::default() })
    }

    fn threshold(&self, _kind: duowave_brain::sense::Kind, _lang: &str) -> f32 {
        0.9
    }
}

impl Home {
    fn reads(&self, picks: &'static [(&'static str, &'static str)], late: bool) -> Arc<Reads> {
        let waits = late.then(|| std::time::Duration::from_secs(10));
        let model = Arc::new(Reads { picks, waits: waits.into(), asked: Default::default() });
        let sense = duowave_brain::sense::Sense::new(Vec::new()).with_models(vec![model.clone()]);
        self.app.talk.set_sense(Arc::new(sense));
        model
    }

    /// Whether the payments and the rest of the most dangerous are allowed by voice at the computer.
    async fn by_voice_here(&self, allows: &str) {
        let body = json!({ "computer_voice": allows });
        self.from(At::Window, BOSS.principal(), "PUT", "household/yes", body).await.said();
    }

    /// Words said at the computer by the key, through the door of the ears; what was answered.
    async fn hears(&self, words: &str) -> String {
        self.hears_at(COMPUTER, crate::door::Kind::Computer, words).await
    }

    /// The same at a speaker of the home.
    async fn speaker_hears(&self, words: &str) -> String {
        self.hears_at("kitchen", crate::door::Kind::Station, words).await
    }

    async fn hears_at(&self, device: &str, kind: crate::door::Kind, words: &str) -> String {
        use crate::door::{Thinking, What};
        use futures::StreamExt;
        let turn = format!("t-{}", crate::utils::ids::random_hex(4));
        let mut phrase =
            super::thinking::phrase(&turn, words, crate::door::Opened::Button, crate::door::Context::default());
        (phrase.place.device, phrase.place.kind) = (device.into(), kind);
        let events: Vec<_> = self.app.thinking.phrase(phrase).collect().await;
        let said = events.into_iter().filter_map(|event| match event.what {
            What::Say { text, .. } => Some(text),
            _ => None,
        });
        said.collect::<Vec<_>>().join(" ")
    }

    /// The card with the open question is on this computer's screen, whole or not.
    fn shows(&self, work: &Work, whole: bool) {
        let q = self.app.talk.works().get(&work.id).unwrap().question.unwrap().id;
        self.app.talk.asks_shown("panel", Some((&q, whole)));
    }
}

/// «Да, оплати» at the computer (stage 3): the setting first, then the card on the screen and the quiet around, then
/// the act named; a bare «да» allows no payment, and the hub tells what is missing each time.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_payment_is_allowed_by_voice_once_all_of_it_is_there() {
    use crate::core::danger::Quiet;
    use std::sync::atomic::{AtomicBool, Ordering};
    let home = Home::new();
    home.app.chat.start();
    let (quiet, model) = (Arc::new(AtomicBool::new(true)), home.reads(&[], false));
    let sounds = quiet.clone();
    home.app.talk.set_quiet(Arc::new(move || if sounds.load(Ordering::SeqCst) { Quiet::Yes } else { Quiet::No }));

    let (agent, work, _) = home.risky(Danger::Money).await;
    home.shows(&work, true);
    let said = home.hears("да, оплати").await;
    assert!(home.waits(&work), "not switched on: {said}");
    assert!(said.contains("Разрешить") || said.contains("экран"), "{said}");

    home.by_voice_here("all").await;
    home.shows(&work, false);
    let said = home.hears("да, оплати").await;
    assert!(home.waits(&work) && !said.is_empty(), "the card is not seen whole: {said}");
    home.shows(&work, true);
    quiet.store(false, Ordering::SeqCst);
    let noisy = home.hears("да, оплати").await;
    assert!(home.waits(&work) && noisy != said, "something else sounds: {noisy}");
    quiet.store(true, Ordering::SeqCst);
    let bare = home.hears("да").await;
    assert!(home.waits(&work) && bare.contains("да, оплати"), "the act is not named: {bare}");
    home.hears("да, оплати").await;
    assert!(!home.waits(&work));
    assert_eq!(told(&agent, 1).await, [("a-1".to_string(), crate::talk::system::Reply::Yes)]);
    assert!(model.asked.lock().unwrap().is_empty(), "the pack read every one of them");

    // An ordinary step takes a bare yes, and that too only when it is seen and nothing else sounds.
    let (_, letter, _) = home.risky(Danger::Outside).await;
    home.hears("да").await;
    assert!(home.waits(&letter), "nobody saw it");
    home.shows(&letter, true);
    quiet.store(false, Ordering::SeqCst);
    home.hears("да").await;
    assert!(home.waits(&letter), "something else sounds");
    quiet.store(true, Ordering::SeqCst);
    home.hears("да").await;
    assert!(!home.waits(&letter));
}

/// Living words go to a model: it is told the kind of the act and never the one who asks, its «allow» counts only with
/// its words in the phrase, and its silence is no yes, but a word on how to say one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_yes_in_living_words_is_read_by_a_model() {
    let home = Home::new();
    home.app.chat.start();
    home.by_voice_here("all").await;
    home.app.talk.set_quiet(Arc::new(|| crate::core::danger::Quiet::Yes));
    let model = home.reads(
        &[
            ("ну валяй, проводи платёж", "allow"),
            ("ну пожалуй что можно", "bare"),
            ("ой, это дороговато, обойдёмся", "refuse"),
            ("оплати, если это со скидкой", "other"),
        ],
        false,
    );
    let (_, work, _) = home.risky(Danger::Money).await;
    home.shows(&work, true);
    home.hears("ну пожалуй что можно").await;
    assert!(home.waits(&work), "agreeing in general allows no payment");
    home.hears("оплати, если это со скидкой").await;
    assert!(home.waits(&work), "a condition is no yes");
    home.hears("ну валяй, проводи платёж").await;
    assert!(!home.waits(&work));
    {
        let asked = model.asked.lock().unwrap();
        let told = asked.iter().map(|question| format!("{:?}", question.state)).collect::<String>();
        assert!(told.contains("payment") && !told.contains("Дело") && !told.contains("send"), "{told}");
    }

    let (agent, work, _) = home.risky(Danger::Money).await;
    home.hears("ой, это дороговато, обойдёмся").await;
    assert!(!home.waits(&work), "a no in any words counts");
    assert_eq!(told(&agent, 1).await, [("a-1".to_string(), crate::talk::system::Reply::No)]);

    home.reads(&[], true);
    let (_, work, _) = home.risky(Danger::Money).await;
    home.shows(&work, true);
    let said = home.hears("ну ладно, оплачивай там уже как-нибудь").await;
    assert!(home.waits(&work) && said.contains("да, оплати"), "nobody could tell in time: {said}");
}

/// The voice at a speaker (stage 4): nothing dangerous as it comes, and a no always; switched on, every act is named,
/// the ordinary one too; a payment and a command never, whatever the setting says.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_speaker_allows_what_is_named_and_never_a_payment_or_a_command() {
    let home = Home::new();
    home.app.chat.start();
    let model = home.reads(&[("ну валяй, шли уже письмо", "allow")], false);
    let at_speaker = |work: &Work| home.app.talk.said_on(&work.id, "kitchen");
    let (_, letter, _) = home.risky(Danger::Outside).await;
    at_speaker(&letter);
    let said = home.speaker_hears("да, отправь").await;
    assert!(home.waits(&letter) && said.contains("экран"), "off as it comes: {said}");
    home.speaker_hears("нет").await;
    assert!(!home.waits(&letter), "a no counts from everywhere");
    assert!(model.asked.lock().unwrap().is_empty());

    let on = json!({ "speaker": "all" });
    home.from(At::Window, BOSS.principal(), "PUT", "household/yes", on).await.said();
    let (_, letter, _) = home.risky(Danger::Outside).await;
    at_speaker(&letter);
    let bare = home.speaker_hears("да").await;
    assert!(home.waits(&letter) && bare.contains("да, отправь"), "{bare}");
    home.speaker_hears("да, отправь").await;
    assert!(!home.waits(&letter));
    let (_, letter, _) = home.risky(Danger::Outside).await;
    at_speaker(&letter);
    home.speaker_hears("ну валяй, шли уже письмо").await;
    assert!(!home.waits(&letter), "living words name it too");

    let mut told = Vec::new();
    for (danger, words) in [(Danger::Money, "да, оплати"), (Danger::Command, "да, выполни")] {
        let (_, work, _) = home.risky(danger).await;
        at_speaker(&work);
        let said = home.speaker_hears(words).await;
        assert!(home.waits(&work), "{danger:?}: {said}");
        told.push(said);
        home.speaker_hears("нет").await;
        assert!(!home.waits(&work));
    }
    assert_ne!(told[0], told[1], "each is told why");
}

/// One yes, one act: a yes sent twice by a broken line, and one a model thought over while the question changed, are
/// not the yes of the next question.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_yes_is_never_the_next_questions() {
    let home = Home::new();
    home.app.chat.start();
    let hub = || sheet::Hub::command("ДиВи".into(), None, "send".into(), None);
    let (agent, work, chat) = home.risky(Danger::Outside).await;
    let once = json!({ "once": "phrase-1" });
    home.types(At::Window, &chat, "да", once.clone()).await;
    assert!(!home.waits(&work));
    home.asks_more(&agent, &work, "a-2", Danger::Outside, sheet::build(None, hub())).await;
    home.types(At::Window, &chat, "да", once).await;
    assert!(home.waits(&work), "the same phrase once more is no new yes");
    home.types(At::Window, &chat, "да", json!({})).await;
    assert_eq!(told(&agent, 2).await.len(), 2);

    // The model thinks, and the person answers on the screen meanwhile: the next question stands there by then.
    home.by_voice_here("all").await;
    home.app.talk.set_quiet(Arc::new(|| crate::core::danger::Quiet::Yes));
    let words = "ну валяй, проводи платёж";
    let model = home.reads(&[("ну валяй, проводи платёж", "allow")], false);
    *model.waits.lock().unwrap() = Some(std::time::Duration::from_millis(700));
    home.asks_more(&agent, &work, "a-3", Danger::Money, sheet::build(None, hub())).await;
    home.shows(&work, true);
    let changed = async {
        while model.asked.lock().unwrap().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        home.types(At::Window, &chat, "нет", json!({})).await;
        home.asks_more(&agent, &work, "a-4", Danger::Money, sheet::build(None, hub())).await;
        home.shows(&work, true);
    };
    let (said, ()) = tokio::join!(home.hears(words), changed);
    assert!(home.waits(&work), "a yes to the payment before: {said}");
    assert_eq!(told(&agent, 3).await.last().unwrap().0, "a-3", "answered on the screen, and nothing after it");
}

/// What both phone apps are built against (docs/plans/phone-yes.md, «Samples»), written by the phones' own samples' rule
/// (`phone_samples`): the feed with an ordinary step, a payment and a long command; a task's talk with the payment's
/// sheet; and what the hub says to a tap it takes, refuses, or finds too late.
#[tokio::test]
async fn the_samples_of_a_yes_are_what_a_phone_gets() {
    let mut samples = Vec::new();
    let mut keep = |name: &'static str, began: u64, got: Got| {
        let answer = serde_json::from_str::<Value>(&got.text()).unwrap()["message"].clone();
        samples.push(Sample { name, began, code: got.status.as_u16(), answer, ..Sample::default() });
    };
    let phone = |home: &'static Home, method: &'static str, path: String, body: Value| async move {
        home.from(At::PhoneAway, BOSS.principal(), method, &path, body).await
    };
    let home_of = || -> (&'static Home, u64) {
        let home: &'static Home = Box::leak(Box::new(Home::new()));
        home.app.chat.start();
        (home, now_ms())
    };

    let (home, began) = home_of();
    let letter = json!({ "wants": "отправить письмо Лене", "icon": "letter" });
    let hub = || sheet::Hub { code: None, ..sheet::Hub::command("Агент".into(), None, String::new(), None) };
    home.asked_with("Письмо Лене", Danger::Outside, sheet::build(Some(&letter), hub())).await;
    keep("now-ordinary", began, phone(home, "GET", "client/now".into(), Value::Null).await);

    let (home, began) = home_of();
    let long =
        (1..=24).map(|n| format!("python3 resize.py --photo \"Набережная {n}.jpg\"")).collect::<Vec<_>>().join("\n");
    let command =
        sheet::Hub::command("Агент".into(), None, long, Some("Запускает программу, которую написал сам".into()));
    let (_, work, _) = home.asked_with("Фотографии", Danger::Command, sheet::build(None, command)).await;
    keep("now-long-command", began, phone(home, "GET", "client/now".into(), Value::Null).await);
    let talk = format!("talk/tasks/{}/messages", work.task);
    keep("task-talk-long-command", began, phone(home, "GET", talk, Value::Null).await);

    let (home, began) = home_of();
    let seats =
        json!({ "wants": "оплатить два места", "icon": "ticket", "total": { "label": "К оплате", "sum": "3 490 ₽" } });
    let (_, work, _) = home.asked_with("Билеты в кино", Danger::Money, sheet::build(Some(&seats), hub())).await;
    let now = phone(home, "GET", "client/now".into(), Value::Null).await;
    let first = now.said()["sections"][0]["cards"][0]["card"]["buttons"][0].clone();
    assert_eq!((&first["tap"], first["unlock"]["why"].is_string()), (&json!("answer"), true), "{first}");
    keep("now-payment", began, now);
    let talk = format!("talk/tasks/{}/messages", work.task);
    keep("task-talk-payment", began, phone(home, "GET", talk, Value::Null).await);
    let tap = |with: Value, unlocked: bool| {
        let mut body = json!({ "card": format!("work:{}", work.id), "tap": "answer", "with": with });
        if unlocked {
            body["unlocked"] = json!(true);
        }
        phone(home, "POST", "client/tap".into(), body)
    };
    let refused = tap(first["with"].clone(), false).await;
    assert_eq!((refused.status, home.waits(&work)), (StatusCode::FORBIDDEN, true), "{}", refused.text());
    keep("tap-refused", began, refused);
    let closed = tap(json!({ "answer": "yes", "q": "0000old0" }), true).await;
    assert_eq!((closed.status, home.waits(&work)), (StatusCode::CONFLICT, true), "{}", closed.text());
    keep("tap-closed", began, closed);
    let taken = tap(first["with"].clone(), true).await;
    assert_eq!((taken.status, home.waits(&work)), (StatusCode::OK, false), "{}", taken.text());
    keep("tap-taken", began, taken);
    are_kept("phone-yes/samples", &[], samples);
}
