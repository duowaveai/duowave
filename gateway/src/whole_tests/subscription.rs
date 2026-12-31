//! The subscription's hearing and voice in a whole gateway (docs/plans/cloud-subscription.md, stage 2): a home signs
//! in at a pretend cloud hub, and the parts come, close and return as the owner's decision 4 says. And a home without
//! it, as every home is until a developer turns the subscription on («The switch» there): nothing of it is seen.

use std::sync::Arc;

use crate::app::App;
use crate::config::{Config, Env};
use crate::core::account::testing::{answered, example};
use crate::core::helpers::{DUOWAVE_BACK, DUOWAVE_OFF, DUOWAVE_SPENT};
use crate::helpers::home_voice::current;
use crate::links::subscription::look;
use crate::platform::http::Provides;
use crate::settings::definitions::{PanelMode, CLOUD_SPEECH, VOICE_PROVIDER};
use crate::speech::cloud_speech::{Part, Service};

pub(super) fn gateway(dir: &std::path::Path, role: &str) -> Arc<App> {
    gateway_with(dir, role, "")
}

/// A gateway whose state is kept in a folder (`state`), so another one built on it is the same home after a restart.
fn gateway_with(dir: &std::path::Path, role: &str, state: &str) -> Arc<App> {
    let data = dir.to_string_lossy().into_owned();
    let env = Env::from_pairs([
        ("STATE_DIR", state),
        ("DATA_DIR", data.as_str()),
        ("PLUGINS_BUNDLED", "false"),
        ("DUOWAVE_ROLE", role),
    ]);
    App::build(Config::for_tests(&env)).unwrap()
}

/// The contract's own account with every budget spent.
fn spent() -> serde_json::Value {
    let mut account = example();
    for pocket in account["budget"].as_array_mut().unwrap() {
        pocket["used"] = pocket["limit"].clone();
    }
    account
}

/// A pretend cloud hub: the contract's own account and two voices, one of the plan and one of another.
pub(super) async fn cloud_hub() -> String {
    cloud_hub_with(Arc::new(std::sync::atomic::AtomicBool::new(false))).await
}

/// The same, with a switch: while `is_spent` is set, the account it answers has every budget spent.
async fn cloud_hub_with(is_spent: Arc<std::sync::atomic::AtomicBool>) -> String {
    let account = move || {
        let is_spent = is_spent.clone();
        async move { axum::Json(if is_spent.load(std::sync::atomic::Ordering::Relaxed) { spent() } else { example() }) }
    };
    let voices = || async {
        axum::Json(serde_json::json!({
            "voices": [
                { "id": "vera", "title": "Vera", "languages": ["ru", "en"], "included": true },
                { "id": "mark", "title": "Mark", "languages": ["ru"], "included": false }
            ],
            "defaults": { "*": "vera" }
        }))
    };
    let app = axum::Router::new()
        .route("/v1/account", axum::routing::get(account))
        .route("/v1/audio/voices", axum::routing::get(voices));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    url
}

