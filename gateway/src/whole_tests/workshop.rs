//! The tests of `plugins/workshop/mod.rs` that need the whole gateway (`App`): its crate does not have it, the program
//! does.

use std::path::PathBuf;

use crate::plugins::workshop::*;

#[test]
fn keeps_a_drafts_files_to_plain_paths_and_nothing_a_browser_runs_in_its_assets() {
    assert_eq!(draft_path("backend.js").unwrap(), PathBuf::from("backend.js"));
    assert_eq!(draft_path("./manifest.json").unwrap(), PathBuf::from("manifest.json"));
    assert_eq!(draft_path("assets/stations.json").unwrap(), PathBuf::from("assets/stations.json"));
    for bad in
        ["../x", "assets/../../etc", "assets/.hidden", "other.js", "lib/a.js", "assets/page.html", "assets/a.svg", ""]
    {
        assert!(draft_path(bad).is_err(), "{bad}");
    }
}

fn env(dir: &std::path::Path) -> crate::config::Env {
    let text = |sub: &str| dir.join(sub).to_string_lossy().into_owned();
    crate::config::Env::from_pairs([
        ("STATE_DIR", text("state")),
        ("DIALOG_PROVIDER", "echo".into()),
        ("PACKAGES_DIR", text("packages")),
        ("DATA_DIR", text("data")),
        ("VOICE_LAB_DIR", text("voice-lab")),
        ("TTS_MODELS_DIR", text("voices")),
    ])
}

/// The check after a run keeps its verdict only on the card it began with: a new run begun on the draft, or the
/// draft parked or stopped while it went, decides instead — on 19.11 the old run's «готово» was written over the
/// new run's «работает», and the new run's work never ended. A card that says «работает» with no run going stops
/// on «Остановить», and the agent is no longer «at» the draft.
#[tokio::test]
async fn the_check_after_a_run_keeps_its_verdict_only_on_the_card_it_began_with() {
    let dir = tempfile::tempdir().unwrap();
    let app = crate::app::App::build(crate::config::Config::for_tests(&env(dir.path()))).unwrap();
    let workshop = app.workshop.clone();
    workshop.create("widget-1", Some("widget"), Some("Часы"), None).unwrap();
    let card = DraftMeta {
        by: activity::By::Panel,
        who: None,
        asked: "сделай виджет: часы".into(),
        kind: Face::Widget,
        stage: Stage::Working,
        updated: 0,
        note: None,
        kept: true,
        work: None,
        unchanged: false,
        overthought: false,
        ..DraftMeta::known(None, None, 0)
    };
    workshop.keep_card("widget-1", card, Some("made")).unwrap();
    let at_end = workshop.kept_card("widget-1").unwrap();
    // A new run began while the last one was checked: its card is kept anew.
    std::thread::sleep(std::time::Duration::from_millis(3));
    workshop.keep_card("widget-1", DraftMeta { asked: "доделай".into(), ..at_end.clone() }, Some("made")).unwrap();
    workshop.checked_after_run("widget-1", at_end, false, true).await;
    let kept = workshop.kept_card("widget-1").unwrap();
    assert_eq!((kept.stage, kept.asked.as_str()), (Stage::Working, "доделай"), "the new run's card stands");

    // Nothing came after it: the check decides.
    workshop.checked_after_run("widget-1", kept, false, true).await;
    assert!(matches!(workshop.card("widget-1").stage, Stage::Ready | Stage::Unfinished));

    // «работает» with no run going: «Остановить» stops it.
    let working = DraftMeta { stage: Stage::Working, ..workshop.card("widget-1") };
    workshop.keep_card("widget-1", working, None).unwrap();
    assert!(workshop.working("widget-1"), "the card says the agent works");
    assert!(workshop.stop("widget-1"));
    assert_eq!(workshop.card("widget-1").stage, Stage::Stopped);
    assert!(!workshop.working("widget-1"));
    assert!(!workshop.stop("widget-1"), "nothing goes on now");
}

