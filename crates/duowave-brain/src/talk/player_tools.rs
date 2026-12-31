//! `player_control` for agents on the home line (docs/plans/control-from-anywhere.md): what plays on the home's speakers
//! and its computer, stopped, paused, gone on with, and how loud. The face has its own hands for it
//! (thinking/hands.rs); both choose the device by one rule and act by one road (skills/media/players.rs).

use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use serde_json::{json, Map, Value};

use crate::core::capabilities::CapabilityName;
use crate::core::identity::permissions::AGENT_HOME;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorState, ConnectorStatus, LineUse, Mark, ModelWords,
    ToolContext, ToolContribution, LINE_ONLY,
};
use crate::dialog::llm::LlmTool;
use crate::door::Device;
use crate::skills::capabilities::Intent;
use crate::skills::media::players;
use crate::skills::skills_service::BUTTONS;
use crate::skills::SkillsService;

use super::TalkLayer;

/// The tool's name.
pub const PLAYER_CONTROL: &str = "player_control";
/// What it does besides a player's buttons: the volume's acts, and a look at what plays.
const VOLUME: &[&str] = &["volume", "louder", "quieter", "mute", "unmute"];
const STATUS: &str = "status";

pub struct PlayerConnector {
    skills: Weak<SkillsService>,
    talk: Weak<TalkLayer>,
}

impl PlayerConnector {
    pub fn new(skills: &Arc<SkillsService>, talk: &Arc<TalkLayer>) -> PlayerConnector {
        PlayerConnector { skills: Arc::downgrade(skills), talk: Arc::downgrade(talk) }
    }
}

/// The act a call asks for, as the skills take it. Err: what is wrong with the call.
fn intent_of(action: &str, level: Option<f64>) -> anyhow::Result<Intent> {
    if BUTTONS.contains(&action) {
        return Ok(Intent::new(CapabilityName::Playback, action));
    }
    match (action, level) {
        ("volume", Some(level)) if (0.0..=10.0).contains(&level) => {
            let mut set = Intent::new(CapabilityName::Volume, "set");
            set.params.insert("level".into(), crate::skills::js::number_value(level.round()));
            Ok(set)
        }
        ("volume", _) => anyhow::bail!("volume takes `level`, 0 to 10"),
        ("louder" | "quieter" | "mute" | "unmute", _) => Ok(Intent::new(CapabilityName::Volume, action)),
        _ => anyhow::bail!("no action «{action}»"),
    }
}

async fn control(
    skills: &SkillsService,
    devices: &[Device],
    input: &Map<String, Value>,
    context: &ToolContext,
) -> anyhow::Result<String> {
    let text = |key: &str| input.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let action = text("action").unwrap_or(STATUS);
    if action == STATUS {
        let states: Vec<String> = devices
            .iter()
            .filter(|device| device.speaker)
            .map(|device| players::state_of(device, devices, true))
            .collect();
        return Ok(match states.is_empty() {
            true => "No speaker or computer of the home is on the line.".into(),
            false => states.join("; "),
        });
    }
    let intent = intent_of(action, input.get("level").and_then(Value::as_f64))?;
    // A task asked from a speaker is about that speaker, as a phrase said to it is.
    let heard = context.origin.as_ref().map(|origin| origin.device.clone());
    let language = crate::locale::of_phrase(None, None, "");
    // An agent's right is its key's grant (`LineUse`), not a person's.
    let done =
        players::call(skills, None, devices, heard.as_deref(), text("device"), "device", &intent, &language).await;
    match done {
        Ok((device, acted)) => {
            let what = acted.level.map(|level| format!("volume {}", crate::skills::js::number_text(level)));
            let words = acted.words.map(|words| format!(" It says: {words}")).unwrap_or_default();
            let name = players::name_of(&device, devices);
            Ok(format!("Done on «{name}»: {}.{words}", what.as_deref().unwrap_or(action)))
        }
        Err(why) => Err(ModelWords(why.words).into()),
    }
}

