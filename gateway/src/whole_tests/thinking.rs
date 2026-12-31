//! `OurThinking` on a whole gateway (docs/plans/thinking.md, M0): a scripted ear sends the door's phrases and reads the
//! events back. For the same talks the talk layer's stand-in (`TalkThinking`) and ours give the same events; the
//! contract's rules hold for both; the setting `implementation` switches them from the next phrase.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;

use crate::app::App;
use crate::config::{Config, Env};
use crate::talk::thinking::TalkThinking;
use duowave_brain::door::{
    After, Budget, By, Context, Event, Kind, Opened, Outcome, Phrase, Place, Thinking, To, What, Who, V,
};

fn env(dir: &std::path::Path, provider: &str) -> Env {
    let text = |sub: &str| dir.join(sub).to_string_lossy().into_owned();
    Env::from_pairs([
        ("STATE_DIR", String::new()),
        ("DIALOG_PROVIDER", provider.into()),
        ("PACKAGES_DIR", text("packages")),
        ("DATA_DIR", text("data")),
        ("VOICE_LAB_DIR", text("voice-lab")),
        ("TTS_MODELS_DIR", text("voices")),
    ])
}

fn app(dir: &std::path::Path, provider: &str) -> Arc<App> {
    App::build(Config::for_tests(&env(dir, provider))).unwrap()
}

fn talk_of(app: &Arc<App>) -> Arc<dyn Thinking> {
    use crate::platform::http::Provides;
    let parts: crate::talk::Parts = app.provide();
    Arc::new(TalkThinking::new(parts, app.personas.clone(), crate::links::thinking::people(&app.access)))
}

/// A phrase of the computer's ear.
pub fn phrase(turn: &str, text: &str, opened: Opened, context: Context) -> Phrase {
    Phrase {
        v: V,
        turn: turn.into(),
        text: text.into(),
        lang: None,
        lang_from: None,
        alts: Vec::new(),
        who: Who::default(),
        to: To { agent: None, by: By::Button, name: Some("app".into()), part: None },
        place: Place { device: "computer".into(), room: None, kind: Kind::Computer, screen: true, speaker: true },
        hands: Vec::new(),
        opened,
        context,
        budget: Budget { voice: true, first_word_ms: Some(1500), limit_ms: None },
        heard: None,
        at: None,
    }
}

/// The scripted ear: a phrase through the door, its events to `end` (or the stream's end).
pub async fn talk(thinking: &dyn Thinking, phrase: Phrase) -> Vec<Event> {
    let events = thinking.phrase(phrase);
    tokio::time::timeout(Duration::from_secs(10), events.collect::<Vec<_>>()).await.expect("the answer ends")
}

/// What an answer is, without its times and its request's id: the events' kinds and words.
fn shape(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .map(|event| match &event.what {
            What::Begun { by, .. } => format!("begun {by}"),
            What::Say { text, .. } => format!("say {text}"),
            What::Private { instead, home, .. } => format!("private {instead} {home}"),
            What::Given { things, .. } => format!("given {}", things.len()),
            What::Wait { why, name, .. } => format!("wait {why:?} {}", name.clone().unwrap_or_default()),
            What::Ask { question, expects, .. } => format!("ask {question} {expects:?}"),
            What::Hands { hand, .. } => format!("hands {hand}"),
            What::Work { title, state, .. } => format!("work {title:?} {state:?}"),
            What::Doing(doing) => format!("doing {:?}", doing.kind),
            What::Went { to } => format!("went {to}"),
            What::Talk { on } => format!("talk {on}"),
            What::Handoff { .. } => "handoff".into(),
            What::Follow { capability, ttl_ms } => format!("follow {capability} {ttl_ms}"),
            What::End { outcome, reason, said, .. } => format!("end {outcome:?} {reason:?} {said}"),
            What::Unknown => "unknown".into(),
        })
        .collect()
}

/// The contract's rules for any answer: every event carries the phrase's turn and one speaker, the last one is `end`,
/// once, and `begun` comes first when it comes.
fn holds_the_contract(turn: &str, events: &[Event]) {
    assert!(!events.is_empty(), "an answer says something");
    assert!(events.iter().all(|event| event.turn == turn), "every event carries its turn: {events:?}");
    let speakers: std::collections::HashSet<_> = events.iter().map(|event| event.speaker.clone()).collect();
    assert_eq!(speakers.len(), 1, "one agent speaks a turn: {events:?}");
    let ends = events.iter().filter(|event| matches!(event.what, What::End { .. })).count();
    assert_eq!(ends, 1, "one end: {events:?}");
    assert!(matches!(events.last().unwrap().what, What::End { .. }), "the end is the last: {events:?}");
    if let Some(begun) = events.iter().position(|event| matches!(event.what, What::Begun { .. })) {
        assert_eq!(begun, 0, "begun comes first: {events:?}");
    }
}