/// 27.11, a widget on GLM 5.3: the model's thinking took its whole answer four times running and the run ended with
/// nothing written. A run its limits cut is «не доделано», never «ничего не поменялось» (the card said the agent
/// finished without touching the draft); the mark of the thinking goes on the card. A run that ended on its own and
/// wrote nothing stays «ничего не поменялось».
#[tokio::test]
async fn a_run_its_limits_cut_is_unfinished_not_unchanged_and_says_the_thinking_took_it() {
    let dir = tempfile::tempdir().unwrap();
    let app = crate::app::App::build(crate::config::Config::for_tests(&env(dir.path()))).unwrap();
    let workshop = app.workshop.clone();
    workshop.create("widget-2", Some("widget"), Some("Цитата дня"), None).unwrap();
    let working = DraftMeta {
        by: activity::By::Panel,
        who: None,
        asked: "с цитатой дня".into(),
        kind: Face::Widget,
        stage: Stage::Working,
        updated: 0,
        note: None,
        kept: true,
        work: None,
        unchanged: false,
        overthought: true,
        ..DraftMeta::known(None, None, 0)
    };
    workshop.keep_card("widget-2", working.clone(), Some("made")).unwrap();
    let card = workshop.kept_card("widget-2").unwrap();
    workshop.checked_after_run("widget-2", card, true, false).await;
    let cut = workshop.card("widget-2");
    assert_eq!(cut.stage, Stage::Unfinished);
    assert!(!cut.unchanged, "cut by its limits: «не доделано», not «ничего не поменялось»");
    assert!(cut.overthought, "the thinking took it");

    // Ended on its own, nothing written: «ничего не поменялось».
    std::thread::sleep(std::time::Duration::from_millis(3));
    workshop.keep_card("widget-2", DraftMeta { overthought: false, ..working }, Some("made")).unwrap();
    let card = workshop.kept_card("widget-2").unwrap();
    workshop.checked_after_run("widget-2", card, false, false).await;
    let unchanged = workshop.card("widget-2");
    assert_eq!(unchanged.stage, Stage::Unfinished);
    assert!(unchanged.unchanged && !unchanged.overthought);
}

/// The full mode (docs/plans/widgets-apps.md, «Updates»): a build's ready version of an app made at home goes on the
/// desk at once when it asks for nothing new; the careful mode (the default) leaves it in «Примерка». The version
/// before stays to go back to, and the update is in the event log (`app.update`) with its builder and work.
#[tokio::test]
async fn the_full_mode_puts_a_builds_new_version_on_the_desk_at_once_and_notes_it() {
    use crate::dispatch::policy::{Mode, DISPATCH_MODE};
    let dir = tempfile::tempdir().unwrap();
    let app = crate::app::App::build(crate::config::Config::for_tests(&env(dir.path()))).unwrap();
    let workshop = app.workshop.clone();
    workshop.create("notes", Some("plugin"), Some("Заметки"), None).unwrap();
    let v1 = workshop.install("notes", true, &serde_json::Map::new(), None).await.unwrap().version.unwrap();
    let build = |text: &str| {
        workshop.write("notes", "README.md", text).unwrap();
        let card = DraftMeta {
            stage: Stage::Working,
            work: Some("w-41".into()),
            builder: Some("codex".into()),
            asked: "добавь список".into(),
            ..workshop.card("notes")
        };
        workshop.keep_card("notes", card, None).unwrap();
        workshop.kept_card("notes").unwrap()
    };

    // Careful: «Примерка» and «да».
    let card = build("вторая\n");
    workshop.checked_after_run("notes", card, false, true).await;
    assert_eq!(workshop.card("notes").stage, Stage::Ready);
    assert_eq!(app.plugins.installed("notes").unwrap().version(), v1);

    // Full: on the desk at once.
    let modes = std::collections::BTreeMap::from([("workshop".to_string(), Mode::Full)]);
    app.settings.set(&DISPATCH_MODE, &modes, None).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    let card = build("третья\n");
    workshop.checked_after_run("notes", card, false, true).await;
    assert_eq!(workshop.card("notes").stage, Stage::Installed);
    let v2 = app.plugins.installed("notes").unwrap().version();
    assert_ne!(v1, v2);
    // The app's executor heard the card: it told the end as done, once.
    assert!(!workshop.take_updated_at_once("notes"));
    let view = app.plugins.view_one("notes").await.unwrap();
    assert!(view.versions.iter().any(|kept| kept.version == v1), "the version before stays to go back to");

    let filter = crate::course::Filter {
        kinds: vec![crate::course::kinds::APP_UPDATE.into()],
        ..crate::course::Filter::default()
    };
    let updates = crate::course::read(&app.db, &filter).unwrap();
    let last = &updates.last().unwrap().event;
    let data = last.data.clone().unwrap();
    assert_eq!(
        (data["from"].as_str(), data["to"].as_str(), data["by"].as_str()),
        (Some(v1.as_str()), Some(v2.as_str()), Some("builder"))
    );
    assert_eq!((last.system.as_deref(), last.work.as_deref()), (Some("codex"), Some("w-41")));
    assert!(updates[0].event.data.clone().unwrap()["from"].is_null(), "the first install has no version before");
}

