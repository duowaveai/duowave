//! A program turned off: the phrases that ask it, the question, and what its yes and no do.

use std::sync::Arc;
use std::time::Duration;

use super::super::asked::Kind;
use super::super::ready::Answer;
use super::super::system::stand_in::StandIn;
use super::super::system::Can;
use super::super::systems::{SystemExecutor, Systems};
use super::super::{Activator, Origin, TalkLayer};
use super::*;
use crate::core::events::EventBus;
use crate::core::identity::Role;
use crate::router::who::{assign, Assign, WorkSystemsSetup, WORK_SYSTEMS};
use crate::settings::SettingsService;
use crate::storage::Db;

struct Bench {
    talk: Arc<TalkLayer>,
    executor: Arc<SystemExecutor>,
    settings: Arc<SettingsService>,
    agent: Arc<StandIn>,
    codex: Arc<StandIn>,
}

/// A home with Codex turned off and T3 on; `agent`: with an agent of its own.
fn bench(agent: bool) -> Bench {
    let talk = TalkLayer::new(None, EventBus::new());
    let systems = Systems::new();
    let own = Can { start: true, list: true, anywhere: true, takes: true, stop: true, ..Can::default() };
    let (home, codex) = (Arc::new(StandIn::new("agent-k1", own)), Arc::new(StandIn::full("codex")));
    if agent {
        systems.add(home.clone());
    }
    systems.add(codex.clone());
    systems.add(Arc::new(StandIn::full("t3")));
    let executor = SystemExecutor::new(&talk, &systems, false);
    let settings = Arc::new(SettingsService::new(Arc::new(Db::memory()), EventBus::new()));
    executor.set_settings(settings.clone());
    let bench = Bench { talk, executor, settings, agent: home, codex };
    bench.turn("codex", Assign::Off);
    bench
}

impl Bench {
    fn turn(&self, system: &str, how: Assign) {
        let mut setup: WorkSystemsSetup = self.settings.get(&WORK_SYSTEMS, None).unwrap_or_default();
        assign(&mut setup, system, &how);
        self.settings.set(&WORK_SYSTEMS, &setup, None).unwrap();
    }