/// The talks of the stand-in's and the channel's checks: a question to the model, the works' words, a phrase the
/// closed window drops, a word that closes the window, a reply after a work's line.
fn talks() -> Vec<Phrase> {
    let window = |after| Context { after: Some(after), ..Context::default() };
    vec![
        phrase("t-1", "Привет, как дела?", Opened::Button, Context::default()),
        phrase("t-2", "как там виджет", Opened::Button, Context::default()),
        phrase("t-3", "а у соседей ремонт", Opened::Window, window(After::Work)),
        phrase("t-4", "хватит", Opened::Window, window(After::Ask)),
        phrase("t-5", "что ты умеешь", Opened::Text, Context::default()),
    ]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ours_gives_the_same_events_as_the_stand_in_for_the_same_talks() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (theirs_app, ours_app) = (app(one.path(), "echo"), app(two.path(), "echo"));
    let (theirs, ours) = (talk_of(&theirs_app), ours_app.thinking.clone());
    for said in talks() {
        let turn = said.turn.clone();
        let (a, b) = (talk(&*theirs, said.clone()).await, talk(&*ours, said).await);
        holds_the_contract(&turn, &a);
        holds_the_contract(&turn, &b);
        assert_eq!(shape(&a), shape(&b), "turn {turn}");
    }
    // The brain's answer is one request of the journal, as the stand-in's.
    let first = talk(&*ours, phrase("t-6", "Расскажи сказку", Opened::Button, Context::default())).await;
    let What::Begun { request, by } = &first[0].what else { panic!("begun first: {first:?}") };
    assert_eq!(by, "home", "the echo model is at home");
    let view = ours_app
        .requests
        .active_views()
        .into_iter()
        .chain(ours_app.requests.recent_views(10))
        .find(|view| &view.id == request);
    let view = view.expect("the turn's request is in the journal");
    assert_eq!(view.device, "computer");
    assert_eq!(view.text.as_deref(), Some("Расскажи сказку"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_model_both_say_so_and_fail_with_no_model() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (theirs_app, ours_app) = (app(one.path(), "none"), app(two.path(), "none"));
    let said = phrase("t-1", "Привет", Opened::Button, Context::default());
    let a = talk(&*talk_of(&theirs_app), said.clone()).await;
    let b = talk(&*ours_app.thinking.clone(), said).await;
    holds_the_contract("t-1", &b);
    assert_eq!(shape(&a), shape(&b));
    assert!(
        matches!(
            b.last().unwrap().what,
            What::End { outcome: Outcome::Failed, reason: Some(duowave_brain::door::Failure::NoModel), .. }
        ),
        "{b:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_setting_sends_the_next_phrase_to_the_stand_in_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let door = crate::links::thinking::door(&app, talk_of(&app));
    let first = talk(&*door, phrase("t-1", "Привет", Opened::Button, Context::default())).await;
    assert_eq!(
        app.thinking.settings().implementation(crate::thinking::settings::Where::of(Kind::Computer, true)),
        crate::thinking::settings::Implementation::Ours
    );
    holds_the_contract("t-1", &first);
    let mut settings = crate::thinking::Settings::default();
    settings.implementation = crate::thinking::settings::Varies::One(crate::thinking::settings::Implementation::Talk);
    app.settings.set(&crate::thinking::THINKING, &settings, None).unwrap();
    let second = talk(&*door, phrase("t-2", "Привет", Opened::Button, Context::default())).await;
    holds_the_contract("t-2", &second);
    assert_eq!(shape(&first), shape(&second), "the same answer from the stand-in");
    app.settings.forget(&crate::thinking::THINKING).unwrap();
    let third = talk(&*door, phrase("t-3", "Привет", Opened::Button, Context::default())).await;
    assert_eq!(shape(&first), shape(&third));
}

/// A model that writes nothing for half a minute, unless it is stopped.
struct Slow;

impl crate::dialog::llm::LlmClient for Slow {
    fn description(&self) -> String {
        "slow".into()
    }

    fn tools(&self) -> bool {
        false
    }

    fn stream(
        &self,
        _request: crate::dialog::llm::LlmRequest,
        cancel: tokio_util::sync::CancellationToken,
    ) -> crate::dialog::llm::LlmStream {
        futures::stream::once(async move {
            tokio::select! {
                _ = cancel.cancelled() => Err(anyhow::anyhow!("stopped")),
                _ = tokio::time::sleep(Duration::from_secs(30)) => Ok(crate::dialog::llm::LlmEvent::Text("поздно".into())),
            }
        })
        .boxed()
    }
}

/// Our Thinking with a model of the test's own.
fn ours_with(app: &Arc<App>, client: Arc<dyn crate::dialog::llm::LlmClient>) -> Arc<crate::thinking::OurThinking> {
    use crate::platform::http::Provides;
    let parts =
        crate::talk::Parts { dialog: crate::dialog::dialog_service::tests::with_client(client), ..app.provide() };
    crate::links::thinking::ours(
        parts,
        app.personas.clone(),
        &app.access,
        app.settings.clone(),
        app.requests.clone(),
        None,
        None,
        None,
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_cancels_the_turn_and_its_request_ends_cancelled() {
    use duowave_brain::door::{News, StopWhy, Told};
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let ours = ours_with(&app, Arc::new(Slow));
    let mut events = ours.phrase(phrase("t-1", "Подумай подольше", Opened::Button, Context::default()));
    let What::Begun { request, .. } = events.next().await.unwrap().what else { panic!("begun first") };
    assert_eq!(ours.going(), 1);
    ours.tell(News::new(Told::Stop { turn: "t-1".into(), why: StopWhy::Word, heard: None }));
    let rest = tokio::time::timeout(Duration::from_secs(5), events.collect::<Vec<_>>()).await.expect("it ends at once");
    assert!(rest.iter().all(|event| !matches!(event.what, What::Say { .. })), "nothing is said after a stop: {rest:?}");
    let view = app.requests.recent_views(10).into_iter().find(|view| view.id == request).expect("the request ended");
    assert_eq!(view.status, crate::core::requests::RequestStatus::Cancelled);
    assert_eq!(ours.going(), 0);
}

/// The voice says of an answer that broke off «Подробности в чате.»: they stand there, under the phrase, after what was
/// written so far (the checks of 23.12.2026: the phrase stood with nothing under it).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_that_broke_off_says_why_in_the_chat() {
    use crate::dialog::llm::{LlmEvent, SpokenFailure};
    use crate::platform::http::Provides;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    app.chat.start();
    let (_llm, dialog) = crate::dialog::dialog_service::tests::scripted(Box::new(|_, request| {
        if request.messages.last().is_some_and(|message| format!("{message:?}").contains("поезда")) {
            let begun = LlmEvent::Text("Сейчас посмотрю. Поезда из ".into());
            return vec![Ok(begun), Err(anyhow::anyhow!("cannot reach http://127.0.0.1:9/v1: Connection refused"))];
        }
        let away =
            SpokenFailure {
                phrase: "Модель не отвечает.".into(), detail: "connection refused".into(), held: None
            };
        vec![Err(anyhow::Error::new(away))]
    }));
    let parts = crate::talk::Parts { dialog, ..app.provide() };
    let (access, settings, requests) = (&app.access, app.settings.clone(), app.requests.clone());
    let ours = crate::links::thinking::ours(parts, app.personas.clone(), access, settings, requests, None, None, None);
    for (turn, text) in [("t-1", "Как там погода?"), ("t-2", "Когда идут поезда?")] {
        let said = talk(&*ours, phrase(turn, text, Opened::Button, Context::default())).await;
        assert!(matches!(&said.last().unwrap().what, What::End { outcome: Outcome::Failed, .. }), "{said:?}");
    }

    let home = app.chat.household().unwrap();
    let mut lines = Vec::new();
    for _ in 0..200 {
        let page = crate::talk::threads::messages(app.chat.db(), std::slice::from_ref(&home.id), None, 20).unwrap();
        lines = page.into_iter().map(|line| line.text).collect::<Vec<String>>();
        if lines.len() == 4 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let told = "Сейчас посмотрю.\n\nНе получилось: адрес не отвечает.";
    assert_eq!(lines, ["Как там погода?", "Модель не отвечает.", "Когда идут поезда?", told]);
}

/// A model that answers in words with its usage: what the line's round must show.
fn counted(app: &Arc<App>) -> (Arc<crate::thinking::OurThinking>, Arc<crate::dialog::dialog_service::tests::Scripted>) {
    use crate::dialog::llm::{AssistantTurn, LlmEvent, LlmUsage};
    use crate::platform::http::Provides;
    let (llm, dialog) = crate::dialog::dialog_service::tests::scripted(Box::new(|_, _| {
        let usage = LlmUsage { input: 3000, output: 40, cache_read: Some(2500), cache_write: None, charged: None };
        vec![
            Ok(LlmEvent::Text("Сейчас солнечно.".into())),
            Ok(LlmEvent::Turn(AssistantTurn {
                content: "Сейчас солнечно.".into(),
                usage: Some(usage),
                ..AssistantTurn::default()
            })),
        ]
    }));
    let parts = crate::talk::Parts { dialog, ..app.provide() };
    let ours = crate::links::thinking::ours(
        parts,
        app.personas.clone(),
        &app.access,
        app.settings.clone(),
        app.requests.clone(),
        None,
        None,
        None,
    );
    (ours, llm)
}

/// The line on the journal's row of a request.
fn line_of(app: &Arc<App>, request: &str) -> crate::thinking::line::Line {
    let views = app.requests.history(&crate::requests::service::HistoryQuery::default()).unwrap();
    let view = views.into_iter().find(|view| view.id == request).expect("the request is in the journal");
    serde_json::from_value(view.thinking.expect("its line")).expect("a line")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_writes_its_line_with_the_model_s_tokens_and_what_came_next() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, _llm) = counted(&app);
    let first = talk(&*ours, phrase("t-1", "Какая погода?", Opened::Button, Context::default())).await;
    let What::Begun { request, .. } = &first[0].what else { panic!("begun first") };
    let line = line_of(&app, request);
    assert_eq!(line.v, crate::thinking::line::V);
    assert_eq!(line.settings, crate::thinking::Settings::default().mark());
    assert_eq!((line.variants.thinking.as_str(), line.variants.card.as_str()), ("ours", "all"));
    assert_eq!((line.kind.as_str(), line.voice, line.end.as_str()), ("computer", true, "answered"));
    assert_eq!(line.rounds.len(), 1);
    let round = &line.rounds[0];
    assert_eq!((round.input, round.out, round.cache_read), (3000, 40, 2500), "the provider's own count");
    assert!(line.card.as_ref().is_some_and(|card| card.tokens.stable > 0), "the card's parts: {line:?}");
    assert!(line.first_word_ms.is_some() && line.budget_ms == Some(1500));
    assert!(line.next.is_none(), "what came next is not known yet");
    // The same words again soon: a repeat, written onto the earlier line.
    talk(&*ours, phrase("t-2", "какая погода", Opened::Button, Context::default())).await;
    let earlier = line_of(&app, request);
    assert_eq!(earlier.next.as_ref().map(|next| next.what.as_str()), Some("repeated"), "{earlier:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cut_answer_gives_next_cut_with_how_much_was_heard() {
    use duowave_brain::door::{News, Played, StopWhy, Told};
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let ours = ours_with(&app, Arc::new(Slow));
    let mut events = ours.phrase(phrase("t-1", "Расскажи длинную сказку", Opened::Button, Context::default()));
    let What::Begun { request, .. } = events.next().await.unwrap().what else { panic!("begun first") };
    ours.tell(News::new(Told::Stop {
        turn: "t-1".into(),
        why: StopWhy::Word,
        heard: Some(Played { chars: Some(42), ms: None }),
    }));
    let _ = tokio::time::timeout(Duration::from_secs(5), events.collect::<Vec<_>>()).await;
    // The line is written once the turn's task ends.
    let line = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let views = app.requests.history(&crate::requests::service::HistoryQuery::default()).unwrap();
            if let Some(line) = views.into_iter().find(|view| view.id == request).and_then(|view| view.thinking) {
                return line;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the line is written");
    let line: crate::thinking::line::Line = serde_json::from_value(line).unwrap();
    let next = line.next.expect("the cut is what came next");
    assert_eq!((next.what.as_str(), next.heard_chars), ("cut", Some(42)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_numbers_come_from_the_lines_of_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, _llm) = counted(&app);
    for (turn, text) in [("t-1", "Привет"), ("t-2", "Как дела?"), ("t-3", "Что нового?")] {
        talk(&*ours, phrase(turn, text, Opened::Button, Context::default())).await;
    }
    let stats = ours.stats(&crate::thinking::stats::Query::default());
    assert_eq!((stats.turns, stats.brain), (3, 3));
    assert_eq!(stats.rounds, Some(1));
    assert_eq!(stats.cache_share, Some((2500.0f64 / 5500.0 * 1000.0).round() / 1000.0));
    assert!(stats.first_word_ms.is_some());
    let typed = ours.stats(&crate::thinking::stats::Query { mode: Some("text".into()), ..Default::default() });
    assert_eq!(typed.turns, 0, "every one was spoken");
}

/// A model that calls the tool a phrase asks for in its first round, then answers in words.
fn calling(app: &Arc<App>) -> (Arc<crate::thinking::OurThinking>, Arc<crate::dialog::dialog_service::tests::Scripted>) {
    use crate::dialog::llm::{AssistantTurn, LlmEvent, LlmMessage, ToolCall};
    use crate::platform::http::Provides;
    let (llm, dialog) = crate::dialog::dialog_service::tests::scripted(Box::new(|_, request| {
        let first = matches!(request.messages.last(), Some(LlmMessage::User(_)));
        let asked = request
            .messages
            .iter()
            .rev()
            .find_map(|message| match message {
                LlmMessage::User(text) => Some(text.to_lowercase()),
                _ => None,
            })
            .unwrap_or_default();
        // The weather is the app's when «Погода» is installed: its tool takes the place of ours.
        let weather =
            if request.tools.iter().any(|tool| tool.name == "weather_now") { "weather_now" } else { "get_weather" };
        let tool = [("погод", weather), ("календар", "calendar_events"), ("таймер", "set_timer")]
            .into_iter()
            .find(|(word, _)| asked.contains(word))
            .map(|(_, tool)| tool);
        match (first, tool) {
            (true, Some(tool)) => vec![Ok(LlmEvent::Turn(AssistantTurn {
                tool_calls: vec![ToolCall {
                    id: "c-1".into(),
                    name: tool.into(),
                    input: Default::default(),
                    error: None,
                    written: None,
                }],
                ..AssistantTurn::default()
            }))],
            _ => crate::dialog::dialog_service::tests::words("Готово."),
        }
    }));
    let parts = crate::talk::Parts { dialog, ..app.provide() };
    let ours = crate::links::thinking::ours(
        parts,
        app.personas.clone(),
        &app.access,
        app.settings.clone(),
        app.requests.clone(),
        None,
        None,
        None,
    );
    (ours, llm)
}

/// A phrase of the kitchen's station, by its word.
fn kitchen(turn: &str, text: &str) -> Phrase {
    Phrase {
        to: To { agent: None, by: By::Word, name: Some("Алиса".into()), part: None },
        place: Place {
            device: "kitchen".into(),
            room: Some("kitchen".into()),
            kind: Kind::Station,
            screen: false,
            speaker: true,
        },
        hands: vec!["volume".into(), "playback".into(), "timers".into()],
        lang: Some("ru".into()),
        ..phrase(turn, text, Opened::Word, Context::default())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_card_in_shadow_hits_misses_or_is_not_needed_and_the_model_is_offered_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    // The model takes the phrases: the station's quick rules would answer the weather by our skill.
    no_quick_rules(&app);
    let (ours, llm) = calling(&app);
    let mut shadows = Vec::new();
    for (turn, text) in [("t-1", "Какая погода?"), ("t-2", "Что у меня в календаре?"), ("t-3", "Привет")]
    {
        let events = talk(&*ours, kitchen(turn, text)).await;
        let What::Begun { request, .. } = &events[0].what else { panic!("begun first: {events:?}") };
        let line = line_of(&app, request);
        let shadow = line.shadow.iter().find(|shadow| shadow.part == "card").cloned().expect("the card in shadow");
        assert_eq!(line.variants.card, "all", "the live card is every tool");
        shadows.push((text, shadow));
    }
    let hits: Vec<_> = shadows.iter().map(|(text, shadow)| (*text, shadow.hit.as_str())).collect();
    // The language's words no longer pick groups («Чутьё»'s kind `groups` is gone): the card offers `open` and the
    // place's usual tools, and the weather is a miss until the model opens its group.
    assert_eq!(hits, [("Какая погода?", "miss"), ("Что у меня в календаре?", "miss"), ("Привет", "none")]);
    let (_, weather) = &shadows[0];
    assert!(weather.tools.iter().any(|tool| tool == "open"), "{weather:?}");
    // What the model is offered is every tool of the station's turn, as before: no `open`, the commands there.
    let requests = llm.requests.lock().unwrap();
    let offered: Vec<String> = requests[0].tools.iter().map(|tool| tool.name.clone()).collect();
    assert!(!offered.contains(&"open".to_string()), "{offered:?}");
    let weather_offered = offered.iter().any(|name| name == "get_weather" || name == "weather_now");
    assert!(offered.contains(&"set_volume".to_string()) && weather_offered, "{offered:?}");
    assert!(weather.tokens < crate::thinking::card::tools_tokens(&requests[0].tools), "the card is smaller");
}

/// The home's devices as the audio side would tell them: the kitchen's and the bedroom's stations, `playing` a title on
/// some of them, and this computer when it is there.
#[derive(Default)]
struct Rooms {
    playing: Vec<(&'static str, &'static str)>,
    computer: bool,
}

impl duowave_brain::door::Devices for Rooms {
    fn devices(&self) -> Vec<duowave_brain::door::Device> {
        let plays = |device: &str| {
            let title = self.playing.iter().find(|(playing, _)| *playing == device).map(|(_, title)| title.to_string());
            title.map(|title| duowave_brain::door::Plays { title: Some(title), on: true })
        };
        let station = |device: &str, room: &str| duowave_brain::door::Device {
            device: device.into(),
            room: Some(room.into()),
            kind: Kind::Station,
            screen: false,
            speaker: true,
            hands: ["volume", "playback", "timers", "calls", "music"]
                .iter()
                .map(|group| duowave_brain::door::HandSpec::group(group, group))
                .collect(),
            busy: false,
            plays: plays(device),
            volume: None,
        };
        let mut kitchen = station("kitchen", "кухня");
        // Hands named one by one: they answer `hands_done`.
        kitchen.hands.push(duowave_brain::door::HandSpec {
            hand: "lamp.toggle".into(),
            group: "lights".into(),
            title: "Лампа".into(),
            args: serde_json::json!({"type": "object", "properties": {"on": {"type": "boolean"}}}),
            risky: false,
            about: Some("Turn the kitchen lamp on or off".into()),
        });
        kitchen.hands.push(duowave_brain::door::HandSpec {
            hand: "door.open".into(),
            group: "door".into(),
            title: "Дверь".into(),
            args: serde_json::json!({"type": "object", "properties": {}}),
            risky: true,
            about: Some("Open the front door".into()),
        });
        let mut devices = vec![kitchen, station("bedroom", "спальня")];
        if self.computer {
            devices.push(duowave_brain::door::Device {
                room: None,
                kind: Kind::Computer,
                screen: true,
                hands: vec![duowave_brain::door::HandSpec::group("timers", "timers")],
                ..station("computer", "")
            });
        }
        devices
    }
}

/// What the home's devices were told past an answer (a player's button, a volume), in order: the device and the
/// command's name.
#[derive(Default)]
struct Pressed(std::sync::Mutex<Vec<(String, String)>>);

impl Pressed {
    /// Takes the place of the stations' registry, which a gateway that is built and not started has not set.
    fn on(app: &Arc<App>) -> Arc<Pressed> {
        let pressed = Arc::new(Pressed::default());
        app.skills.player_watch.set_pusher(pressed.clone());
        pressed
    }

    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().map(|(device, command)| format!("{device} {command}")).collect()
    }
}

impl crate::skills::media::playback::Pusher for Pressed {
    fn push(&self, device: &str, command: crate::ear::Command) -> bool {
        self.0.lock().unwrap().push((device.to_string(), command.name().to_string()));
        true
    }
}

/// Ours with the rooms' devices and a model of the test's own.
fn ours_in_rooms(app: &Arc<App>, dialog: Arc<crate::dialog::DialogService>) -> Arc<crate::thinking::OurThinking> {
    ours_in(app, dialog, Rooms::default())
}

fn ours_in(
    app: &Arc<App>,
    dialog: Arc<crate::dialog::DialogService>,
    rooms: Rooms,
) -> Arc<crate::thinking::OurThinking> {
    use crate::platform::http::Provides;
    let parts = crate::talk::Parts { dialog, ..app.provide() };
    Arc::new(crate::thinking::OurThinking::new(crate::thinking::Deps {
        parts,
        personas: app.personas.clone(),
        people: crate::links::thinking::people(&app.access),
        settings: app.settings.clone(),
        devices: Some(Arc::new(rooms)),
        lines: Some(app.requests.clone()),
        titles: None,
        characters: None,
    }))
}

/// The scripted ear of a station: a phrase through the door, each hand done as `done` says, to the end.
async fn ear(
    thinking: &crate::thinking::OurThinking,
    phrase: Phrase,
    done: impl Fn(&str, &str, &serde_json::Value) -> Option<(bool, Option<String>)>,
) -> Vec<Event> {
    use duowave_brain::door::{News, Told};
    let mut events = thinking.phrase(phrase);
    let mut heard = Vec::new();
    loop {
        let next = tokio::time::timeout(Duration::from_secs(10), events.next()).await.expect("the answer goes on");
        let Some(event) = next else { break };
        if let What::Hands { call, device, hand, args } = &event.what {
            // A station sends no `hands_done`: its commands go into its answer.
            if let Some((ok, error)) = done(device, hand, args) {
                thinking.tell(News::new(Told::HandsDone { call: call.clone(), ok, note: None, error }));
            }
        }
        let end = matches!(event.what, What::End { .. });
        heard.push(event);
        if end {
            break;
        }
    }
    heard
}

fn hands_of(events: &[Event]) -> Vec<(String, String, serde_json::Value)> {
    events
        .iter()
        .filter_map(|event| match &event.what {
            What::Hands { device, hand, args, .. } => Some((device.clone(), hand.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_quick_rule_goes_as_a_hand_to_the_device_that_heard_or_the_room_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (_llm, dialog) = crate::dialog::dialog_service::tests::scripted(Box::new(|_, _| {
        crate::dialog::dialog_service::tests::words("Не знаю.")
    }));
    let ours = ours_in_rooms(&app, dialog);
    // The station's ear sends no `hands_done`: its commands go into its answer.
    let louder = ear(&ours, kitchen("t-1", "громче"), |_, _, _| None).await;
    let hands = hands_of(&louder);
    assert!(!hands.is_empty(), "{louder:?}");
    assert!(hands.iter().all(|(device, ..)| device == "kitchen"), "{hands:?}");
    for (_, hand, args) in &hands {
        let command = crate::ear::hands::command_of(args).expect("the station's own command");
        assert_eq!(hand, command.name());
    }
    assert!(matches!(louder.last().unwrap().what, What::End { outcome: Outcome::Answered, .. }));
    // Another room's is told past the answer, whose words name the place: the station that heard could only put a
    // command into its own (docs/plans/control-from-anywhere.md).
    let pressed = Pressed::on(&app);
    let there = ear(&ours, kitchen("t-2", "в спальне выключи музыку"), |_, _, _| None).await;
    assert!(hands_of(&there).is_empty(), "{there:?}");
    assert_eq!(pressed.all(), ["bedroom stop_player"]);
    assert_eq!(said_of(&there), "Выключено на колонке «спальня».");
}

/// The words of an answer, as they were said.
fn said_of(events: &[Event]) -> String {
    let words = events.iter().filter_map(|event| match &event.what {
        What::Say { text, .. } => Some(text.as_str()),
        _ => None,
    });
    words.collect::<Vec<_>>().join(" ")
}

/// A phrase said into a phone: its own ear, no hands of its own.
fn into_a_phone(turn: &str, text: &str) -> Phrase {
    let device = format!("{}1", crate::core::origin::PHONE_PREFIX);
    Phrase {
        place: Place { device, room: None, kind: Kind::Phone, screen: true, speaker: true },
        lang: Some("ru".into()),
        ..phrase(turn, text, Opened::Button, Context::default())
    }
}

fn to_the_computer(turn: &str, text: &str) -> Phrase {
    Phrase { lang: Some("ru".into()), ..phrase(turn, text, Opened::Text, Context::default()) }
}

/// The owner, 31.12: a radio begun from the phone could not be stopped from it, nor from the computer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_said_to_the_computer_or_into_a_phone_is_done_on_the_speaker_that_plays_with_no_model() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let pressed = Pressed::on(&app);
    let (llm, dialog) = once("never_called", "Не знаю.");
    let ours = ours_in(&app, dialog, Rooms { playing: vec![("bedroom", "Jazz FM")], computer: true });
    for said in [into_a_phone("t-1", "Выключи музыку."), to_the_computer("t-2", "выключи радио на колонке")]
    {
        let turn = said.turn.clone();
        let events = talk(&*ours, said).await;
        holds_the_contract(&turn, &events);
        assert_eq!(said_of(&events), "Выключено на колонке «спальня».", "{turn}: {events:?}");
        assert!(hands_of(&events).is_empty(), "{turn}: a phone has no hands to do it by: {events:?}");
    }
    let louder = talk(&*ours, into_a_phone("t-3", "погромче")).await;
    assert_eq!(said_of(&louder), "Сделано на колонке «спальня».", "{louder:?}");
    assert_eq!(pressed.all(), ["bedroom stop_player", "bedroom stop_player", "bedroom louder"]);
    assert!(llm.requests.lock().unwrap().is_empty(), "no model for it");
}

/// What the narrow step leaves to the model or to the talk itself: a bare word in the answer window, two speakers
/// playing, a home where nothing plays.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_that_may_be_about_something_else_is_not_done_on_a_speaker_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let pressed = Pressed::on(&app);
    let (llm, dialog) = once("never_called", "Поняла.");
    let playing = |rooms: &[(&'static str, &'static str)]| Rooms { playing: rooms.to_vec(), computer: true };
    let ours = ours_in(&app, dialog.clone(), playing(&[("bedroom", "Jazz FM")]));
    let window = Phrase { opened: Opened::Window, ..to_the_computer("t-1", "стоп") };
    talk(&*ours, window).await;
    assert!(pressed.all().is_empty(), "a bare word after our answer is about the answer: {:?}", pressed.all());
    for (turn, rooms) in [("t-2", vec![("bedroom", "Jazz FM"), ("kitchen", "Rock FM")]), ("t-3", vec![])] {
        let asked = llm.requests.lock().unwrap().len();
        let ours = ours_in(&app, dialog.clone(), playing(&rooms));
        talk(&*ours, into_a_phone(turn, "выключи музыку")).await;
        assert!(pressed.all().is_empty(), "{turn}: {:?}", pressed.all());
        assert!(llm.requests.lock().unwrap().len() > asked, "{turn}: the model is asked");
    }
}

/// The model's own call from a phone: offered at once while something plays, done on the device by the same rule, and
/// what it reads back names the place or the devices to choose of.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_model_s_call_from_a_phone_acts_on_the_speaker_that_plays_or_is_given_their_names() {
    use crate::dialog::llm::LlmMessage;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let pressed = Pressed::on(&app);
    let input = |room: Option<&str>| {
        let room = room.map(|room| ("room".to_string(), room.into()));
        serde_json::Map::from_iter([("action".to_string(), "next".into())].into_iter().chain(room))
    };
    let read = |llm: &crate::dialog::dialog_service::tests::Scripted| {
        let requests = llm.requests.lock().unwrap();
        let mut results =
            requests.iter().flat_map(|request| request.messages.clone()).filter_map(|message| match message {
                LlmMessage::Tool(results) => Some(results.into_iter().map(|result| result.content).collect::<String>()),
                _ => None,
            });
        results.next_back().unwrap_or_default()
    };
    let both = || Rooms { playing: vec![("bedroom", "Jazz FM"), ("kitchen", "Rock FM")], computer: true };

    let (llm, dialog) = once_with("control_playback", input(None), "Дальше.");
    let one = ours_in(&app, dialog, Rooms { playing: vec![("bedroom", "Jazz FM")], computer: true });
    let events = talk(&*one, into_a_phone("t-1", "поставь что-нибудь другое")).await;
    assert_eq!(pressed.all(), ["bedroom next_track"], "{events:?}");
    let told = read(&llm);
    assert!(told.starts_with("done on «спальня»"), "{told}");
    assert!(told.contains("«Включено следующее на колонке «спальня».»"), "what the person heard: {told}");

    let (llm, dialog) = once_with("control_playback", input(None), "На какой?");
    talk(&*ours_in(&app, dialog, both()), into_a_phone("t-2", "поставь что-нибудь другое")).await;
    assert_eq!(pressed.all().len(), 1, "nothing is done while it is not clear where");
    let refused = read(&llm);
    assert!(refused.contains("«кухня» (Rock FM)") && refused.contains("«спальня» (Jazz FM)"), "{refused}");

    let (_, dialog) = once_with("control_playback", input(Some("кухня")), "Дальше.");
    talk(&*ours_in(&app, dialog, both()), into_a_phone("t-3", "поставь что-нибудь другое")).await;
    assert_eq!(pressed.all().last().map(String::as_str), Some("kitchen next_track"));
}

/// A model that calls `tool` once, then answers with `words`; its requests are kept.
type Once = (Arc<crate::dialog::dialog_service::tests::Scripted>, Arc<crate::dialog::DialogService>);

fn once(tool: &'static str, words: &'static str) -> Once {
    once_with(tool, serde_json::Map::new(), words)
}

/// `once` with the call's arguments.
fn once_with(tool: &'static str, input: serde_json::Map<String, serde_json::Value>, words: &'static str) -> Once {
    use crate::dialog::llm::{AssistantTurn, LlmEvent, LlmMessage, ToolCall};
    crate::dialog::dialog_service::tests::scripted(Box::new(move |_, request| match request.messages.last() {
        Some(LlmMessage::User(_)) if request.tools.iter().any(|offered| offered.name == tool) => {
            vec![Ok(LlmEvent::Turn(AssistantTurn {
                tool_calls: vec![ToolCall {
                    id: "c-1".into(),
                    name: tool.into(),
                    input: input.clone(),
                    error: None,
                    written: None,
                }],
                ..AssistantTurn::default()
            }))]
        }
        _ => crate::dialog::dialog_service::tests::words(words),
    }))
}

/// The fast route without the quick rules: the model takes the phrase.
fn no_quick_rules(app: &Arc<App>) {
    let mut settings = crate::thinking::Settings::default();
    settings.fast.steps.retain(|step| step != "quick");
    app.settings.set(&crate::thinking::THINKING, &settings, None).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hand_s_error_reaches_the_model_in_words() {
    use crate::dialog::llm::LlmMessage;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    no_quick_rules(&app);
    let (llm, dialog) = once("lamp_toggle", "Лампа не ответила.");
    let ours = ours_in_rooms(&app, dialog);
    let mut lamp = kitchen("t-1", "включи лампу");
    lamp.hands.push("lights".into());
    let events = ear(&ours, lamp, |device, hand, _| {
        assert_eq!((device, hand), ("kitchen", "lamp.toggle"));
        Some((false, Some("лампа не в сети".into())))
    })
    .await;
    assert_eq!(hands_of(&events).len(), 1, "{events:?}");
    assert!(
        events.iter().any(|event| matches!(&event.what, What::Say { text, .. } if text == "Лампа не ответила.")),
        "{events:?}"
    );
    let requests = llm.requests.lock().unwrap();
    let results: Vec<String> = requests
        .iter()
        .flat_map(|request| request.messages.iter())
        .filter_map(|message| match message {
            LlmMessage::Tool(results) => Some(results.iter().map(|result| result.content.clone()).collect::<Vec<_>>()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(results.iter().any(|result| result.contains("лампа не в сети")), "{results:?}");
    let offered: Vec<String> = requests[0].tools.iter().map(|tool| tool.name.clone()).collect();
    assert!(offered.contains(&"set_volume".to_string()), "the place's hands are tools: {offered:?}");
    assert!(!offered.contains(&"bluetooth".to_string()), "only the hands the place has: {offered:?}");
    let lamp = requests[0].tools.iter().find(|tool| tool.name == "lamp_toggle").expect("the named hand");
    assert_eq!(lamp.description, "Turn the kitchen lamp on or off", "its English line for the model");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_device_with_its_own_assistant_gets_a_handoff() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "none");
    let ours = app.thinking.clone();
    let without = talk(&*ours, kitchen("t-1", "расскажи анекдот")).await;
    assert!(!without.iter().any(|event| matches!(event.what, What::Handoff { .. })), "{without:?}");
    let mut with_alice = kitchen("t-2", "расскажи анекдот");
    with_alice.hands.push("assistant".into());
    let with = talk(&*ours, with_alice).await;
    // No model may answer: the assistant takes it as a conversation (the journal's capability).
    assert!(
        with.iter().any(|event| matches!(&event.what, What::Handoff { capability: Some(capability), text: None }
            if capability == "chat")),
        "{with:?}"
    );
    assert!(matches!(with.last().unwrap().what, What::End { outcome: Outcome::HandedOff, .. }));
}

/// «Свой + Яндекс» (29.12.2026): the model's call finds nothing of ours, and the phrase goes to the device's assistant:
/// the turn ends there, the model is not asked to word it, the history keeps who took it. Asked for another room,
/// whose device heard nothing, it is not handed on; nor without an assistant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_model_s_call_with_nothing_of_ours_goes_to_the_device_s_assistant_and_ends_the_turn() {
    let dir = tempfile::tempdir().unwrap();
    // One track of the home's own, and it is not what is asked for.
    std::fs::create_dir_all(dir.path().join("content/music")).unwrap();
    std::fs::write(dir.path().join("content/music/Группа крови.mp3"), b"ID3").unwrap();
    let app = app(dir.path(), "echo");
    no_quick_rules(&app);
    let asked_for = |room: Option<&str>| {
        let room = room.map(|room| ("room".to_string(), room.into()));
        serde_json::Map::from_iter([("query".to_string(), "колыбельная".into())].into_iter().chain(room))
    };
    const NOT_FOUND: &str = "По запросу «колыбельная» ничего не нашлось.";
    let (llm, dialog) = once_with("play_music", asked_for(None), "Такого нет.");
    let ours = ours_in_rooms(&app, dialog.clone());
    let music = |turn: &str, text: &str, assistant: bool| {
        let mut phrase = kitchen(turn, text);
        phrase.hands.push("music".into());
        phrase.hands.extend(assistant.then(|| "assistant".to_string()));
        phrase
    };
    let events = ear(&ours, music("t-1", "включи колыбельную", true), |_, _, _| None).await;
    assert!(
        events.iter().any(|event| matches!(&event.what, What::Handoff { capability: Some(capability), text: None }
            if capability == "music")),
        "{events:?}"
    );
    let What::End { outcome, said, .. } = &events.last().unwrap().what else { panic!("the end is last: {events:?}") };
    assert_eq!((*outcome, said.as_str()), (Outcome::HandedOff, ""), "{events:?}");
    assert_eq!(llm.requests.lock().unwrap().len(), 1, "the model has nothing to word");

    let alone = ear(&ours, music("t-2", "включи колыбельную", false), |_, _, _| None).await;
    assert!(!alone.iter().any(|event| matches!(event.what, What::Handoff { .. })), "{alone:?}");
    let messages = |llm: &crate::dialog::dialog_service::tests::Scripted, at: usize| {
        format!("{:?}", llm.requests.lock().unwrap()[at].messages)
    };
    let history = messages(&llm, 1);
    assert!(history.contains(crate::skills::skill::YANDEX_TOOK_IT), "{history}");
    let last = messages(&llm, 2);
    assert!(last.contains(NOT_FOUND), "with no assistant our skill's words come back to the model: {last}");

    // The kitchen's assistant heard «в спальне», the bedroom's heard nothing: there it stays ours to answer.
    let (llm, dialog) = once_with("play_music", asked_for(Some("спальня")), "Такого нет.");
    let ours = ours_in_rooms(&app, dialog);
    let there = ear(&ours, music("t-3", "включи колыбельную в спальне", true), |_, _, _| None).await;
    assert!(!there.iter().any(|event| matches!(event.what, What::Handoff { .. })), "{there:?}");
    let last = messages(&llm, 1);
    assert!(last.contains(NOT_FOUND), "our skill's words come back to the model: {last}");
}

/// A skill's question on a station, in the order the station's chain has it: «listen after» before its words, its
/// dialog followed — the reply in the window, with no wake word, is the skill's again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_skill_s_question_listens_before_its_words_and_its_dialog_takes_the_reply() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (_llm, dialog) = crate::dialog::dialog_service::tests::scripted(Box::new(|_, _| {
        crate::dialog::dialog_service::tests::words("Не знаю.")
    }));
    let ours = ours_in_rooms(&app, dialog);
    let asked = ear(&ours, kitchen("t-1", "поставь таймер на чай"), |_, _, _| None).await;
    let listens = asked.iter().position(
        |event| matches!(&event.what, What::Ask { question, .. } if question == crate::talk::thinking::STATION_LISTENS),
    );
    let says = asked.iter().position(|event| matches!(event.what, What::Say { .. }));
    assert!(matches!((listens, says), (Some(listens), Some(says)) if listens < says), "{asked:?}");
    assert!(
        asked.iter().any(|event| matches!(&event.what, What::Follow { capability, ttl_ms }
            if capability == "timers" && *ttl_ms > 0)),
        "{asked:?}"
    );
    assert!(matches!(asked.last().unwrap().what, What::End { outcome: Outcome::Asked, .. }), "{asked:?}");
    let mut reply = kitchen("t-2", "на две минуты");
    reply.opened = Opened::Window;
    reply.to.by = By::Window;
    let set = ear(&ours, reply, |_, _, _| None).await;
    assert!(!hands_of(&set).is_empty(), "the timer's own dialog took the reply: {set:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_risky_hand_is_asked_first_and_runs_after_yes() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    no_quick_rules(&app);
    let ours = ours_in_rooms(&app, once("door_open", "Открыть входную дверь?").1);
    let mut open = kitchen("t-1", "открой дверь");
    open.hands.push("door".into());
    let asked = ear(&ours, open.clone(), |_, _, _| panic!("not before «да»")).await;
    assert!(hands_of(&asked).is_empty(), "{asked:?}");
    assert!(asked
        .iter()
        .any(|event| matches!(&event.what, What::Say { text, .. } if text == "Открыть входную дверь?")));
    let mut yes = open;
    yes.turn = "t-2".into();
    yes.text = "да".into();
    yes.opened = Opened::Window;
    yes.context = Context { answer_to: Some("question".into()), after: Some(After::Ask), ..Context::default() };
    // Another's «да» (docs/plans/voices-apart.md) runs nothing, and the question waits on for the person's own.
    let mut another = yes.clone();
    another.turn = "t-3".into();
    another.who.voice = Some(crate::door::Voice::Other);
    let kept = ear(&ours, another, |_, _, _| panic!("not on another's «да»")).await;
    assert!(hands_of(&kept).is_empty(), "{kept:?}");
    let opened = ear(&ours, yes, |device, hand, _| {
        assert_eq!((device, hand), ("kitchen", "door.open"));
        Some((true, None))
    })
    .await;
    assert_eq!(hands_of(&opened).len(), 1, "{opened:?}");
    assert!(
        opened.iter().any(|event| matches!(&event.what, What::Say { text, .. } if text == "Готово.")),
        "{opened:?}"
    );
}

/// An offer of the face («Поручить агенту?») is taken by the person's «да», not by another's voice: it waits on
/// (docs/plans/voices-apart.md).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_s_yes_takes_no_offer() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let offers = &app.talk.asked;
    offers.offer("computer", "Поручить агенту?", "сравни тарифы", None);
    let mut another = phrase("t-1", "да", Opened::Window, Context::default());
    another.who.voice = Some(crate::door::Voice::Other);
    let events = talk(&*app.thinking, another).await;
    assert!(offers.offer_open("computer").is_some(), "it waits for the person: {events:?}");
    let mut no = phrase("t-2", "нет", Opened::Window, Context::default());
    no.who.voice = Some(crate::door::Voice::Other);
    talk(&*app.thinking, no).await;
    assert!(offers.offer_open("computer").is_some(), "nor does another's «нет» take it away");
    talk(&*app.thinking, phrase("t-3", "нет", Opened::Window, Context::default())).await;
    assert!(offers.offer_open("computer").is_none(), "the person's does");
}

/// Words the open window let go change no language: a noise read as «Yeah» left a Russian home asking in English (finding
/// 39 of the hand checks of 27.12). Said to the home, they do.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn words_the_window_let_go_leave_the_home_its_language() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    app.talk.heard_in("computer", "ru");
    let english = |turn: &str, opened, voice| {
        let mut phrase = phrase(turn, "Yeah, that is what they told me", opened, Context::default());
        phrase.who.voice = voice;
        phrase
    };
    let let_go = talk(&*app.thinking, english("t-1", Opened::Window, Some(crate::door::Voice::Other))).await;
    assert!(shape(&let_go).iter().any(|event| event.starts_with("end Dropped")), "{let_go:?}");
    assert_eq!(app.talk.lang("computer"), "ru");
    talk(&*app.thinking, english("t-2", Opened::Button, None)).await;
    assert_eq!(app.talk.lang("computer"), "en");
}

/// The card live for typed phrases, the model at home too (D7 off for the test).
fn card_for_text(app: &Arc<App>, on: bool) {
    let mut settings = crate::thinking::Settings::default();
    let variant =
        if on { crate::thinking::settings::CardVariant::Card } else { crate::thinking::settings::CardVariant::All };
    settings.card.variant = crate::thinking::settings::Varies::By(std::collections::BTreeMap::from([
        ("default".to_string(), crate::thinking::settings::CardVariant::All),
        ("text".to_string(), variant),
    ]));
    settings.card.local_all = false;
    app.settings.set(&crate::thinking::THINKING, &settings, None).unwrap();
}

/// A model that opens `group` in its first round, calls `tool` once it is offered, then answers in words.
fn opening(group: &'static str, tool: &'static str) -> Once {
    use crate::dialog::llm::{AssistantTurn, LlmEvent, LlmMessage, ToolCall};
    crate::dialog::dialog_service::tests::scripted(Box::new(move |_, request| {
        let offered = |name: &str| request.tools.iter().any(|offered| offered.name == name);
        let called = |name: &str| {
            request.messages.iter().any(|message| {
                matches!(message, LlmMessage::Assistant(turn) if turn.tool_calls.iter().any(|call| call.name == name))
            })
        };
        let call = |name: &str, input: serde_json::Value| {
            vec![Ok(LlmEvent::Turn(AssistantTurn {
                tool_calls: vec![ToolCall {
                    id: name.into(),
                    name: name.into(),
                    input: input.as_object().cloned().unwrap(),
                    error: None,
                    written: None,
                }],
                ..AssistantTurn::default()
            }))]
        };
        if offered(tool) && !called(tool) {
            call(tool, serde_json::json!({"text": "чайник", "in_seconds": 60}))
        } else if offered("open") && !called("open") {
            call("open", serde_json::json!({"groups": [group]}))
        } else {
            crate::dialog::dialog_service::tests::words("Готово.")
        }
    }))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_model_opens_a_group_and_calls_its_tool_in_the_next_round() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    card_for_text(&app, true);
    let (llm, dialog) = opening("reminders", "set_reminder");
    let ours = ours_in_rooms(&app, dialog);
    let mut typed = phrase("t-1", "Не дай мне забыть про чайник через минуту", Opened::Text, Context::default());
    typed.budget.voice = false;
    let events = talk(&*ours, typed).await;
    let What::Begun { request, .. } = &events[0].what else { panic!("begun first: {events:?}") };
    let requests = llm.requests.lock().unwrap();
    let names = |index: usize| requests[index].tools.iter().map(|tool| tool.name.clone()).collect::<Vec<_>>();
    assert!(
        names(0).contains(&"open".to_string()) && !names(0).contains(&"set_reminder".to_string()),
        "{:?}",
        names(0)
    );
    assert!(names(1).contains(&"set_reminder".to_string()), "opened for the next round: {:?}", names(1));
    assert!(requests[0].system.contains("- reminders:"), "the catalog is on the card");
    let line = line_of(&app, request);
    assert_eq!(line.variants.card, "card");
    assert_eq!(line.rounds[0].opened, ["reminders"]);
    assert!(line.rounds.iter().any(|round| round.calls.contains(&"set_reminder".to_string())), "{line:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_panel_s_chat_answers_on_the_card_and_without_it_from_the_next_phrase() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    card_for_text(&app, true);
    let (llm, dialog) = once("never_called", "Привет!");
    let ours = ours_in_rooms(&app, dialog);
    let principal = app.access.household.speaker(None);
    let typed = |text: &str| crate::talk::Turn {
        text: text.into(),
        origin: crate::talk::Origin::computer(crate::talk::Activator::Text),
        heard: None,
        voice: false,
        screen: true,
        fresh: false,
        named: false,
        tools: crate::skills::tools::ToolsKind::Conversation,
        files: Vec::new(),
    };
    let mut first = crate::thinking::panel::talk(&ours, &principal, &typed("Привет"));
    let mut seen = Vec::new();
    while let Some(event) = first.events.recv().await {
        seen.push(event);
    }
    assert!(matches!(seen.first(), Some(crate::talk::TalkEvent::Start { .. })), "{seen:?}");
    assert!(
        seen.iter().any(|event| matches!(event, crate::talk::TalkEvent::Phrase { text, .. } if text == "Привет!")),
        "{seen:?}"
    );
    assert!(matches!(seen.last(), Some(crate::talk::TalkEvent::Done { .. })), "{seen:?}");
    card_for_text(&app, false);
    let mut second = crate::thinking::panel::talk(&ours, &principal, &typed("Как дела?"));
    while second.events.recv().await.is_some() {}
    let requests = llm.requests.lock().unwrap();
    let has_open = |index: usize| requests[index].tools.iter().any(|tool| tool.name == "open");
    assert!(has_open(0), "on the card");
    assert!(!has_open(requests.len() - 1), "every tool again from the next phrase");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn through_use_the_opened_tools_come_as_text_and_the_offer_stays_the_same() {
    use crate::dialog::llm::{AssistantTurn, LlmEvent, LlmMessage, ToolCall};
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    card_for_text(&app, true);
    let mut settings = crate::thinking::Settings::of(&app.settings);
    settings.delivery = crate::thinking::settings::Varies::One(crate::thinking::settings::Delivery::Use);
    app.settings.set(&crate::thinking::THINKING, &settings, None).unwrap();
    let (llm, dialog) = crate::dialog::dialog_service::tests::scripted(Box::new(|_, request| {
        let called = |name: &str| {
            request.messages.iter().any(|message| {
                matches!(message, LlmMessage::Assistant(turn) if turn.tool_calls.iter().any(|call| call.name == name))
            })
        };
        let call = |name: &str, input: serde_json::Value| {
            vec![Ok(LlmEvent::Turn(AssistantTurn {
                tool_calls: vec![ToolCall {
                    id: name.into(),
                    name: name.into(),
                    input: input.as_object().cloned().unwrap(),
                    error: None,
                    written: None,
                }],
                ..AssistantTurn::default()
            }))]
        };
        if !called("open") {
            call("open", serde_json::json!({"groups": ["reminders"]}))
        } else if !called("use") {
            call("use", serde_json::json!({"tool": "set_reminder", "args": {"text": "чайник", "in_seconds": 60}}))
        } else {
            crate::dialog::dialog_service::tests::words("Готово.")
        }
    }));
    let ours = ours_in_rooms(&app, dialog);
    let mut typed = phrase("t-1", "Не дай мне забыть про чайник", Opened::Text, Context::default());
    typed.budget.voice = false;
    let events = talk(&*ours, typed).await;
    let What::Begun { request, .. } = &events[0].what else { panic!("begun first: {events:?}") };
    let requests = llm.requests.lock().unwrap();
    let names = |index: usize| requests[index].tools.iter().map(|tool| tool.name.clone()).collect::<Vec<_>>();
    assert!(names(0).contains(&"use".to_string()), "{:?}", names(0));
    assert_eq!(names(0), names(1), "the offer stays the same: the cache holds");
    let opened = requests[1]
        .messages
        .iter()
        .find_map(|message| match message {
            LlmMessage::Tool(results) => Some(results[0].content.clone()),
            _ => None,
        })
        .unwrap_or_default();
    assert!(opened.contains("Call them through use") && opened.contains("set_reminder"), "{opened}");
    assert_eq!(line_of(&app, request).variants.delivery, "use");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_word_s_agent_answers_its_talk_and_its_window_then_the_home_s_character() {
    use crate::platform::http::Provides;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (llm, dialog) = once("never_called", "Поставил.");
    let parts = crate::talk::Parts { dialog, ..app.provide() };
    let characters: crate::thinking::agent::Characters = Arc::new(|id, _| {
        (id == "butler:otto").then(|| ("Отто".to_string(), "Ты дворецкий Отто, говоришь коротко.".to_string()))
    });
    let ours = Arc::new(crate::thinking::OurThinking::new(crate::thinking::Deps {
        parts,
        personas: app.personas.clone(),
        people: crate::links::thinking::people(&app.access),
        settings: app.settings.clone(),
        devices: None,
        lines: Some(app.requests.clone()),
        titles: None,
        characters: Some(characters),
    }));
    let mut to_otto = phrase("t-1", "Отто, поставь таймер на чай", Opened::Word, Context::default());
    to_otto.to = To { agent: Some("butler:otto".into()), by: By::Word, name: Some("Отто".into()), part: None };
    let first = talk(&*ours, to_otto).await;
    assert!(first.iter().all(|event| event.speaker.as_deref() == Some("butler:otto")), "{first:?}");
    let What::Begun { request, .. } = &first[0].what else { panic!("begun first") };
    let line = line_of(&app, request);
    assert_eq!((line.agent.by.as_str(), line.agent.speaker.as_deref()), ("to", Some("butler:otto")));
    assert!(
        !line.sense.iter().any(|sensed| ["work", "groups", "profile"].contains(&sensed.kind.as_str())),
        "the removed kinds of «Чутьё» are not asked: {:?}",
        line.sense
    );
    {
        let requests = llm.requests.lock().unwrap();
        assert!(requests[0].system.contains("Ты дворецкий Отто"), "Otto's persona: {}", requests[0].system);
    }
    let reply = phrase("t-2", "и ещё одну минуту", Opened::Window, Context::default());
    let second = talk(&*ours, reply).await;
    assert!(
        second.iter().all(|event| event.speaker.as_deref() == Some("butler:otto")),
        "the window is Otto's: {second:?}"
    );
    let plain = phrase("t-3", "который час", Opened::Button, Context::default());
    let third = talk(&*ours, plain).await;
    assert!(third.iter().all(|event| event.speaker.as_deref() != Some("butler:otto")), "the home's again: {third:?}");
    let requests = llm.requests.lock().unwrap();
    assert!(!requests.last().unwrap().system.contains("Ты дворецкий Отто"));
}

/// A live provider whose session answers each reply as its script says; it keeps what it was given.
struct ScriptedLive {
    replies: std::sync::Mutex<std::collections::VecDeque<Vec<anyhow::Result<crate::thinking::live::LiveEvent>>>>,
    opened: std::sync::Mutex<Vec<(String, Vec<String>)>>,
    added: Arc<std::sync::Mutex<Vec<String>>>,
    results: Arc<std::sync::Mutex<Vec<String>>>,
}

struct ScriptedSession {
    live: Arc<ScriptedLive>,
}

impl crate::thinking::live::LiveSession for ScriptedSession {
    fn send(&self, _text: &str) {}

    fn result(&self, _call: &str, content: &str) {
        self.live.results.lock().unwrap().push(content.to_string());
    }

    fn add_tools(&self, tools: &[crate::dialog::llm::LlmTool]) -> bool {
        self.live.added.lock().unwrap().extend(tools.iter().map(|tool| tool.name.clone()));
        true
    }

    fn events(&self) -> futures::stream::BoxStream<'static, anyhow::Result<crate::thinking::live::LiveEvent>> {
        let reply = self.live.replies.lock().unwrap().pop_front().unwrap_or_default();
        futures::stream::iter(reply).boxed()
    }
}

struct Provider(Arc<ScriptedLive>);

impl crate::thinking::live::LiveProvider for Provider {
    fn open(
        &self,
        instructions: &str,
        tools: &[crate::dialog::llm::LlmTool],
    ) -> anyhow::Result<Arc<dyn crate::thinking::live::LiveSession>> {
        self.0
            .opened
            .lock()
            .unwrap()
            .push((instructions.to_string(), tools.iter().map(|tool| tool.name.clone()).collect()));
        Ok(Arc::new(ScriptedSession { live: self.0.clone() }))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_live_session_opens_with_the_card_its_calls_run_here_and_a_drop_goes_on_in_the_pipeline() {
    use crate::dialog::llm::{LlmMessage, ToolCall};
    use crate::thinking::live::LiveEvent;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (llm, dialog) = once("never_called", "Ответ конвейера.");
    let ours = ours_in_rooms(&app, dialog);
    let call = |name: &str, input: serde_json::Value| {
        Ok(LiveEvent::Call(ToolCall {
            id: name.into(),
            name: name.into(),
            input: input.as_object().cloned().unwrap(),
            error: None,
            written: None,
        }))
    };
    let live = Arc::new(ScriptedLive {
        replies: std::sync::Mutex::new(std::collections::VecDeque::from([
            vec![
                call("open", serde_json::json!({"groups": ["reminders"]})),
                call("set_timer", serde_json::json!({"seconds": 240})),
                Ok(LiveEvent::Text("Готово.".into())),
                Ok(LiveEvent::Done),
            ],
            vec![Err(anyhow::anyhow!("the network dropped"))],
        ])),
        opened: std::sync::Mutex::new(Vec::new()),
        added: Arc::new(std::sync::Mutex::new(Vec::new())),
        results: Arc::new(std::sync::Mutex::new(Vec::new())),
    });
    let thinking = crate::thinking::live::LiveThinking::new(ours, Arc::new(Provider(live.clone())));
    let first = talk(&thinking, kitchen("t-1", "Не дай мне забыть про чайник и поставь таймер")).await;
    {
        let opened = live.opened.lock().unwrap();
        assert_eq!(opened.len(), 1, "one session");
        assert!(opened[0].0.contains("Tools come in groups"), "the card is the session's instructions");
        assert!(
            opened[0].1.contains(&"open".to_string()) && opened[0].1.contains(&"recall".to_string()),
            "{:?}",
            opened[0].1
        );
    }
    assert!(
        live.added.lock().unwrap().contains(&"set_reminder".to_string()),
        "the opened group's tools join the session"
    );
    assert!(
        first.iter().any(|event| matches!(&event.what, What::Hands { device, .. } if device == "kitchen")),
        "the timer as hands: {first:?}"
    );
    assert!(first.iter().any(|event| matches!(&event.what, What::Say { text, .. } if text == "Готово.")));
    // The network drops: the pipeline goes on, with the live exchange in its history.
    let second = talk(&thinking, kitchen("t-2", "а что я просил?")).await;
    assert!(
        second.iter().any(|event| matches!(&event.what, What::Say { text, .. } if text == "Ответ конвейера.")),
        "{second:?}"
    );
    let requests = llm.requests.lock().unwrap();
    let history: Vec<String> = requests
        .last()
        .unwrap()
        .messages
        .iter()
        .filter_map(|message| match message {
            LlmMessage::User(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(history.iter().any(|text| text.contains("Не дай мне забыть")), "the same history: {history:?}");
}

/// What has been done once is not done again: a session that breaks after its call says so, and the phrase does not go
/// to the pipeline.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_live_session_that_breaks_after_a_call_does_not_send_the_phrase_again() {
    use crate::dialog::llm::ToolCall;
    use crate::thinking::live::LiveEvent;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (llm, dialog) = once("never_called", "Ответ конвейера.");
    let input = serde_json::json!({"seconds": 240}).as_object().cloned().unwrap();
    let call = ToolCall { id: "set_timer".into(), name: "set_timer".into(), input, error: None, written: None };
    let live = Arc::new(ScriptedLive {
        replies: std::sync::Mutex::new(std::collections::VecDeque::from([vec![
            Ok(LiveEvent::Call(call)),
            Err(anyhow::anyhow!("the network dropped")),
        ]])),
        opened: std::sync::Mutex::new(Vec::new()),
        added: Arc::new(std::sync::Mutex::new(Vec::new())),
        results: Arc::new(std::sync::Mutex::new(Vec::new())),
    });
    let thinking =
        crate::thinking::live::LiveThinking::new(ours_in_rooms(&app, dialog), Arc::new(Provider(live.clone())));
    let events = talk(&thinking, kitchen("t-1", "Поставь таймер на четыре минуты")).await;
    assert_eq!(live.results.lock().unwrap().len(), 1, "the call has run");
    assert!(llm.requests.lock().unwrap().is_empty(), "the pipeline is not asked: {events:?}");
    let Some(What::End { outcome, .. }) = events.last().map(|event| &event.what) else { panic!("an end: {events:?}") };
    assert_eq!(*outcome, Outcome::Failed);
    let failed = crate::talk::pack::of("ru").failed;
    assert!(events.iter().any(|event| matches!(&event.what, What::Say { text, .. } if text == failed)), "{events:?}");
}

/// What a person and a live model said to each other without Thinking (`Told::Aside`): a line of the chat, and the talk
/// goes on from it. The same by the route a Турбо sends it through.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_a_live_model_answered_by_itself_is_in_the_chat_and_in_the_talks_memory() {
    use crate::dialog::llm::LlmMessage;
    use crate::door::{Heard, News, Told};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    app.chat.start();
    no_quick_rules(&app);
    let (llm, dialog) = once("never_called", "Рыжий.");
    let ours = ours_in_rooms(&app, dialog);
    let heard = Heard { by: "cloud".into(), ms: Some(900), model: Some("gpt-live-1.2".into()) };
    let aside = |turn: &str, text: &str| Phrase {
        heard: Some(heard.clone()),
        ..phrase(turn, text, Opened::Button, Context::default())
    };
    let told = Told::Aside {
        phrase: Box::new(aside("t-1", "У меня есть кот")),
        said: "Здорово! Как его зовут?".into(),
    };
    ours.tell(News::new(told));
    talk(&*ours, phrase("t-2", "какого он цвета", Opened::Button, Context::default())).await;
    let asked = llm.requests.lock().unwrap().last().unwrap().messages.clone();
    let said: Vec<String> = asked
        .iter()
        .filter_map(|message| match message {
            LlmMessage::User(text) => Some(text.clone()),
            LlmMessage::Assistant(turn) => Some(turn.content.clone()),
            _ => None,
        })
        .collect();
    assert!(said.iter().any(|text| text.contains("У меня есть кот")), "{said:?}");
    assert!(said.iter().any(|text| text.contains("Как его зовут?")), "{said:?}");

    // The talk layer behind the switch keeps it as well.
    let told = Told::Aside { phrase: Box::new(aside("t-3", "Спасибо")), said: "Не за что.".into() };
    talk_of(&app).tell(News::new(told));

    let token = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
    let send = async |method: &str, path: &str, body: serde_json::Value| {
        let request = axum::http::Request::builder().method(method).uri(format!("/api/v1/talk/{path}"));
        let request =
            request.header("content-type", "application/json").header("authorization", format!("Bearer {token}"));
        let body = if body.is_null() { axum::body::Body::empty() } else { axum::body::Body::from(body.to_string()) };
        let mut request = request.body(body).unwrap();
        let from: std::net::SocketAddr = "127.0.0.1:5000".parse().unwrap();
        request.extensions_mut().insert(axum::extract::ConnectInfo(from));
        let response = crate::app::router(app.clone()).oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default())
    };
    let heard = serde_json::json!({ "by": "cloud", "ms": 900, "what": "gpt-live-1.2" });
    let words = serde_json::json!({ "text": "Доброе утро", "said": "Доброе! Как спалось?", "heard": heard });
    assert_eq!(send("POST", "aside", words).await.0, 200);
    assert_eq!(send("POST", "aside", serde_json::json!({ "text": "Доброе утро" })).await.0, 400, "said by nobody");
    let mut lines = String::new();
    for _ in 0..100 {
        lines = send("GET", "threads/main/messages", serde_json::Value::Null).await.1["message"]["lines"].to_string();
        if lines.contains("Доброе! Как спалось?") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    for words in
        ["У меня есть кот", "Здорово! Как его зовут?", "Спасибо", "Не за что.", "Доброе утро", "Доброе! Как спалось?"]
    {
        assert_eq!(lines.matches(words).count(), 1, "«{words}» once: {lines}");
    }
    assert_eq!(lines.matches("gpt-live-1.2").count(), 3, "its three answers name it: {lines}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_every_built_in_app_the_catalog_and_the_card_s_tools_stay_within_their_caps() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    card_for_text(&app, true);
    let (llm, dialog) = once("never_called", "Да.");
    let ours = ours_in_rooms(&app, dialog);
    let mut typed = phrase("t-1", "Какая погода и что нового?", Opened::Text, Context::default());
    typed.budget.voice = false;
    talk(&*ours, typed).await;
    let requests = llm.requests.lock().unwrap();
    let request = &requests[0];
    let caps = crate::thinking::Settings::default().card.caps;
    let catalog = request.system.split("The groups:").nth(1).unwrap_or_default();
    let catalog = catalog.split("\n\n").next().unwrap_or_default();
    assert!(!catalog.trim().is_empty(), "the catalog is on the card: {}", request.system);
    assert!(
        crate::dialog::estimate_tokens(catalog) <= caps.catalog,
        "{} tokens: {catalog}",
        crate::dialog::estimate_tokens(catalog)
    );
    let works = ["work_start", "work_add", "work_do", "project_make", "app_card"];
    let tools: Vec<_> = request.tools.iter().filter(|tool| !works.contains(&tool.name.as_str())).cloned().collect();
    assert!(
        crate::thinking::card::tools_tokens(&tools) <= caps.tools,
        "{:?}",
        tools.iter().map(|tool| &tool.name).collect::<Vec<_>>()
    );
}

/// docs/plans/widgets-apps.md, stage 2: in a project's chat whose desk shows an app's card, the tool that reads cards
/// is on the start card and the turn is told what the desk shows; elsewhere neither.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn in_a_project_s_chat_the_desk_s_cards_are_on_the_card() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    card_for_text(&app, true);
    let (llm, dialog) = once("never_called", "Готово.");
    let ours = ours_in_rooms(&app, dialog);
    let principal = app.access.household.speaker(None);
    let cafe = app.chat.create_project(&principal, "Кофейня").unwrap();
    let layout = serde_json::json!([{ "v": 1, "added": ["package.p-0123456789ab.card.sales"] }]);
    app.db
        .with(|c| {
            c.execute(
                "INSERT INTO state (kind, device, items, updated_at) VALUES ('desk', ?1, ?2, 'now')",
                [crate::talk::desks::project_row(&cafe.id), layout.to_string()],
            )
        })
        .unwrap();
    let typed = |thread: Option<String>| crate::talk::Turn {
        text: "Как там выручка?".into(),
        origin: crate::talk::Origin::computer(crate::talk::Activator::Text).in_thread(thread),
        heard: None,
        voice: false,
        screen: true,
        fresh: true,
        named: false,
        tools: crate::skills::tools::ToolsKind::Conversation,
        files: Vec::new(),
    };
    for thread in [Some(cafe.id.clone()), None] {
        let mut asked = crate::thinking::panel::talk(&ours, &principal, &typed(thread));
        while asked.events.recv().await.is_some() {}
    }
    let requests = llm.requests.lock().unwrap();
    let card_tool = |index: usize| requests[index].tools.iter().any(|tool| tool.name == "app_card");
    let told = |index: usize| {
        requests[index].system_tail.as_deref().unwrap_or_default().contains("This chat is the project «Кофейня».")
    };
    assert!(card_tool(0) && told(0), "{:?}", requests[0].system_tail);
    let last = requests.len() - 1;
    assert!(!card_tool(last) && !told(last), "outside the project");
}

// ── «Разговор» asked for in words (docs/plans/continuous-talk-b.md, Б2) ─────────────────────────────────────────────

/// Our Thinking on the computer with this dialog.
fn ours_on(app: &Arc<App>, dialog: Arc<crate::dialog::DialogService>) -> Arc<crate::thinking::OurThinking> {
    use crate::platform::http::Provides;
    let parts = crate::talk::Parts { dialog, ..app.provide() };
    crate::links::thinking::ours(
        parts,
        app.personas.clone(),
        &app.access,
        app.settings.clone(),
        app.requests.clone(),
        None,
        None,
        None,
    )
}

/// «Ну, давай поговорим» is the talk pack's `talk.begin` with a filler before it: «Слушаю.» and the door's `talk`
/// before the end, with no model. «Давай поговорим о погоде» is no such phrase: the model answers, nothing begins.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_common_words_begin_the_talk_with_no_model_and_a_topic_goes_to_the_face() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, llm) = counted(&app);
    let events = talk(&*ours, phrase("t-1", "Ну, давай поговорим", Opened::Button, Context::default())).await;
    holds_the_contract("t-1", &events);
    let shaped = shape(&events);
    assert_eq!(shaped[shaped.len() - 3..], ["say Слушаю.", "talk true", "end Answered None Слушаю."], "{shaped:?}");
    assert!(llm.requests.lock().unwrap().is_empty(), "no model was asked");
    let topic = talk(&*ours, phrase("t-2", "Давай поговорим о погоде", Opened::Button, Context::default())).await;
    holds_the_contract("t-2", &topic);
    assert!(!shape(&topic).iter().any(|event| event.starts_with("talk")), "{topic:?}");
    assert!(shape(&topic).contains(&"say Сейчас солнечно.".to_string()), "the face answered: {topic:?}");
}

/// The owner's call of 29.12: «Сбрось звонок» went to the face, which looked for a telephone and found none. While a talk
/// stands, the words that hang up end it, with no model; with none on they are the face's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hanging_up_in_words_ends_the_talk_with_no_model() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, llm) = counted(&app);
    app.talk.talk_stands("computer", true);
    let off = crate::talk::pack::of("ru").talk.off;
    let ends = [format!("say {off}"), "talk false".to_string(), format!("end Answered None {off}")];
    for (turn, said) in [("t-1", "Сбрось звонок."), ("t-2", "ДиВи, положи трубку")] {
        let events = talk(&*ours, phrase(turn, said, Opened::Button, Context::default())).await;
        holds_the_contract(turn, &events);
        let shaped = shape(&events);
        assert_eq!(shaped[shaped.len() - 3..], ends, "{shaped:?}");
    }
    assert!(llm.requests.lock().unwrap().is_empty(), "no model was asked");
    app.talk.talk_stands("computer", false);
    let alone = talk(&*ours, phrase("t-3", "Сбрось звонок.", Opened::Button, Context::default())).await;
    assert!(!shape(&alone).iter().any(|event| event.starts_with("talk")), "{alone:?}");
    assert!(!llm.requests.lock().unwrap().is_empty(), "the face reads it");
}

/// The face's `talk_mode` in any words: its line is said as it is, and the door's `talk` comes before the end. A typed
/// phrase begins no voice talk: the face is told so and answers in its own words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_face_s_talk_mode_begins_the_talk_by_voice_only() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (llm, dialog) = once("talk_mode", "Это голосом.");
    let ours = ours_on(&app, dialog);
    let events = talk(&*ours, phrase("t-1", "не уходи, я ещё подумаю вслух", Opened::Button, Context::default())).await;
    holds_the_contract("t-1", &events);
    // The tool's `wait` and `doing` may come before its line or after it: the order of them is not the test's.
    let other = |event: &String| !event.starts_with("wait") && !event.starts_with("doing");
    let shaped: Vec<String> = shape(&events).into_iter().filter(other).collect();
    assert_eq!(shaped[shaped.len() - 3..], ["say Слушаю.", "talk true", "end Answered None Слушаю."], "{shaped:?}");
    let offered: Vec<String> = llm.requests.lock().unwrap()[0].tools.iter().map(|tool| tool.name.clone()).collect();
    assert!(offered.contains(&"talk_mode".to_string()), "{offered:?}");
    let typed = talk(&*ours, phrase("t-2", "давай поговорим голосом", Opened::Text, Context::default())).await;
    holds_the_contract("t-2", &typed);
    let shaped = shape(&typed);
    assert!(!shaped.iter().any(|event| event.starts_with("talk")), "{shaped:?}");
    assert!(shaped.contains(&"say Это голосом.".to_string()), "{shaped:?}");
}

/// М2 of docs/plans/continuous-talk-b9-fixes.md (fix 6 of the recheck of 21.12: «Можешь больше не слушать и не
/// разговаривать» got «Хорошо, отключаю режим разговора» with nothing done): while «Разговор» is on, the face's card
/// carries `talk_mode`, the tool of the mode's act, whatever the card's variant; the face ends the talk with it, and
/// the door's `talk` off comes before the end. With no talk on, the start card leaves it to its catalog.
#[tokio::test]
async fn a_mode_on_puts_the_tools_of_its_acts_on_the_face_s_card() {
    use crate::dialog::llm::{AssistantTurn, LlmEvent, LlmMessage, ToolCall};
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let mut settings = crate::thinking::Settings::default();
    settings.card.variant = crate::thinking::settings::Varies::One(crate::thinking::settings::CardVariant::Card);
    settings.card.local_all = false;
    app.settings.set(&crate::thinking::THINKING, &settings, None).unwrap();
    let (llm, dialog) =
        crate::dialog::dialog_service::tests::scripted(Box::new(|_, request| match request.messages.last() {
            Some(LlmMessage::User(_)) if request.tools.iter().any(|offered| offered.name == "talk_mode") => {
                vec![Ok(LlmEvent::Turn(AssistantTurn {
                    tool_calls: vec![ToolCall {
                        id: "c-1".into(),
                        name: "talk_mode".into(),
                        input: serde_json::json!({ "on": false }).as_object().cloned().unwrap(),
                        error: None,
                        written: None,
                    }],
                    ..AssistantTurn::default()
                }))]
            }
            _ => crate::dialog::dialog_service::tests::words("Хорошо."),
        }));
    let ours = ours_on(&app, dialog);
    let offered = || {
        let requests = llm.requests.lock().unwrap();
        requests.last().map(|request| request.tools.iter().any(|tool| tool.name == "talk_mode"))
    };

    let alone = talk(&*ours, phrase("t-1", "Можешь больше не слушать", Opened::Button, Context::default())).await;
    holds_the_contract("t-1", &alone);
    assert_eq!(offered(), Some(false), "no mode on: the start card leaves it to the catalog");

    app.talk.talk_stands("computer", true);
    let text = "Можешь больше не слушать и не разговаривать";
    let events = talk(&*ours, phrase("t-2", text, Opened::Button, Context::default())).await;
    holds_the_contract("t-2", &events);
    let shaped: Vec<String> = shape(&events).into_iter().filter(|event| !event.starts_with("wait")).collect();
    let off = crate::talk::pack::of("ru").talk.off;
    assert_eq!(
        shaped[shaped.len() - 3..],
        [format!("say {off}"), "talk false".to_string(), format!("end Answered None {off}")],
        "{shaped:?}"
    );
}

// ── a work's question in a talk (docs/plans/continuous-talk-b.md, Б3) ────────────────────────────────────────────────

/// A work begun by the computer's ear that asks `text` now, as a system's question does.
fn asking(app: &Arc<App>, work: &str, text: &str) {
    use crate::talk::works::Question;
    app.talk
        .works
        .update(work, |work| {
            work.question = Some(Question::new(
                text.into(),
                crate::utils::time::now_ms() + 60_000,
                crate::talk::asked::Kind::Question,
            ));
        })
        .expect("the work");
    told(app, work, "asks");
}

fn told(app: &Arc<App>, work: &str, change: &str) {
    app.events.emit(crate::core::events::GatewayEvent::WorkChanged {
        work: work.into(),
        device: "computer".into(),
        change: change.into(),
    });
}

/// The next notice or withdrawal, or none within half a second.
async fn next_outside(heard: &mut duowave_brain::door::Notices) -> Option<duowave_brain::door::Unasked> {
    tokio::time::timeout(Duration::from_millis(500), heard.next()).await.ok().flatten().map(|outside| outside.what)
}

/// While a talk stands on the computer, a work's question comes as a notice `ask:<work>` that opens the window for
/// its answer; said in full, it waits for the answer there. Without a talk nothing comes; an answer takes it back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_work_s_question_comes_as_a_notice_only_while_a_talk_stands() {
    use duowave_brain::door::{Delivery, News, NoticeWhy, Told, Unasked};
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, _llm) = counted(&app);
    let mut heard = ours.notices();
    let work = app.talk.works.create(crate::talk::works::NewWork {
        kind: crate::talk::layer::APP,
        face: None,
        executor: "workshop".into(),
        target: None,
        title: "Отели".into(),
        brief: "отели в Пхукете".into(),
        origin: crate::talk::Origin { device: "computer".into(), ..crate::talk::Origin::station("computer", true) },
        again: false,
    });
    asking(&app, &work.id, "Брать с завтраком?");
    assert!(next_outside(&mut heard).await.is_none(), "no talk: the question stays in the chat");

    ours.tell(News::new(Told::Talk { device: "computer".into(), on: true }));
    asking(&app, &work.id, "Брать с завтраком?");
    let Some(Unasked::Notice(notice)) = next_outside(&mut heard).await else { panic!("a notice in the talk") };
    assert_eq!(notice.notice, format!("ask:{}", work.id));
    assert_eq!(
        (notice.text.as_str(), notice.why, notice.question.as_deref()),
        ("Брать с завтраком?", NoticeWhy::WorkQuestion, Some("ready"))
    );
    ours.tell(News::new(Told::Delivered {
        notice: Some(notice.notice.clone()),
        outcome: Delivery::Said,
        device: "computer".into(),
        heard: None,
    }));
    assert!(app.talk.asked.open("computer").is_some(), "said in full: it waits for its answer on the computer");

    told(&app, &work.id, "answered");
    assert_eq!(next_outside(&mut heard).await, Some(Unasked::Withdraw { notice: format!("ask:{}", work.id) }));

    ours.tell(News::new(Told::Talk { device: "computer".into(), on: false }));
    asking(&app, &work.id, "А ужин?");
    assert!(!matches!(next_outside(&mut heard).await, Some(Unasked::Notice(_))), "the talk is over: no notice");
}

/// 31.12: the home said «Включаю», every station refused, and nothing more was said. Asked for aloud, the ear that
/// heard it says so, with no talk standing; typed, the chat has the line and nothing sounds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_radio_that_did_not_begin_is_told_by_the_ear_that_was_asked() {
    use crate::skills::media::media_types::MediaItem;
    use crate::skills::media::player::PlayerEvent;
    use duowave_brain::door::{NoticeWhy, Unasked};
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, _llm) = counted(&app);
    let mut heard = ours.notices();
    let refused = |phrase: &Phrase| {
        let asked = crate::talk::thinking::turn_of(phrase).origin;
        let radio = MediaItem {
            id: "jazz".into(),
            title: "Джаз ФМ".into(),
            url: "https://jazz.example/jazz.mp3".into(),
            format: "MP3".into(),
            codec: None,
            r#type: "FmRadio".into(),
            subtitle: None,
            image_url: None,
            duration_ms: None,
        };
        app.skills.player.play_for("kitchen", vec![radio], 0, 0, Some(&asked));
        let play = app.skills.player.current("kitchen").unwrap().1.play_id;
        app.skills.player_watch.heard("kitchen", PlayerEvent::Failed, &play);
        format!("unplayed:{play}")
    };
    let in_russian = |phrase: Phrase| Phrase { lang: Some("ru".into()), ..phrase };

    let spoken = in_russian(phrase("t-1", "Включи радио на колонке", Opened::Button, Context::default()));
    let id = refused(&spoken);
    let Some(Unasked::Notice(notice)) = next_outside(&mut heard).await else { panic!("the ear is given the line") };
    assert_eq!(
        (notice.notice, notice.text.as_str(), notice.why, notice.waited),
        (id, "Радио не заиграло.", NoticeWhy::App, true)
    );
    let typed = Phrase {
        to: To::default(),
        ..phrase("t-2", "Включи радио на колонке", Opened::Text, Context::default())
    };
    refused(&in_russian(typed));
    assert!(next_outside(&mut heard).await.is_none(), "typed: the chat alone");
    let kept = app.outbox.journal(Some(crate::outbox::sources::PLAYER), 10);
    assert_eq!(kept.iter().map(|item| item.text.as_str()).collect::<Vec<_>>(), ["Радио не заиграло."; 2]);
}

/// ScreenWave on the computer (finding 35 of docs/plans/continuous-talk-b9-fixes.md): its question is said with no
/// talk standing, and a work held by the person's mouse says its pause.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_screen_s_question_and_the_mouse_s_pause_are_said_with_no_talk() {
    use duowave_brain::door::Unasked;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    // The pause's line keeps to the quiet hours (from 23:00): the check must not depend on the clock.
    let none = crate::settings::definitions::QuietHours { from: 0, to: 0 };
    app.settings.set(&crate::settings::definitions::QUIET_HOURS, &none, None).unwrap();
    let (ours, _llm) = counted(&app);
    let mut heard = ours.notices();
    let work = app.talk.works.create(crate::talk::works::NewWork {
        kind: crate::talk::works::TOUCH,
        face: None,
        executor: "touch".into(),
        target: None,
        title: "Заметка".into(),
        brief: "заметка с планом на неделю".into(),
        origin: crate::talk::Origin { device: "computer".into(), ..crate::talk::Origin::station("computer", true) },
        again: false,
    });
    asking(&app, &work.id, "Что включить в план?");
    let Some(Unasked::Notice(notice)) = next_outside(&mut heard).await else { panic!("the question is said") };
    assert_eq!(notice.notice, format!("ask:{}", work.id));

    app.talk
        .works
        .update(&work.id, |work| {
            work.question = None;
            // Held from the queue: the test has no screen part to pause.
            work.state = crate::talk::works::WorkState::Queued;
        })
        .expect("the work");
    let held = app.talk.held_by_doer(&work.id, None, crate::talk::acts::ActBy::Mouse).expect("held");
    let line = held.result.expect("its line").line;
    let mut said = None;
    while let Some(outside) = next_outside(&mut heard).await {
        if let Unasked::Notice(notice) = outside {
            said = Some(notice);
        }
    }
    let said = said.expect("the pause is said");
    assert_eq!((said.notice, said.text), (format!("work:{}", work.id), line));
}

/// docs/plans/voiced-results.md, rules 1 and 3: what was asked on a phone is said into its call, in quiet hours too,
/// through the switch of Thinking (it took a phone for a station and dropped every notice for it) and once: the
/// outbox has no copy for a speaker.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_phone_in_a_call_hears_its_result_in_quiet_hours() {
    use duowave_brain::door::Unasked;
    const PHONE: &str = "phone:p1";
    struct Calls;
    impl crate::talk::PhoneEars for Calls {
        fn open(&self, device: &str) -> bool {
            device == PHONE
        }
        fn computer_moved(&self) -> Option<String> {
            None
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let minute = crate::outbox::local_minute(crate::utils::time::now_ms(), crate::talk::chat::home_zone());
    let hours = crate::settings::definitions::QuietHours { from: minute, to: (minute + 120) % (24 * 60) };
    app.settings.set(&crate::settings::definitions::QUIET_HOURS, &hours, None).unwrap();
    app.talk.set_phones(Arc::new(Calls));
    let parts: crate::talk::Parts = crate::platform::http::Provides::provide(app.as_ref());
    let people = crate::links::thinking::people(&app.access);
    let talk = TalkThinking::on(parts, app.personas.clone(), people, PHONE);
    let door = crate::links::thinking::door(&app, Arc::new(talk));
    let mut heard = door.notices();
    let ready = |title: &str| {
        let work = app.talk.works.create(crate::talk::works::NewWork {
            kind: crate::talk::layer::APP,
            face: None,
            executor: "workshop".into(),
            target: None,
            title: title.into(),
            brief: title.into(),
            // A phone's ear names what it was called by, as the computer's does.
            origin: crate::talk::Origin { name: Some("app".into()), ..crate::talk::Origin::station(PHONE, true) },
            again: false,
        });
        app.talk
            .works
            .update(&work.id, |work| {
                work.state = crate::talk::works::WorkState::Done;
                work.result = Some(crate::talk::works::WorkResult {
                    line: format!("{title}: готово."),
                    ..Default::default()
                });
            })
            .expect("the work");
        told(&app, &work.id, "ready");
        work.id
    };

    let work = ready("Рецепт борща");
    // The end of a work takes its question back first: only what is to be said counts here.
    let mut said = Vec::new();
    while let Some(outside) = next_outside(&mut heard).await {
        if let Unasked::Notice(notice) = outside {
            said.push(notice);
        }
    }
    assert_eq!(said.len(), 1, "said into the call, once: {said:?}");
    let notice = said.remove(0);
    assert_eq!((notice.notice, notice.text.as_str()), (format!("work:{work}"), "Рецепт борща: готово."));
    assert!(notice.waited, "at night too");
}

// ── «Чутьё»'s `act` before the face (docs/plans/continuous-talk-b.md, Б4–Б5; continuous-talk-b9.md, step 2) ─────────

/// A work begun by the computer's ear, going now.
fn acting_work(app: &Arc<App>, title: &str) -> crate::talk::works::Work {
    let work = app.talk.works.create(crate::talk::works::NewWork {
        kind: crate::talk::layer::APP,
        face: None,
        executor: "workshop".into(),
        target: None,
        title: title.into(),
        brief: title.to_lowercase(),
        origin: crate::talk::Origin { device: "computer".into(), ..crate::talk::Origin::station("computer", true) },
        again: false,
    });
    app.talk.works.update(&work.id, |work| work.state = crate::talk::works::WorkState::Working).expect("the work")
}

/// The active row of `act` about a turn, as this gateway's journal keeps it.
fn act_row(app: &App, about: &str) -> Option<duowave_brain::sense::journal::Row> {
    let journal = app.talk.sense().journal()?.clone();
    journal
        .rows(duowave_brain::sense::Kind::Act, 500)
        .into_iter()
        .find(|row| row.about.as_deref() == Some(about) && !row.shadow)
}

/// With one work acting on the computer, «ну как там?» and «ээ, стоп» are done by the layer with no model: the work's
/// line, its stop — a work that cannot be held ends (rule 2 of Б9). A sound with no words is let go. The rows say
/// what was done; each act is one `work.acted`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_one_work_acting_a_status_and_a_stop_are_done_with_no_model() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, llm) = counted(&app);
    let work = acting_work(&app, "Отели");
    let label = app.talk.label_of("computer", &work);

    let status = talk(&*ours, phrase("aim-status", "ну как там?", Opened::Button, Context::default())).await;
    holds_the_contract("aim-status", &status);
    assert!(shape(&status).iter().any(|event| event.starts_with("say ")), "{status:?}");
    assert_eq!(act_row(&app, "aim-status").and_then(|row| row.acted), Some(format!("status:{label}")));

    let empty = talk(&*ours, phrase("aim-empty", "Э-э…", Opened::Button, Context::default())).await;
    assert_eq!(shape(&empty), ["end Dropped None "], "let go: nothing said");

    let stop = talk(&*ours, phrase("aim-stop", "ээ, стоп", Opened::Button, Context::default())).await;
    holds_the_contract("aim-stop", &stop);
    assert_eq!(app.talk.works.get(&work.id).unwrap().state, crate::talk::works::WorkState::Stopped);
    assert_eq!(act_row(&app, "aim-stop").and_then(|row| row.acted), Some(format!("cancel:{label}")));
    assert!(llm.requests.lock().unwrap().is_empty(), "no model was asked");
    // Each is a request of the journal, answered (Б9, step 5): the chat keeps the words and the line said.
    let journaled = app.requests.recent_views(20);
    for said in ["ну как там?", "ээ, стоп"] {
        let view = journaled.iter().find(|view| view.text.as_deref() == Some(said)).expect(said);
        assert_eq!(view.status, crate::core::requests::RequestStatus::Answered, "{said}");
        assert!(view.answer.as_deref().is_some_and(|answer| !answer.is_empty()), "{said}: {view:?}");
    }
    assert!(!journaled.iter().any(|view| view.text.as_deref() == Some("Э-э…")), "a sound let go is no request");
    crate::course::flush(&app.db);
    let acted: i64 = app
        .db
        .with(|conn| {
            conn.query_row("SELECT COUNT(*) FROM course_events WHERE kind = 'work.acted'", [], |row| row.get(0))
        })
        .unwrap();
    assert_eq!(acted, 2, "a status and a stop: two `work.acted`");
}

/// In a talk, a stop said to a work takes a second look (Б9, «Along the way»): words said within `SECOND_LOOK_MS`
/// stop its turn and the work goes on (the ear reads the phrase again with them); with no more words, it acts.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn in_a_talk_a_stop_takes_a_second_look_before_it_acts() {
    use duowave_brain::door::{News, StopWhy, Told, WaitWhy};
    let look = Duration::from_millis(crate::thinking::aim::SECOND_LOOK_MS);
    let looked =
        |events: &[Event]| events.iter().any(|event| matches!(event.what, What::Wait { why: WaitWhy::Look, .. }));
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, llm) = counted(&app);
    let work = acting_work(&app, "Отели");
    app.talk.talk_stands("computer", true);

    let events = ours.phrase(phrase("look-1", "стоп", Opened::Button, Context::default()));
    tokio::time::sleep(look / 4).await;
    ours.tell(News::new(Told::Stop { turn: "look-1".into(), why: StopWhy::Over, heard: None }));
    let ended = tokio::time::timeout(Duration::from_secs(5), events.collect::<Vec<_>>()).await.expect("it ends");
    holds_the_contract("look-1", &ended);
    assert!(looked(&ended), "it looked: {ended:?}");
    assert!(ended.iter().all(|event| !matches!(event.what, What::Say { .. })), "nothing said: {ended:?}");
    tokio::time::sleep(look).await;
    assert!(app.talk.works.get(&work.id).unwrap().going(), "more words came: the work goes on");

    let stop = talk(&*ours, phrase("look-2", "стоп", Opened::Button, Context::default())).await;
    holds_the_contract("look-2", &stop);
    assert!(looked(&stop), "{stop:?}");
    let state = app.talk.works.get(&work.id).unwrap().state;
    assert!(!state.going(), "no more words: the stop acts: {state:?} {:?}", shape(&stop));
    assert!(llm.requests.lock().unwrap().is_empty(), "no model was asked");
}