/// The subscription's voice (docs/plans/cloud-subscription.md, the owner's decision 4): a station nobody chose a
/// voice for speaks DuoWave's once the plan brings it, and stays with it while its budget is spent; a voice the owner
/// chose, Alice's too, stays, with DuoWave's one tap away.
#[tokio::test]
async fn a_station_with_no_voice_chosen_speaks_duowaves_once_the_plan_brings_it() {
    let hub = cloud_hub().await;
    let dir = tempfile::tempdir().unwrap();
    let station = gateway(dir.path(), "station");
    look(&station).await;
    assert!(!current(&station.provide()).cloud, "no account, no cloud voice");

    station.brain.sign_in_at(&hub);
    station.brain.read_account().await;
    look(&station).await;
    let cloud = station.cloud_speech.view();
    assert_eq!((cloud.hearing.service, cloud.voice.service), (Service::DUOWAVE, Service::DUOWAVE));
    assert!(cloud.hearing.ready && cloud.voice.ready, "{:?} {:?}", cloud.hearing.problem, cloud.voice.problem);
    let default = cloud.duowave.as_ref().and_then(|duowave| duowave.default_voice.clone());
    assert_eq!((cloud.voice.voice.as_deref(), default.as_deref()), (None, Some("vera")), "nobody chose: the default");
    let view = current(&station.provide());
    assert_eq!((view.chosen, view.cloud), ("cloud", true));
    assert_eq!(station.settings.get(&VOICE_PROVIDER, None).as_deref(), Some("mixed"));
    assert!(station.voice.cloud_speech().is_some(), "DuoWave speaks");

    // The budget is spent: the voice is silent, and it is still the station's choice in the window.
    answered(&station.brain.board(), &spent());
    assert!(station.voice.cloud_speech().is_none() && station.voice.cloud_set_up());
    assert_eq!(current(&station.provide()).chosen, "cloud");
    assert!(station.cloud_speech.view().voice.problem.is_some(), "and the window says why");

    // The owner chose Alice before the subscription: hers stays, and DuoWave's is there to pick.
    let other = tempfile::tempdir().unwrap();
    let alices = gateway(other.path(), "station");
    alices.voice.use_yandex();
    alices.settings.set(&VOICE_PROVIDER, &"yandex".to_string(), None).unwrap();
    alices.brain.sign_in_at(&hub);
    alices.brain.read_account().await;
    look(&alices).await;
    let view = current(&alices.provide());
    assert_eq!((view.chosen, view.cloud), ("alice", true));
    assert!(alices.cloud_speech.by_duowave(Part::Voice), "set up, not switched to");
}

/// A speaker without a computer in «Свой» stands on DuoWave's hearing and voice, and there is no Yandex in «Свой»: with
/// the budget spent it gives way to «Вместе» saying why, and comes back by itself when the budget is there again.
#[tokio::test]
async fn a_speaker_alone_leaves_its_own_mode_while_the_budget_is_spent_and_returns() {
    let hub = cloud_hub().await;
    let dir = tempfile::tempdir().unwrap();
    let station = gateway(dir.path(), "station");
    assert!(station.modes.switch(Some(&serde_json::json!("own")), None).is_err(), "nothing hears or speaks yet");
    station.brain.sign_in_at(&hub);
    station.brain.read_account().await;
    look(&station).await;
    station.modes.switch(Some(&serde_json::json!("own")), None).unwrap();
    assert_eq!(station.modes.current(), PanelMode::Own, "DuoWave hears and speaks for it");

    answered(&station.brain.board(), &spent());
    look(&station).await;
    let view = station.modes.view();
    assert_eq!(view.mode, PanelMode::Gateway);
    assert_eq!(view.auto.map(|auto| (auto.from, auto.reason)), Some((PanelMode::Own, DUOWAVE_SPENT.to_string())));
    assert!(station.modes.switch(Some(&serde_json::json!("own")), None).is_err(), "not while it would be deaf");

    answered(&station.brain.board(), &example());
    look(&station).await;
    assert_eq!((station.modes.current(), station.modes.view().auto), (PanelMode::Own, None), "{DUOWAVE_BACK}");

    // A person who chose «Вместе» stays there: only the gateway's own switch is undone.
    station.modes.switch(Some(&serde_json::json!("gateway")), None).unwrap();
    answered(&station.brain.board(), &spent());
    look(&station).await;
    answered(&station.brain.board(), &example());
    look(&station).await;
    assert_eq!(station.modes.current(), PanelMode::Gateway);
}