    async fn tasks(&self) -> Vec<String> {
        for _ in 0..100 {
            if !self.agent.tasks().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.agent.tasks()
    }
}

fn by(role: Role) -> Origin {
    let mut origin = Origin::computer(Activator::Text);
    origin.role = Some(role);
    origin.language = Some("ru".into());
    origin
}

#[tokio::test]
async fn a_program_is_asked_by_its_name_at_the_head_or_beside_a_word_of_giving() {
    let bench = bench(true);
    let asked = |phrase: &str| bench.executor.off_asked(phrase).map(|asked| (asked.off.id, asked.task));
    let codex = |task: bool| Some(("codex".to_string(), task));
    for phrase in [
        "Пусть Codex починит сайт",
        "а теперь попроси Codex, чтобы он починил сайт",
        "Codex, почини сайт",
        "codex: почини сайт",
        "дай Codex: почини сайт",
        "ask Codex to fix the site",
        "Let Codex fix the site",
        "Codex попроси починить сайт",
    ] {
        assert_eq!(asked(phrase), codex(true), "{phrase}");
    }
    assert_eq!(asked("попроси Codex"), codex(false), "nothing to do without it");
    for phrase in
        ["напиши статью про Codex", "что умеет Codex", "сравни Codex и T3", "пусть T3 починит сайт", "почини сайт", ""]
    {
        assert_eq!(asked(phrase), None, "{phrase}");
    }
    assert_eq!(bench.executor.off_named("Codex").map(|off| off.id).as_deref(), Some("codex"));
    assert_eq!(bench.executor.off_named("T3"), None, "it is on");
    assert_eq!(bench.executor.off_named("Codex и сайт"), None, "not a name");

    // Turned on again: a name like any other.
    bench.turn("codex", Assign::Named);
    assert_eq!(asked("Пусть Codex починит сайт"), None);
}

#[tokio::test]
async fn the_yes_gives_the_phrase_to_the_homes_agent_and_the_no_leaves_it() {
    let bench = bench(true);
    let phrase = "Пусть Codex починит сайт";
    let said = bench.talk.asks_without(&by(Role::Admin), phrase).unwrap();
    assert_eq!(said, "Stand-in codex выключен. Включить его можно в настройках. Сделать без него?");
    let open = bench.talk.asked.open(&by(Role::Admin).device).unwrap();
    assert_eq!((open.kind, open.work.as_str()), (Kind::Off, ""));
    assert!(bench.agent.tasks().is_empty() && bench.codex.tasks().is_empty(), "nobody took it yet");

    let said = bench.talk.answer(by(Role::Admin), "", Kind::Off, false, Answer::No).await;
    assert_eq!(said, "Хорошо, не делаю.");
    assert!(bench.talk.asked.open(&by(Role::Admin).device).is_none());
    assert!(bench.talk.works().all(None, None).is_empty(), "no work began");

    bench.talk.asks_without(&by(Role::Admin), phrase).unwrap();
    bench.talk.answer(by(Role::Admin), "", Kind::Off, false, Answer::Yes).await;
    let tasks = bench.tasks().await;
    assert!(tasks[0].starts_with(phrase), "{tasks:?}");
    assert!(tasks[0].contains("Turned off by the person in DuoWave's settings: Stand-in codex."), "{tasks:?}");
    assert!(bench.codex.tasks().is_empty());
}

#[tokio::test]
async fn with_nobody_else_or_nothing_to_do_it_is_only_told() {
    let told = "Stand-in codex выключен. Включить его можно в настройках.";
    let alone = bench(false);
    let admin = by(Role::Admin);
    assert_eq!(alone.talk.asks_without(&admin, "Пусть Codex починит сайт").as_deref(), Some(told));
    assert!(alone.talk.asked.open(&admin.device).is_none(), "nothing is asked");

    let bench = bench(true);
    assert_eq!(bench.talk.asks_without(&admin, "попроси Codex").as_deref(), Some(told));
    assert!(bench.talk.asked.open(&admin.device).is_none());
    // One who gives no tasks hears the usual refusal instead.
    assert_eq!(bench.talk.asks_without(&by(Role::Member), "Пусть Codex починит сайт"), None);
    // An agent that names it for a work of its own is told, and nothing begins.
    let refused = bench.talk.start_folder_by(admin, "починить сайт", None, Some("codex"), Some("agent-k1"));
    assert!(matches!(refused, Err(Refusal::Said(said)) if said == told));
    assert!(bench.talk.works().all(None, None).is_empty());
}

/// A session the person has open in Codex by hand, and Codex gets no tasks: the words may be for the session, so they
/// are read the usual way. A new task that comes of them is asked about all the same.
#[tokio::test]
async fn while_its_session_by_hand_goes_on_only_a_new_task_is_asked_about() {
    use super::super::work_tools::TalkConnector;
    use crate::dialog::connectors::{Connector, ToolContext};
    let bench = bench(true);
    let (admin, phrase) = (by(Role::Admin), "попроси Codex сначала написать тесты");
    let session = bench.codex.begin_outside("Опечатка в README");
    for _ in 0..100 {
        if bench.talk.works().going() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(bench.talk.asks_without(&admin, phrase), None, "read the usual way");
    assert!(bench.talk.asked.open(&admin.device).is_none());

    // The model takes it for a new task and names nobody.
    bench.talk.works().phrase_on(&admin.device, phrase);
    let tools = TalkConnector::new(&bench.talk).tools();
    let start = tools.iter().find(|tool| tool.tool.name == "work_start").unwrap();
    let context = ToolContext {
        principal: crate::core::identity::principal::household_principal(Role::Admin, None),
        cancel: tokio_util::sync::CancellationToken::new(),
        ear: None,
        origin: Some(admin.clone()),
        told: Default::default(),
    };
    let input = serde_json::json!({ "brief": "Написать тесты", "says": "Пишу тесты" });
    let said = (start.run)(input.as_object().cloned().unwrap(), context).await.unwrap();
    assert!(format!("{said:?}").contains("Сделать без него?"), "{said:?}");
    assert!(bench.agent.tasks().is_empty() && bench.codex.tasks().is_empty());

    // The session ended: the program is only told of again.
    bench.codex.end(&session, super::super::system::SystemState::Ready, "Готово.");
    for _ in 0..100 {
        if bench.talk.works().going() == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(bench.talk.asks_without(&admin, phrase).is_some());
}