/// «Стоп… стоп»: the ear stops the look of the first and sends both as one phrase over it (Б1). The stopped turn said
/// nothing, so no answer was cut: the bare «стоп стоп» is no reply over a cut answer to let go, but a stop of the work.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_said_into_a_second_look_is_read_with_it() {
    use duowave_brain::door::{News, Played, StopWhy, Told};
    let look = Duration::from_millis(crate::thinking::aim::SECOND_LOOK_MS);
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, llm) = counted(&app);
    let work = acting_work(&app, "Отели");
    app.talk.talk_stands("computer", true);

    let events = ours.phrase(phrase("joined-1", "стоп", Opened::Button, Context::default()));
    tokio::time::sleep(look / 4).await;
    let heard = Some(Played { chars: Some(0), ms: None });
    ours.tell(News::new(Told::Stop { turn: "joined-1".into(), why: StopWhy::Over, heard }));
    tokio::time::timeout(Duration::from_secs(5), events.collect::<Vec<_>>()).await.expect("it ends");

    let over = Context { over: Some("joined-1".into()), ..Context::default() };
    let joined = talk(&*ours, phrase("joined-2", "стоп стоп", Opened::Button, over)).await;
    holds_the_contract("joined-2", &joined);
    let state = app.talk.works.get(&work.id).unwrap().state;
    assert!(!state.going(), "the joined stop acts: {state:?} {:?}", shape(&joined));
    assert!(llm.requests.lock().unwrap().is_empty(), "no model was asked");
}