/// A start is no loss: the gateway knows who reaches DuoWave and the account's last answer as soon as it is built,
/// before anything is asked of the cloud hub, so a speaker alone in «Свой» does not leave its mode at every start.
#[tokio::test]
async fn a_start_knows_the_account_before_the_cloud_hub_answers() {
    let hub = cloud_hub().await;
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state").to_string_lossy().into_owned();
    {
        let station = gateway_with(dir.path(), "station", &state);
        station.brain.sign_in_at(&hub);
        station.brain.read_account().await;
        look(&station).await;
        station.modes.switch(Some(&serde_json::json!("own")), None).unwrap();
    }
    let again = gateway_with(dir.path(), "station", &state);
    let board = again.brain.board();
    assert_eq!((board.reach().is_some(), board.account().is_some()), (true, true), "known at the build");
    assert_eq!(again.cloud_speech.closed_reason(), None);
    // The voices are the ones kept from the last run: the speaker speaks before its network is up, stays in its mode,
    // and reads the list again within a minute, not an hour.
    assert!(again.cloud_speech.hears() && again.cloud_speech.speaks());
    assert_eq!((again.modes.current(), again.modes.view().auto), (PanelMode::Own, None), "it starts in its mode");
    again.helpers.cloud_moved();
    assert_eq!((again.modes.current(), again.modes.view().auto), (PanelMode::Own, None), "and stays in it");
    assert!(again.cloud_speech.looked_again() <= std::time::Duration::from_secs(60));
    // The helpers' first look of a start (a speaker alone has none) decides nothing else.
    again.helpers.check_all().await;
    assert_eq!((again.modes.current(), again.modes.view().auto), (PanelMode::Own, None));
    look(&again).await;
    assert!(again.cloud_speech.speaks() && again.cloud_speech.looked_again() > std::time::Duration::from_secs(60));
    assert_eq!((again.modes.current(), again.modes.view().auto), (PanelMode::Own, None));
}

/// A start with the budget spent: the mode is kept as the home's own, the speaker gives way to «Вместе» saying it is
/// DuoWave's budget (not a helper that is away), and comes back by itself when the budget is there again.
#[tokio::test]
async fn a_start_with_the_budget_spent_says_so_and_the_mode_returns_with_the_budget() {
    let is_spent = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hub = cloud_hub_with(is_spent.clone()).await;
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state").to_string_lossy().into_owned();
    {
        let station = gateway_with(dir.path(), "station", &state);
        station.brain.sign_in_at(&hub);
        station.brain.read_account().await;
        look(&station).await;
        station.modes.switch(Some(&serde_json::json!("own")), None).unwrap();
        // The last answer before the stop: everything is spent. The mode is left as a person set it.
        is_spent.store(true, std::sync::atomic::Ordering::Relaxed);
        station.brain.read_account().await;
    }
    let again = gateway_with(dir.path(), "station", &state);
    assert_eq!(again.cloud_speech.closed_reason(), Some(DUOWAVE_SPENT), "known at the build");
    assert_eq!(again.modes.current(), PanelMode::Own, "«Свой» has its way here: the setting is not rewritten");
    again.helpers.check_all().await;
    let view = again.modes.view();
    assert_eq!(view.mode, PanelMode::Gateway);
    assert_eq!(view.auto.map(|auto| (auto.from, auto.reason)), Some((PanelMode::Own, DUOWAVE_SPENT.to_string())));

    is_spent.store(false, std::sync::atomic::Ordering::Relaxed);
    again.brain.read_account().await;
    look(&again).await;
    assert_eq!((again.modes.current(), again.modes.view().auto), (PanelMode::Own, None), "{DUOWAVE_BACK}");
}

/// A station signed in to DuoWave with the subscription turned off, as every home has it: the cloud hub is asked for no
/// account and no voices, no part becomes DuoWave's, and «Свой» has no way there, as before the subscription.
#[tokio::test]
async fn a_station_signed_in_without_the_subscription_hears_and_speaks_as_before() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let hub = serve_at(axum::Router::new().fallback(move || {
        counted.fetch_add(1, Relaxed);
        async { axum::Json(example()) }
    }))
    .await;
    let dir = tempfile::tempdir().unwrap();
    let station = gateway(dir.path(), "station");
    let before = current(&station.provide());
    station.brain.sign_in_plain(&hub);
    station.brain.recall_account();
    station.brain.read_account().await;
    look(&station).await;
    look(&station).await;
    let cloud = station.cloud_speech.view();
    assert_eq!((cloud.hearing.service, cloud.voice.service), (Service::OFF, Service::OFF));
    assert!(cloud.duowave.is_none(), "no row of DuoWave's to choose");
    assert!(
        station.settings.get(&CLOUD_SPEECH, None).is_none() && station.settings.get(&VOICE_PROVIDER, None).is_none()
    );
    let after = current(&station.provide());
    assert_eq!((after.chosen, after.cloud), (before.chosen, false));
    assert!(station.modes.switch(Some(&serde_json::json!("own")), None).is_err(), "nothing hears or speaks for it");
    assert_eq!(asked.load(Relaxed), 0, "DuoWave is asked nothing");
}

