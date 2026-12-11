//! The tests of `talk/rules.rs` that need the whole gateway (`App`): its crate does not have it, the program does.
//!
//! Step 4 of docs/plans/audio-interface.md on a whole gateway: the open door takes a phrase without a template as a
//! wish while «громче» stays the station's, and «напиши навык…» is not a message. «Как там …» has no fixed words since
//! 05.12 (docs/plans/works-context.md): it is the model's, and the door never takes it as a wish.

use crate::config::{Config, Env};
use crate::skills::capabilities::CapabilityName;
use crate::skills::router::{Decision, ModelState, Resolution, RouteInput};
use crate::skills::skill::{ExecutionContext, Outcome};
use crate::utils::time::now_ms;

fn env(dir: &std::path::Path) -> Env {
    let text = |sub: &str| dir.join(sub).to_string_lossy().into_owned();
    Env::from_pairs([
        ("STATE_DIR", String::new()),
        ("DIALOG_PROVIDER", "echo".into()),
        ("PACKAGES_DIR", text("packages")),
        ("DATA_DIR", text("data")),
        ("VOICE_LAB_DIR", text("voice-lab")),
        ("TTS_MODELS_DIR", text("voices")),
    ])
}

/// What the router decides for a phrase of the kitchen's station, and what the station says when it is ours.
async fn say(
    app: &std::sync::Arc<crate::app::App>,
    text: &str,
) -> (Option<&'static str>, CapabilityName, Option<Outcome>) {
    let input = RouteInput {
        text: text.into(),
        device_tag: "kitchen".into(),
        wake_word: true,
        model: ModelState { enabled: true, tools: true, ..Default::default() },
        now: now_ms(),
        ..RouteInput::default()
    };
    match app.skills.router.decide(&input) {
        Decision::Intent { intent, resolution, rule, .. } => {
            let outcome = match (&resolution, rule) {
                (Resolution::Own(skill), Some("talk:works")) => {
                    let context =
                        ExecutionContext { text: text.into(), ..ExecutionContext::new("kitchen", chrono::Utc::now()) };
                    Some(skill.execute(&intent, &context).await.unwrap())
                }
                _ => None,
            };
            (rule, intent.capability, outcome)
        }
        Decision::Model { .. } => (None, CapabilityName::Chat, None),
        other => panic!("not a rule's: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wish_is_the_models_and_the_stations_controls_stay_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let app = crate::app::App::build(Config::for_tests(&env(dir.path()))).unwrap();

    // «Как там …» has no fixed words since 05.12 (docs/plans/works-context.md): the model reads it, with «Сейчас».
    assert_ne!(say(&app, "Алиса, как там виджет?").await.0, Some("talk:works"), "the model's, not a pattern's");
    assert_eq!(say(&app, "Алиса, какая погода?").await.0.filter(|rule| *rule == "talk:works"), None);

    // A wish to make something is no rule of the layer's any more: the model gives it to the home's agent
    // (docs/plans/agent-first.md); the workshop's door is gone.
    for wish in ["Алиса, мастерская", "Алиса, сделай виджет часы с секундами", "Алиса, напиши навык будильник для кота"]
    {
        assert_ne!(say(&app, wish).await.0, Some("talk:works"), "{wish}");
    }
    assert!(app.talk.works().all(Some("kitchen"), None).is_empty(), "nothing begun by a pattern");
    let (rule, capability, _) = say(&app, "Алиса, громче").await;
    assert_ne!(rule, Some("talk:works"), "the station's controls stay its own");
    assert_eq!(capability, CapabilityName::Volume);

    // «Напиши навык…» is a thing to make, not a message to someone; «напиши маме…» is a message.
    assert_ne!(say(&app, "Алиса, напиши навык будильник для кота").await.1, CapabilityName::Calls);
    let (_, capability, _) = say(&app, "Алиса, напиши маме что я задержусь").await;
    assert_eq!(capability, CapabilityName::Calls);
}