/// The desktop app starts its gateway again inside itself (after the first password, on a new port): the one started
/// after another asks its own «Чутьё» and writes to its own journal. Asked of the one before, a decision model was not
/// known there, then had no key (the owner's check of 25.12).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gateway_started_after_another_asks_its_own_sense() {
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let [before, after] = [app(dirs[0].path(), "echo"), app(dirs[1].path(), "echo")];
    for (app, other, turn) in [(&after, &before, "started-again"), (&before, &after, "started-before")] {
        let (ours, _) = counted(app);
        acting_work(app, "Отели");
        talk(&*ours, phrase(turn, "ну как там?", Opened::Button, Context::default())).await;
        assert!(act_row(app, turn).is_some(), "{turn}: the row stands in its own journal");
        assert!(act_row(other, turn).is_none(), "{turn}: and not in the other's");
    }
}

/// With two works acting the words pick none: the face gets «стоп» and answers it; the row says the face did it with
/// no work tool (`home`). A typed phrase is asked the same (Б9, step 2).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_two_works_acting_the_face_gets_the_phrase() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let (ours, llm) = counted(&app);
    acting_work(&app, "Отели");
    acting_work(&app, "Билеты");
    let events = talk(&*ours, phrase("aim-two", "стоп", Opened::Button, Context::default())).await;
    holds_the_contract("aim-two", &events);
    assert_eq!(llm.requests.lock().unwrap().len(), 1, "the face answered");
    let row = act_row(&app, "aim-two").expect("the row");
    assert_eq!((row.pick, row.acted.as_deref()), (None, Some("home")));
    talk(&*ours, phrase("aim-typed", "стоп", Opened::Text, Context::default())).await;
    let typed = act_row(&app, "aim-typed").expect("typed: asked too");
    assert_eq!((typed.pick, typed.acted.as_deref()), (None, Some("home")));
}