/// The subscription turned off in a home that used it: what DuoWave served is given back, a speaker alone leaves «Свой»
/// with the reason said, and nothing goes to DuoWave. Turned on again, all of it returns by itself.
#[tokio::test]
async fn a_station_gives_duowaves_parts_back_when_the_subscription_is_turned_off() {
    let hub = cloud_hub().await;
    let dir = tempfile::tempdir().unwrap();
    let station = gateway(dir.path(), "station");
    let before = current(&station.provide()).chosen;
    station.brain.sign_in_at(&hub);
    station.brain.read_account().await;
    look(&station).await;
    station.modes.switch(Some(&serde_json::json!("own")), None).unwrap();
    assert_eq!(current(&station.provide()).chosen, "cloud");

    station.brain.set_subscription(false, None).unwrap();
    assert!(!station.cloud_speech.hears() && !station.cloud_speech.speaks(), "from the moment it is off");
    look(&station).await;
    assert!(
        station.settings.get(&CLOUD_SPEECH, None).is_none() && station.settings.get(&VOICE_PROVIDER, None).is_none()
    );
    assert!(station.cloud_speech.view().duowave.is_none() && station.voice.cloud_speech().is_none());
    let view = current(&station.provide());
    assert_eq!((view.chosen, view.cloud), (before, false), "the voice it had before");
    let modes = station.modes.view();
    assert_eq!(modes.mode, PanelMode::Gateway);
    assert_eq!(modes.auto.map(|auto| (auto.from, auto.reason)), Some((PanelMode::Own, DUOWAVE_OFF.to_string())));
    look(&station).await;
    assert_eq!(station.modes.current(), PanelMode::Gateway, "and it stays so");

    station.brain.set_subscription(true, None).unwrap();
    station.brain.read_account().await;
    look(&station).await;
    assert!(station.cloud_speech.hears() && station.cloud_speech.speaks());
    assert_eq!(current(&station.provide()).chosen, "cloud");
    assert_eq!((station.modes.current(), station.modes.view().auto), (PanelMode::Own, None), "{DUOWAVE_BACK}");
}

/// On a computer the parts DuoWave served are its own again, and the person's own cloud stays where they set it.
#[cfg(feature = "pc")]
#[tokio::test]
async fn a_computer_hears_and_speaks_by_itself_when_the_subscription_is_turned_off() {
    use crate::settings::definitions::COMPUTER_SPEECH;
    use crate::speech::cloud_speech::{ComputerSpeech, Side};
    let hub = cloud_hub().await;
    let dir = tempfile::tempdir().unwrap();
    let home = gateway(dir.path(), "pc");
    home.brain.sign_in_at(&hub);
    home.brain.read_account().await;
    home.cloud_speech.refresh_voices().await;
    assert_eq!(home.cloud_speech.take_duowave(), [Part::Hearing, Part::Voice]);
    let taken = ComputerSpeech { bridge: true, voice: Side::Cloud, ..ComputerSpeech::default() };
    taken.write(&home.settings, None).unwrap();

    home.brain.set_subscription(false, None).unwrap();
    look(&home).await;
    assert!(home.settings.get(&COMPUTER_SPEECH, None).is_none() && home.settings.get(&CLOUD_SPEECH, None).is_none());
    assert_eq!(ComputerSpeech::read(&home.settings), ComputerSpeech::default());
    assert!(home.cloud_speech.view().duowave.is_none());

    // A cloud of the person's own is not DuoWave's: turning the subscription off again touches nothing of it.
    let own =
        serde_json::json!({ "hearing": { "service": "custom", "url": "https://speech.example/v1", "model": "m" } });
    home.settings.set(&CLOUD_SPEECH, &own, None).unwrap();
    let cloud = ComputerSpeech { hearing: Side::Cloud, ..ComputerSpeech::default() };
    cloud.write(&home.settings, None).unwrap();
    look(&home).await;
    assert_eq!(ComputerSpeech::read(&home.settings), cloud);
    assert_eq!(home.cloud_speech.view().hearing.service, Service::CUSTOM);
}