/// A build by a builder outside the Workshop (docs/plans/widgets-apps.md, §10): the draft and its card are written
/// as the Workshop's own run writes them, the builder gets the draft's folder, the bench and its own key, which works
/// on this draft only and is revoked at the end; a ready run is checked as the Workshop's own. A builder that does not
/// begin fails the build in its words and is not ready for a while.
#[tokio::test]
async fn a_builder_outside_the_workshop_builds_in_the_draft_with_its_own_key() {
    use crate::talk::system::{
        About, Can, Outcome, Refusal, Seen, Start, SystemEvent, SystemListener, SystemReady, SystemState, WorkSystem,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Fake {
        refuse: bool,
        started: Mutex<Vec<Start>>,
        listeners: Mutex<Vec<SystemListener>>,
    }

    #[async_trait::async_trait]
    impl WorkSystem for Fake {
        fn id(&self) -> String {
            "codex".into()
        }
        fn about(&self) -> About {
            About { id: "codex".into(), title: "Codex".into(), plug: "command".into(), ..About::default() }
        }
        async fn ready(&self) -> SystemReady {
            SystemReady::yes()
        }
        fn can(&self) -> Can {
            Can { start: true, stop: true, build: true, ..Can::default() }
        }
        async fn start(&self, start: Start) -> Result<Seen, Refusal> {
            if self.refuse {
                return Err(Refusal::because("нет ключа"));
            }
            self.started.lock().unwrap().push(start);
            Ok(Seen {
                id: "bench-1".into(),
                title: "Курс".into(),
                place: None,
                state: SystemState::Working,
                line: None,
                at: None,
                outside: false,
            })
        }
        fn listen(&self, events: SystemListener) {
            self.listeners.lock().unwrap().push(events);
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let app = crate::app::App::build(crate::config::Config::for_tests(&env(dir.path()))).unwrap();
    let workshop = app.workshop.clone();
    workshop.set_bench_url("http://127.0.0.1:9/mcp/workshop".into());
    let executor = crate::plugins::workshop::talk_work::WorkshopExecutor::new(workshop.clone());
    let systems = crate::talk::systems::Systems::new();
    let fake = Arc::new(Fake::default());
    systems.add(fake.clone());
    executor.set_systems(&systems);
    executor.set_keys(app.access.keys.clone());
    let now = crate::talk::executor::Executor::builders(executor.as_ref());
    assert_eq!(now.list.iter().map(|builder| builder.id.as_str()).collect::<Vec<_>>(), ["codex"]);

    let new_work = |title: &str| {
        let work = app.talk.works.create(crate::talk::works::NewWork {
            kind: crate::talk::works::APP,
            face: Some(crate::talk::works::Face::Widget),
            executor: crate::talk::works::WORKSHOP.into(),
            target: None,
            title: title.into(),
            brief: "сделай курс доллара".into(),
            origin: crate::talk::origin::Origin::computer(crate::talk::origin::Activator::Text),
            again: false,
        });
        app.talk.works.update(&work.id, |work| work.system = Some("codex".into())).unwrap()
    };
    let work = new_work("Курс");
    let started = crate::talk::executor::Executor::start(executor.as_ref(), &work).unwrap();
    let draft = started.target.clone();
    let card = workshop.card(&draft);
    assert_eq!(
        (card.stage, card.builder.as_deref(), card.work.as_deref()),
        (Stage::Working, Some("codex"), Some(work.id.as_str()))
    );
    for _ in 0..100 {
        if !fake.started.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let start = fake.started.lock().unwrap()[0].clone();
    let folder = workshop.dir().join(&draft);
    assert_eq!(start.place.as_deref(), Some(folder.to_string_lossy().as_ref()), "a folder builder works in the draft");
    assert!(start.task.contains("You cannot install") && start.task.contains("сделай курс доллара"), "{}", start.task);
    let bench = start.bench.clone().expect("the bench");
    assert_eq!(bench.url, "http://127.0.0.1:9/mcp/workshop");
    let key = app.access.keys.verify(&bench.bearer).expect("the build's key works");
    assert_eq!(workshop.build_of_key(&key.id).as_deref(), Some(draft.as_str()), "on this draft only");
    assert_eq!(
        crate::talk::executor::Executor::running(executor.as_ref(), &app.talk.works.get(&work.id).unwrap()),
        Some(true)
    );

    // A step, then the end: the key goes, the draft is checked as the Workshop's own run's.
    std::fs::write(folder.join("README.md"), "курс\n").unwrap();
    let listeners = fake.listeners.lock().unwrap().clone();
    for listener in &listeners {
        listener("codex", SystemEvent::Step { work: "bench-1".into(), line: "Пишу backend.js".into() });
    }
    let work_now = app.talk.works.get(&work.id).unwrap();
    assert_eq!(
        crate::talk::executor::Executor::details(executor.as_ref(), &work_now).as_deref(),
        Some("Пишу backend.js")
    );
    for listener in &listeners {
        listener(
            "codex",
            SystemEvent::Ended {
                work: "bench-1".into(),
                state: SystemState::Ready,
                outcome: Outcome { summary: Some("Сделал курс.".into()), ..Outcome::default() },
            },
        );
    }
    for _ in 0..200 {
        if workshop.card(&draft).stage != Stage::Working {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let card = workshop.card(&draft);
    assert!(matches!(card.stage, Stage::Ready | Stage::Unfinished), "{:?}", card.stage);
    assert_eq!(card.note.as_deref(), Some("Сделал курс."));
    assert!(app.access.keys.verify(&bench.bearer).is_none(), "the key is revoked");
    assert!(workshop.build_of_key(&key.id).is_none());

    // A builder that does not begin.
    let refusing = Arc::new(Fake { refuse: true, ..Fake::default() });
    systems.add(refusing);
    let work = new_work("Погода");
    let draft = crate::talk::executor::Executor::start(executor.as_ref(), &work).unwrap().target;
    for _ in 0..100 {
        if workshop.card(&draft).stage == Stage::Failed {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let card = workshop.card(&draft);
    assert_eq!((card.stage, card.note.as_deref()), (Stage::Failed, Some("Codex не начал: нет ключа")));
    let codex = crate::talk::executor::Executor::builders(executor.as_ref()).get("codex").cloned().unwrap();
    assert_eq!((codex.ready, codex.why.as_deref()), (false, Some("нет ключа")));
}

/// «Приложения» at night: an app made at home with errors in its journal since the last night is offered a fix, once a
/// week at most; each offer is an `app.offer` event and goes into the card.
#[tokio::test]
async fn the_night_offers_a_fix_for_an_app_with_errors_once_and_writes_it_down() {
    use crate::sleep::SleepPart;
    use std::sync::{Arc, Mutex};
    let dir = tempfile::tempdir().unwrap();
    let app = crate::app::App::build(crate::config::Config::for_tests(&env(dir.path()))).unwrap();
    app.workshop.create("notes", Some("plugin"), Some("Заметки"), None).unwrap();
    app.workshop.install("notes", true, &serde_json::Map::new(), None).await.unwrap();
    let carded: Arc<Mutex<Vec<crate::plugins::night::NightOffer>>> = Arc::default();
    let cards: crate::plugins::night::OfferCards = {
        let carded = carded.clone();
        Arc::new(move |offers| {
            carded.lock().unwrap().extend(offers.iter().cloned());
            Ok(Vec::new())
        })
    };
    let part = crate::plugins::night::AppsNight::new(app.plugins.clone(), cards);
    assert!(part.enabled(), "on by default");
    assert!(part.work().is_ok());
    let night = |id: &str| crate::sleep::Night {
        run_id: id.into(),
        zone: crate::talk::chat::home_zone(),
        cancel: tokio_util::sync::CancellationToken::new(),
    };
    // A quiet night: nothing to offer.
    let report = part.run(&night("n1")).await;
    assert!(report.lines.is_empty(), "{:?}", report.lines);
    std::thread::sleep(std::time::Duration::from_millis(3));
    app.plugins.note_line("notes", "error", "TypeError: list is undefined");
    let report = part.run(&night("n2")).await;
    assert_eq!(report.lines, ["Починить «Заметки»"]);
    let offer = carded.lock().unwrap()[0].clone();
    assert_eq!((offer.what.as_str(), offer.phrase.as_str()), ("fix", "почини «Заметки»: в журнале ошибки"));
    assert_eq!(part.traces("n2"), 1);
    // Another error the next night: not offered again within a week.
    std::thread::sleep(std::time::Duration::from_millis(3));
    app.plugins.note_line("notes", "error", "TypeError: list is undefined");
    assert!(part.run(&night("n3")).await.lines.is_empty());
    let filter = crate::course::Filter {
        kinds: vec![crate::course::kinds::APP_OFFER.into()],
        ..crate::course::Filter::default()
    };
    let offers = crate::course::read(&app.db, &filter).unwrap();
    assert_eq!(offers.len(), 1);
    let data = offers[0].event.data.clone().unwrap();
    assert_eq!(
        (data["app"].as_str(), data["what"].as_str(), data["night"].as_str()),
        (Some("notes"), Some("fix"), Some("n2"))
    );
}