/// What the face did with a phrase `act` passed it is written by its work tools (Б5): the first tool's, with the work
/// it named; and a work that got the words and is stopped or held soon after marks the phrase `stopped_soon`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_face_s_work_tools_write_what_was_done_with_a_passed_phrase() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let hotels = acting_work(&app, "Отели");
    acting_work(&app, "Билеты");
    let label = app.talk.label_of("computer", &hotels);
    let origin = crate::talk::Origin { device: "computer".into(), ..crate::talk::Origin::station("computer", true) };
    let sense = app.talk.sense();
    let passed = |about: &str, text: &str| {
        let mut question = duowave_brain::sense::Question::new(duowave_brain::sense::Kind::Act, text);
        question.about = Some(about.to_string());
        question.lang = Some("ru".into());
        let journal = sense.journal().expect("the journal").clone();
        journal.write(&question, "ru", &duowave_brain::sense::Answer::default(), false, None);
        app.talk.aim_passed("computer", about);
    };

    passed("aim-add", "и только с бассейном");
    let _ = app.talk.add(origin.clone(), "и только с бассейном", Some(&label), false).await;
    let _ = app.talk.act(&origin, "status", Some(&label)).await;
    app.talk.aim_done("computer", "aim-add");
    assert_eq!(act_row(&app, "aim-add").and_then(|row| row.acted), Some(format!("add:{label}")), "the first tool's");

    // The face's stop is a hold (Б9); a work that cannot be held ends.
    passed("aim-stop", "отели больше не надо");
    app.talk.act(&origin, "pause", Some(&label)).await.expect("stopped");
    app.talk.aim_done("computer", "aim-stop");
    assert_eq!(act_row(&app, "aim-stop").and_then(|row| row.acted), Some(format!("pause:{label}")));
    assert_eq!(act_row(&app, "aim-add").and_then(|row| row.outcome).as_deref(), Some("stopped_soon"));

    // Two phrases typed side by side: what was done with each goes to its own row, whichever was passed last.
    let typed = |turn: &str| crate::talk::Origin {
        turn: Some(turn.into()),
        ..crate::talk::Origin::computer(crate::talk::Activator::Text)
    };
    let (first, second) = (typed("aim-first"), typed("aim-second"));
    passed("aim-first", "и с завтраком");
    passed("aim-second", "как там билеты");
    app.talk.aim_passed(first.lane(), "aim-first");
    app.talk.aim_passed(second.lane(), "aim-second");
    let _ = app.talk.act(&first, "status", Some(&label)).await;
    app.talk.aim_done(first.lane(), "aim-first");
    app.talk.aim_done(second.lane(), "aim-second");
    assert_eq!(act_row(&app, "aim-first").and_then(|row| row.acted), Some(format!("status:{label}")));
    assert_eq!(act_row(&app, "aim-second").and_then(|row| row.acted).as_deref(), Some("home"));

    // Sent away by «Сам или агенту» beside it: the row says where the words went, not that the face kept them,
    // whichever of the two was first.
    use crate::talk::address::Pick;
    let (new, more) = (typed("aim-new"), typed("aim-more"));
    passed("aim-new", "найди билеты в Прагу");
    app.talk.aim_passed(new.lane(), "aim-new");
    app.talk.picked(&new, "найди билеты в Прагу", Pick::new_task("sense", Some(0.95)));
    passed("aim-more", "и с завтраком");
    app.talk.picked(&more, "и с завтраком", Pick::work("sense", &hotels.id).why("continues"));
    app.talk.aim_passed(more.lane(), "aim-more");
    app.talk.aim_done(new.lane(), "aim-new");
    app.talk.aim_done(more.lane(), "aim-more");
    assert_eq!(act_row(&app, "aim-new").and_then(|row| row.acted).as_deref(), Some("new"));
    assert_eq!(act_row(&app, "aim-more").and_then(|row| row.acted), Some(format!("add:{label}")));
}