/// What the pretend models answered: the cloud hub's calls of the agent (served, refused), the person's own key's.
#[derive(Default)]
struct Calls {
    served: std::sync::atomic::AtomicUsize,
    refused: std::sync::atomic::AtomicUsize,
    own: std::sync::atomic::AtomicUsize,
    /// What only a home with the subscription does: its account asked, a call that says what it is for.
    accounts: std::sync::atomic::AtomicUsize,
    marked: std::sync::atomic::AtomicUsize,
}

fn count(of: &std::sync::atomic::AtomicUsize) -> usize {
    of.load(std::sync::atomic::Ordering::Relaxed)
}

/// A model's streamed answer of a few words.
fn an_answer(words: &str) -> axum::response::Response {
    use axum::response::IntoResponse;
    let piece = serde_json::json!({ "choices": [{ "index": 0, "delta": { "content": words } }] });
    let end = serde_json::json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }] });
    let body = format!("data: {piece}\n\ndata: {end}\n\ndata: [DONE]\n\n");
    ([(axum::http::header::CONTENT_TYPE, "text/event-stream")], body).into_response()
}

async fn serve_at(app: axum::Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    url
}

/// A home whose simple agent thinks at DuoWave with the person's own key as «Запасная». Its hub listens: the simple
/// agent's door is the hub's own address.
async fn a_home_with_an_agent(
    dir: &std::path::Path,
    is_spent: Arc<std::sync::atomic::AtomicBool>,
    calls: Arc<Calls>,
) -> Arc<App> {
    a_home_that_thinks_at_duowave(dir, is_spent, calls, true).await
}

/// The same with the subscription turned on or off. A call that does not say what it is for counts as the agent's.
async fn a_home_that_thinks_at_duowave(
    dir: &std::path::Path,
    is_spent: Arc<std::sync::atomic::AtomicBool>,
    calls: Arc<Calls>,
    subscription: bool,
) -> Arc<App> {
    use axum::response::IntoResponse;
    use std::sync::atomic::Ordering::Relaxed;
    let (of_account, of_chat) = (is_spent.clone(), is_spent);
    let (account_calls, hub_calls) = (calls.clone(), calls.clone());
    let account = move || {
        account_calls.accounts.fetch_add(1, Relaxed);
        let is_spent = of_account.clone();
        async move { axum::Json(if is_spent.load(Relaxed) { spent() } else { example() }) }
    };
    let chat = move |headers: axum::http::HeaderMap| {
        let (is_spent, calls) = (of_chat.clone(), hub_calls.clone());
        async move {
            if headers.keys().any(|name| name.as_str().starts_with("x-duowave-")) {
                calls.marked.fetch_add(1, Relaxed);
            }
            let agents = headers.get("x-duowave-use").is_none_or(|usage| usage == "agent");
            if agents && is_spent.load(Relaxed) {
                calls.refused.fetch_add(1, Relaxed);
                let error = serde_json::json!({ "error": { "code": "quota_exhausted", "message": "spent" } });
                let told = [
                    ("x-duowave-code", "quota_exhausted"),
                    ("x-budget-pocket", "agent"),
                    ("x-budget-used", "12000000"),
                    ("x-budget-limit", "12000000"),
                    ("x-budget-resets", "2027-01-24T09:00:00.000Z"),
                ];
                return (axum::http::StatusCode::PAYMENT_REQUIRED, told, axum::Json(error)).into_response();
            }
            if agents {
                calls.served.fetch_add(1, Relaxed);
            }
            an_answer("Вот три рецепта от DuoWave.")
        }
    };
    let hub = serve_at(
        axum::Router::new()
            .route("/v1/account", axum::routing::get(account))
            .route("/v1/chat/completions", axum::routing::post(chat)),
    )
    .await;
    let own = move || {
        let calls = calls.clone();
        async move {
            calls.own.fetch_add(1, Relaxed);
            an_answer("Вот три рецепта на своём ключе.")
        }
    };
    let own = serve_at(axum::Router::new().route("/v1/chat/completions", axum::routing::post(own))).await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let data = dir.to_string_lossy().into_owned();
    let env = Env::from_pairs([
        ("STATE_DIR", ""),
        ("DATA_DIR", data.as_str()),
        ("PLUGINS_BUNDLED", "false"),
        ("PORT", port.as_str()),
    ]);
    let home = App::build(Config::for_tests(&env)).unwrap();
    let service = crate::app::router(home.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await });

    let duowave = if subscription { home.brain.sign_in_at(&hub) } else { home.brain.sign_in_plain(&hub) };
    let input = serde_json::json!({ "preset": "custom-openai", "title": "Мой ключ", "baseUrl": own, "key": "sk-1" });
    let own = home.brain.add(&crate::dialog::brain::ProviderInput::from_value(input), None).unwrap().id;
    let choice = serde_json::json!({
        "fast": { "provider": duowave, "model": "duowave-fast" },
        "smart": { "provider": duowave, "model": "duowave-smart" },
        "backup": { "provider": own, "model": "my-model" },
    });
    home.brain.choose(choice.as_object().unwrap(), None).unwrap();
    home.brain.read_account().await;
    home
}