impl Connector for PlayerConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "home-player".into(),
            // Not listed: nothing to set up; the kind is only a label.
            kind: ConnectorKind::Lookup,
            title: CapabilityName::Playback.info().title.into(),
            description: String::new(),
            cloud: false,
            env: Vec::new(),
            capabilities: Some(vec![CapabilityName::Playback, CapabilityName::Volume]),
            setup: None,
        }
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async { ConnectorStatus::new(ConnectorState::Ready, None) })
    }

    fn listed(&self) -> bool {
        false
    }

    fn tools(&self) -> Vec<ToolContribution> {
        if self.skills.upgrade().is_none() || self.talk.upgrade().is_none() {
            return Vec::new();
        }
        let actions: Vec<&str> = [STATUS].iter().chain(BUTTONS).chain(VOLUME).copied().collect();
        let tool = LlmTool {
            name: PLAYER_CONTROL.into(),
            description: "What plays on the home's speakers and its computer, and how loud: look at it (status), stop, \
                          pause or go on with it, the next one, the volume. The answer names the device it was done on. \
                          When several could be meant, nothing is done and they are named: ask the person which. To \
                          start a station or music, call the app's own tool with app_call."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": actions },
                    "level": { "type": "number", "description": "For volume: 0 to 10." },
                    "device": { "type": "string", "description": "The device, only when the person names one: its name \
                        as home_brief's part `devices` gives it. None: the one that plays." }
                },
                "required": ["action"],
                "additionalProperties": false
            }),
        };
        let (skills, talk) = (self.skills.clone(), self.talk.clone());
        vec![ToolContribution {
            tool,
            app: None,
            permission: LINE_ONLY.to_string(),
            run: Arc::new(move |input: Map<String, Value>, context: ToolContext| {
                let (skills, talk) = (skills.clone(), talk.clone());
                Box::pin(async move {
                    let stopping = || anyhow::anyhow!("the gateway is stopping");
                    let skills = skills.upgrade().ok_or_else(stopping)?;
                    let devices = talk.upgrade().ok_or_else(stopping)?.home_devices();
                    control(&skills, &devices, &input, &context).await
                })
            }),
            read_only: false,
            plays: false,
            outside: false,
            spoken: false,
            kept: None,
            line: Some(LineUse { grant: AGENT_HOME, mark: Mark::Change }),
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::household_principal;
    use crate::core::identity::Role;
    use crate::door::{Kind, Plays};

    #[test]
    fn a_call_is_an_act_of_the_player_or_of_the_volume() {
        let act = |action: &str, level: Option<f64>| {
            intent_of(action, level).map(|intent| (intent.capability, intent.action, Value::Object(intent.params)))
        };
        assert_eq!(act("stop", None).unwrap(), (CapabilityName::Playback, "stop".into(), json!({})));
        assert_eq!(act("volume", Some(4.0)).unwrap(), (CapabilityName::Volume, "set".into(), json!({ "level": 4 })));
        assert_eq!(act("louder", None).unwrap().1, "louder");
        assert!(act("volume", None).is_err() && act("volume", Some(40.0)).is_err());
        assert!(act("explode", None).is_err());
    }

    #[tokio::test]
    async fn an_agent_looks_at_what_plays_and_stops_it_and_the_answer_names_the_place() {
        use crate::skills::skills_service::tests::{build, Pushed};
        let built = build(&[]);
        let pushed = Arc::new(Pushed(std::sync::Mutex::new(Vec::new())));
        built.service.player_watch.set_pusher(pushed.clone());
        let speaker = |id: &str, room: &str, plays: Option<Plays>| Device {
            device: id.into(),
            room: Some(room.into()),
            kind: Kind::Station,
            screen: false,
            speaker: true,
            hands: ["playback", "volume"].map(|group| crate::door::HandSpec::group(group, group)).to_vec(),
            busy: false,
            plays,
            volume: Some(4.0),
        };
        let jazz = Plays { title: Some("Jazz FM".into()), on: true };
        let home = [speaker("k", "Kitchen", None), speaker("b", "Bedroom", Some(jazz))];
        let context = ToolContext {
            principal: household_principal(Role::Member, None),
            cancel: tokio_util::sync::CancellationToken::new(),
            ear: None,
            origin: None,
            told: Default::default(),
        };
        let ask = async |input: Value| {
            let input = input.as_object().cloned().unwrap();
            control(&built.service, &home, &input, &context).await.unwrap_or_else(|error| format!("error: {error}"))
        };
        assert_eq!(
            ask(json!({ "action": "status" })).await,
            "«Kitchen» plays nothing, volume 4; «Bedroom» plays «Jazz FM», volume 4"
        );
        assert_eq!(ask(json!({ "action": "stop" })).await, "Done on «Bedroom»: stop.");
        assert_eq!(
            ask(json!({ "action": "volume", "level": 2, "device": "Kitchen" })).await,
            "Done on «Kitchen»: volume 2."
        );
        assert_eq!(
            pushed.0.lock().unwrap().as_slice(),
            [("b".to_string(), "stop_player".to_string()), ("k".to_string(), "set_volume".to_string())]
        );
        let unknown = ask(json!({ "action": "stop", "device": "Attic" })).await;
        assert!(unknown.starts_with("error: The home has no device «Attic»"), "{unknown}");
    }
}