// ── One reading at the door (docs/plans/sense-decision-models.md, stage Б) ───────────────────────────────────────────

/// A decision server's answer, sure that the face answers and that the phrase is no act on the works.
fn sure_of_the_face() -> (u16, serde_json::Value) {
    use serde_json::json;
    let sure = |pick: &str, others: &[&str]| {
        let mut numbers = serde_json::Map::new();
        numbers.insert(pick.to_string(), json!(0.97));
        for other in others {
            numbers.insert(other.to_string(), json!(0.01));
        }
        json!({ "type": "choice", "choice": pick, "probabilities": numbers })
    };
    let answers = json!({
        "who": sure("self", &["think", "agent"]),
        "to": sure("new", &[]),
        "act": sure("home", &["status", "pause", "cancel"]),
        "work": sure("none", &[]),
        "groups": sure("none", &["web"]),
    });
    (200, json!({ "model": "jev-test", "answers": answers, "usage": { "input_tokens": 1100, "output_tokens": 6 } }))
}

/// A decision model `jev-test` of a provider added as the panel adds one, at `url`. Its checks passed, alone and in a
/// reading, in the home's language: put here in place of running them. Gives the provider and that language.
fn decision_model_checked(app: &Arc<App>, url: &str) -> (String, String) {
    use duowave_brain::dialog::brain::ProviderInput;
    use duowave_brain::dialog::sense_models::{home_lang, Checked, SenseModels, Small, CHECK_TIMES, SENSE_MODELS};
    use duowave_brain::sense::Kind as Asked;
    use serde_json::json;
    let added = ProviderInput::from_value(json!({ "preset": "custom-openai", "baseUrl": url }));
    let provider = app.brain.add(&added, None).expect("the provider").id;
    app.brain.set_decision_models(&provider, &["jev-test".to_string()], None).expect("its decision model");
    let lang = home_lang();
    let check = Checked {
        provider: provider.clone(),
        model: "jev-test".into(),
        lang: lang.clone(),
        right: 54,
        total: 54,
        passed: true,
        bar: Some(0.85),
        ms_median: Some(250),
        ms_p95: Some(300),
        times: Some(CHECK_TIMES),
        ..Checked::default()
    };
    let kinds = [Asked::Agent, Asked::Screen, Asked::Act];
    let small = Small {
        provider: provider.clone(),
        model: "jev-test".into(),
        decides: true,
        check: Some(check.clone()),
        act_check: Some(check.clone()),
        screen_check: Some(check.clone()),
        reading: kinds.iter().map(|kind| (kind.as_str().to_string(), check.clone())).collect(),
        ..Small::default()
    };
    app.settings.set(&SENSE_MODELS, &SenseModels { small: Some(small), ..SenseModels::default() }, None).unwrap();
    (provider, lang)
}