fn the_admin() -> crate::talk::Origin {
    let mut origin = crate::talk::Origin::computer(crate::talk::origin::Activator::Text);
    origin.role = Some(crate::core::identity::Role::Admin);
    origin
}

async fn until(what: &str, check: impl Fn() -> bool) {
    for _ in 0..1000 {
        if check() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("never: {what}");
}

/// The budget of tasks ends in the middle of the day (docs/plans/cloud-subscription.md, stage 3): the agent's task
/// does not end and is not moved to the person's own key by itself. It asks; at their word it goes on with the key,
/// and the next task goes out through DuoWave again once the budget is full.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_asks_at_the_budgets_end_and_goes_on_with_the_persons_key_at_their_word() {
    use crate::talk::asked::Kind;
    use crate::talk::ready::Answer;
    let is_spent = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let calls = Arc::new(Calls::default());
    let dir = tempfile::tempdir().unwrap();
    let home = a_home_with_an_agent(dir.path(), is_spent.clone(), calls.clone()).await;
    let agent = home.agent_links.links().first().expect("the simple agent").id.clone();
    let start = |task: &str| home.talk.start_anywhere(the_admin(), &format!("agent-{agent}"), task).unwrap();
    let works = || home.talk.works().all(None, None);
    let asking = || {
        works()
            .into_iter()
            .find(|work| work.question.as_ref().and_then(|question| question.kind) == Some(Kind::Account))
    };

    start("найди три рецепта ужина");
    until("the task asks", || asking().is_some()).await;
    let work = asking().unwrap();
    assert!(work.going(), "{work:?}");
    assert_eq!((count(&calls.own), count(&calls.served)), (0, 0), "nobody's money is spent without a word");
    let kinds: Vec<String> = work.question.unwrap().offers.into_iter().map(|offer| offer.kind).collect();
    assert_eq!(kinds, ["topup", "own", "wait"]);

    let said = home.talk.answer(the_admin(), &work.id, Kind::Account, false, Answer::OwnKey).await;
    assert!(said.contains("Мой ключ"), "{said}");
    until("the task goes on with the key", || count(&calls.own) > 0).await;
    let line = || {
        let work = home.talk.works().get(&work.id)?;
        (!work.going()).then(|| work.result.map(|result| result.line).unwrap_or_default())
    };
    until("the task ends", || line().is_some()).await;
    assert!(line().unwrap().contains("на своём ключе"), "{:?}", line());

    // The budget is full again: the key gives the tasks back by itself.
    is_spent.store(false, std::sync::atomic::Ordering::Relaxed);
    let before = count(&calls.own);
    home.brain.read_account().await;
    start("найди два рецепта завтрака");
    until("DuoWave serves the next task", || count(&calls.served) > 0).await;
    assert_eq!(count(&calls.own), before);
}