/// What reached a decision server about one phrase, as JSON. A gateway asks its own «Чутьё», but the ears ask the one
/// set last in the process, so a question of another test's phrase may come to this server meanwhile: not counted.
fn sent_to(stub: &duowave_brain::dialog::llm::decisions::tests::Stub, phrase: &str) -> Vec<serde_json::Value> {
    let asked = stub.asked.lock().unwrap();
    let bodies = asked.iter().filter_map(|(_, body, _)| serde_json::from_str::<serde_json::Value>(body).ok());
    bodies.filter(|body| body["state"]["phrase"] == serde_json::json!(phrase)).collect()
}

/// A phrase through the computer's door while a work goes, with a decision model whose checks passed: the questions
/// its turn will ask «Чутьё» — «сам или агенту», the act on the works — are planned at the door and reach the model
/// as one request, with what a reading asks beside them; the phrase's turn asks each as it was planned, and «сам или
/// агенту» is answered from the reading. With no decision model nothing is planned.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_phrase_at_the_door_is_read_by_the_decision_model_in_one_request() {
    use duowave_brain::dialog::llm::decisions::tests::stub;
    use duowave_brain::dialog::sense_models::home_lang;
    use duowave_brain::sense::Kind as Asked;
    use serde_json::{json, Value};
    let (stub, url) = stub().await;
    *stub.answer.lock().unwrap() = sure_of_the_face();
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    let door = crate::links::thinking::door(&app, talk_of(&app));
    acting_work(&app, "Отели");

    // No decision model: nothing is planned, and nothing asked of one.
    let events = talk(&*door, phrase("read-0", "Что нового в мире?", Opened::Button, Context::default())).await;
    holds_the_contract("read-0", &events);
    assert!(app.talk.readings().of_turn("read-0").is_none());

    let (provider, lang) = decision_model_checked(&app, &url);

    let events = talk(&*door, phrase("read-1", "Что нового в мире?", Opened::Button, Context::default())).await;
    holds_the_contract("read-1", &events);
    // Planned at the door: «сам или агенту» and the act on the works, as their parts ask them.
    let reading = app.talk.readings().of_turn("read-1").expect("a reading was planned for the phrase");
    let planned: Vec<Asked> = reading.planned.questions.iter().map(|question| question.kind).collect();
    assert_eq!(planned, [Asked::Agent, Asked::Act]);
    assert!(reading.planned.questions.iter().all(|question| question.device.as_deref() == Some("computer")));
    assert!(reading.asked(), "somebody asked: the request went");

    // What reached the decision model: readings, by the place they name.
    let sent: Vec<Value> = sent_to(&stub, "Что нового в мире?");
    let readings: Vec<&Value> = sent.iter().filter(|body| body["state"].get("place").is_some()).collect();
    assert_eq!(readings.len(), 1, "one reading for the phrase: {sent:?}");
    let one = readings[0];
    assert_eq!(one["model"], json!("jev-test"));
    assert_eq!(one["state"]["phrase"], json!("Что нового в мире?"));
    assert_eq!(one["state"]["place"], json!("the home's chat"));
    for key in ["language", "context", "said", "moment"] {
        assert!(one["state"].get(key).is_some(), "the state has `{key}`: {one}");
    }
    for id in ["who", "act", "work", "groups"] {
        assert!(one["questions"].get(id).is_some(), "the reading asks `{id}`: {one}");
    }
    assert!(one["questions"].get("screen").is_none(), "no part takes the screen's phrases here");
    assert!(one["state"]["moment"].as_str().is_some_and(|moment| moment.contains("«Отели»")), "{one}");

    // While the home's language is the one of the checks, the kinds are taken from the reading: nothing else is
    // asked of the model, and «сам или агенту» is answered by it under the reading's name. (The language is the
    // process's own, and another test may change it meanwhile: then the reading is asked beside, as before its check.)
    if home_lang() == lang {
        assert_eq!(sent.len(), 1, "the model was asked once for the phrase: {sent:?}");
        let rows = duowave_brain::sense::journal::Journal::new(app.db.clone(), 100).rows(Asked::Agent, 20);
        let named = format!("{provider}/jev-test+reading");
        let row = rows.iter().find(|row| row.model.as_deref() == Some(named.as_str())).expect("the reading's answer");
        assert_eq!((row.pick.as_deref(), row.by.as_deref(), row.shadow), (Some("self"), Some("small"), false));
    }
}

/// A phrase typed in the panel's chat passes no switch: it is planned where it enters our Thinking, so its questions
/// reach the decision model in one request as a said phrase's do.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_phrase_typed_in_the_chat_is_read_in_one_request_as_a_said_one() {
    use duowave_brain::dialog::llm::decisions::tests::stub;
    use duowave_brain::dialog::sense_models::home_lang;
    use serde_json::{json, Value};
    let (stub, url) = stub().await;
    *stub.answer.lock().unwrap() = sure_of_the_face();
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), "echo");
    acting_work(&app, "Отели");
    let (_, lang) = decision_model_checked(&app, &url);
    let principal = app.access.household.speaker(None);
    let typed = crate::talk::Turn {
        text: "Который час?".into(),
        origin: crate::talk::Origin::computer(crate::talk::Activator::Text),
        heard: None,
        voice: false,
        screen: true,
        fresh: false,
        named: false,
        tools: crate::skills::tools::ToolsKind::Conversation,
        files: Vec::new(),
    };
    let mut said = crate::thinking::panel::talk(&app.thinking, &principal, &typed);
    let mut seen = Vec::new();
    while let Some(event) = said.events.recv().await {
        seen.push(event);
    }
    assert!(matches!(seen.last(), Some(crate::talk::TalkEvent::Done { .. })), "{seen:?}");

    let sent: Vec<Value> = sent_to(&stub, "Который час?");
    let readings: Vec<&Value> = sent.iter().filter(|body| body["state"].get("place").is_some()).collect();
    assert_eq!(readings.len(), 1, "one reading for the typed phrase: {sent:?}");
    assert_eq!(readings[0]["state"]["said"], json!("typed in the chat"));
    let one = readings[0];
    assert_eq!(one["state"]["phrase"], json!("Который час?"));
    for id in ["who", "act", "work", "groups"] {
        assert!(one["questions"].get(id).is_some(), "the reading asks `{id}`: {one}");
    }
    // While the home's language is the one of the checks, nothing else is asked of the model (see the test above).
    if home_lang() == lang {
        assert_eq!(sent.len(), 1, "the model was asked once for the typed phrase: {sent:?}");
    }
}