/// The subscription turned off, as every home has it: a home that signed in to DuoWave for its thinking alone works as
/// it did before there was one. DuoWave gets the request and nothing beside it, its account is never asked. At the end
/// of the limit «Запасная» takes the task by itself, as at any provider's, and nobody is asked, though the cloud hub
/// names a pocket.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_the_subscription_thinking_alone_works_and_a_spent_limit_asks_nobody() {
    let is_spent = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let calls = Arc::new(Calls::default());
    let dir = tempfile::tempdir().unwrap();
    let home = a_home_that_thinks_at_duowave(dir.path(), is_spent.clone(), calls.clone(), false).await;
    let agent = home.agent_links.links().first().expect("the simple agent").id.clone();
    let ends = |task: &str| {
        let (_, id) = home.talk.start_anywhere_work(the_admin(), &format!("agent-{agent}"), task).unwrap();
        let home = home.clone();
        async move {
            let ended = || {
                let work = home.talk.works().get(&id)?;
                assert!(work.question.is_none(), "nobody is asked: {:?}", work.question);
                (!work.going()).then(|| work.result.map(|result| result.line).unwrap_or_default())
            };
            until("the task ends", || ended().is_some()).await;
            ended().unwrap()
        }
    };
    let line = ends("найди три рецепта ужина").await;
    assert!(line.contains("от DuoWave") && count(&calls.served) > 0, "{line}");
    assert_eq!(count(&calls.own), 0);

    is_spent.store(true, std::sync::atomic::Ordering::Relaxed);
    let line = ends("найди два рецепта завтрака").await;
    assert!(line.contains("на своём ключе") && count(&calls.own) > 0, "{line}");
    assert_eq!((count(&calls.marked), count(&calls.accounts)), (0, 0), "DuoWave is told and asked nothing else");
    assert!(home.brain.tasks_held().is_none() && home.brain.board().account().is_none());
}

/// The other answer: the task waits, asks nothing of the cloud hub meanwhile, and goes on in DuoWave by itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_told_to_wait_goes_on_when_the_budget_is_there() {
    use crate::talk::asked::Kind;
    use crate::talk::ready::Answer;
    let is_spent = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let calls = Arc::new(Calls::default());
    let dir = tempfile::tempdir().unwrap();
    let home = a_home_with_an_agent(dir.path(), is_spent.clone(), calls.clone()).await;
    let agent = home.agent_links.links().first().expect("the simple agent").id.clone();
    home.talk.start_anywhere(the_admin(), &format!("agent-{agent}"), "найди три рецепта ужина").unwrap();
    let held = || home.talk.works().all(None, None).into_iter().find(|work| work.question.is_some());
    until("the task asks", || held().is_some()).await;
    let id = held().unwrap().id;
    home.talk.answer(the_admin(), &id, Kind::Account, false, Answer::Wait).await;
    let refused = count(&calls.refused);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let work = home.talk.works().get(&id).unwrap();
    assert!(work.going() && work.question.is_none(), "it waits and does not ask twice");
    assert_eq!((count(&calls.refused), count(&calls.own)), (refused, 0));

    is_spent.store(false, std::sync::atomic::Ordering::Relaxed);
    home.brain.read_account().await;
    until("the task ends", || home.talk.works().get(&id).is_some_and(|work| !work.going())).await;
    let line = home.talk.works().get(&id).unwrap().result.map(|result| result.line).unwrap_or_default();
    assert!(line.contains("от DuoWave") && count(&calls.own) == 0, "{line}");
}
