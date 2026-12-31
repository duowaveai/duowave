//! The model's `show_in_chat` (docs/plans/show-in-chat.md, section 3): what the person asked to see, or what is better
//! seen than told, stands under the answer. A picture, a sound, a film, a document, any file.
//!
//! - **What it takes**, by name: a piece a tool of this turn gave (`g-…`), a result (`results:r-…`), a file of the
//!   home's folders (`files/…`), a file the person sent to this chat by its own name, an `https://` address a tool of
//!   this turn gave. Never a path of the disk. What this turn may name at all is judged before the call
//!   (`talk/given.rs`, `refusal`): it alone knows the turn.
//! - **Shown is not read:** a file goes from the folder to the person past the model, so a folder closed to the cloud's
//!   model (its tick «Читать файлы и отвечать по ним») does not keep a person from their own file.
//! - **Offered** only once the turn has something to show (`ToolBox::held_back`): the chat's files count from the start.
//! - **Where it goes:** the line of the answer of this call's request, and «Результаты» under «Из чата»
//!   (`talk/shown.rs`).

use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Map, Value};

use super::agent_media::AgentMedia;
use super::thinking_card::origin_of;
use crate::bus::address::Address;
use crate::bus::providers::files::routes::shown_to;
use crate::bus::Bus;
use crate::bus::BusFolders;
use crate::core::identity::permissions::use_of;
use crate::core::identity::Principal;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, ModelWords, ToolContext, ToolContribution, ToolRun,
};
use crate::dialog::llm::LlmTool;
use crate::skills::capabilities::CapabilityName;
use crate::talk::attach::ChatFile;
use crate::talk::chat::{owner_of, Chat};
use crate::talk::given::{Whose, SHOW, SHOWN_MOST};
use crate::talk::layer::{QuickAnswer, MEDIA};
use crate::talk::shown::Thing;
use crate::talk::TalkLayer;

/// A title, at most, in characters.
const TITLE: usize = 120;

pub struct ShowInChatConnector {
    talk: Weak<TalkLayer>,
    bus: Weak<Bus>,
    media: Option<Arc<AgentMedia>>,
}

impl ShowInChatConnector {
    /// `media` downloads an address by the rules of the agents' cards; none: addresses are not shown (a speaker).
    pub fn new(talk: &Arc<TalkLayer>, bus: &Arc<Bus>, media: Option<Arc<AgentMedia>>) -> ShowInChatConnector {
        ShowInChatConnector { talk: Arc::downgrade(talk), bus: Arc::downgrade(bus), media }
    }
}

/// `media`: the home's word on it (skill `duowave-show`): when to show by oneself, or only when asked.
fn tool(media: Option<&QuickAnswer>) -> LlmTool {
    let when = match media {
        Some(media) if !media.on => {
            "Call it only when they asked to see or to get the thing: they switched off showing by yourself."
                .to_string()
        }
        Some(media) => format!("Call it when they asked to see or to get the thing, or {}.", media.words),
        None => "Call it when they asked to see or to get the thing.".to_string(),
    };

    LlmTool {
        name: SHOW.into(),
        description: format!(
            "Show the person a picture, a sound, a film or a file: it stands under your answer in the chat, and they \
open it there. {when} Nothing a tool \
gave you is seen by the person until you show it. `what`: up to {SHOWN_MOST} names exactly as the tools of this turn \
gave them: g-1a2b3c4d5e6f, results:r-1a2b3c4d5e6f, files/…, https://…. A file attached in this chat goes by its own \
name, as you read it here: show it with this tool, do not look for it in the folders. Then answer in one or two \
sentences and do not describe what they see themselves."
        ),
        parameters: json!({ "type": "object", "additionalProperties": false, "required": ["what"], "properties": {
            "what": { "type": "array", "minItems": 1, "maxItems": SHOWN_MOST, "items": { "type": "string" },
                "description": "The names of the things." },
            "title": { "type": "string", "description": "What it is, in a few words of the person's language." } } }),
    }
}

/// A thing that is not shown, as the model reads it.
fn refused(problems: &[String]) -> ModelWords {
    ModelWords(format!("Nothing was shown:\n{}\nSay so plainly, or name what the tools gave.", problems.join("\n")))
}

/// Finds a thing by the name a model gave it (`look_at.rs` too).
pub(super) struct Shower {
    pub chat: Arc<Chat>,
    pub bus: Option<Arc<Bus>>,
    pub media: Option<Arc<AgentMedia>>,
    /// The files the person sent to this chat, the newest last.
    pub attached: Vec<ChatFile>,
}

impl Shower {
    /// The thing of this name, when this person may show it.
    pub async fn thing(&self, principal: &Principal, name: &str, title: Option<&str>) -> Result<Thing, String> {
        let nothing = || format!("there is no {name} here for this person");
        let sent = self.attached.iter().rev().find(|file| file.called(name));
        let name = sent.map_or(name, |file| file.address.as_str());
        if name.starts_with("https://") {
            return self.address(principal, name, title).await;
        }
        if name.starts_with("files/") {
            let files = self.bus.as_ref().and_then(|bus| bus.files()).ok_or_else(nothing)?;
            let address = Address::parse(name).map_err(|_| nothing())?;
            shown_to(&files, principal, &address).map_err(|_| nothing())?;
            let there = files.places().spot(&address);
            let there =
                there.and_then(|spot| crate::bus::providers::files::path::existing(&spot.root, &spot.rest).ok());
            there.filter(|place| place.is_file()).ok_or_else(nothing)?;
            let title = title.map(str::to_string);
            return Ok(Thing::File { address: address.as_str().to_string(), title });
        }
        self.chat.thing_of(principal, name, title).ok_or_else(nothing)
    }

    /// An address of the web: downloaded and held as what a tool gave.
    async fn address(&self, principal: &Principal, name: &str, title: Option<&str>) -> Result<Thing, String> {
        let media = self.media.as_ref().ok_or("an address cannot be shown here: say it in words")?;
        let given = self.chat.given().cloned().ok_or("the chat holds nothing here")?;
        let (bytes, called) = media.bytes_of(name).await.map_err(|why| format!("{name}: {why}"))?;
        // A page of the web is no file: its address is for words, not for a copy of its code.
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).trim_start().to_ascii_lowercase();
        if head.starts_with("<!doctype html") || head.starts_with("<html") {
            return Err(format!("{name} is a page of the web, not a file: give its address in words"));
        }
        let whose = Whose { owner: owner_of(principal), thread: None, from: site_of(name) };
        let held = tokio::task::spawn_blocking(move || given.hold(&bytes, called.as_deref(), &whose)).await;
        let piece = held.ok().flatten().ok_or_else(|| format!("{name}: it is of no kind that is shown here"))?;
        Ok(Thing::Piece { id: piece.id, title: title.map(str::to_string) })
    }
}

fn site_of(address: &str) -> Option<String> {
    let host = reqwest::Url::parse(address).ok()?.host_str()?.to_string();
    Some(host.trim_start_matches("www.").to_string())
}

fn run(connector: &ShowInChatConnector) -> ToolRun {
    let (talk, bus, media) = (connector.talk.clone(), connector.bus.clone(), connector.media.clone());
    Arc::new(move |args: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let (talk, bus, media) = (talk.clone(), bus.clone(), media.clone());
        async move {
            let origin = origin_of(&context);
            let talk = talk.upgrade();
            let attached = talk.as_ref().map(|talk| talk.chat_files(&origin.device)).unwrap_or_default();
            let chat = talk.and_then(|talk| talk.chat());
            let chat = chat.ok_or_else(|| anyhow::anyhow!("the chat is not running"))?;
            let shower = Shower { chat, bus: bus.upgrade(), media, attached };
            let title = args.get("title").and_then(Value::as_str).map(str::trim).filter(|title| !title.is_empty());
            let title = title.map(|title| title.chars().take(TITLE).collect::<String>());
            let mut names = names_in(&args);
            if names.is_empty() {
                return Err(refused(&["`what` names nothing".into()]).into());
            }
            names.truncate(SHOWN_MOST);
            let (mut things, mut problems) = (Vec::new(), Vec::new());
            for name in &names {
                match shower.thing(&context.principal, name, title.as_deref()).await {
                    Ok(thing) => things.push(thing),
                    Err(why) => problems.push(why),
                }
            }
            if things.is_empty() {
                return Err(refused(&problems).into());
            }
            let beside = shower.chat.note_shown(&origin, things);
            Ok(said(beside, &problems))
        }
        .boxed()
    })
}

/// The names in a call's `what`, each once.
pub(super) fn names_in(args: &Map<String, Value>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in args.get("what").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        let name = name.trim().to_string();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The answer for the model: where the person has it now, and what could not be shown.
fn said(beside: bool, problems: &[String]) -> String {
    let mut words = if beside {
        "Shown under your answer, on the screen in front of the person. You may say so briefly («Показал на экране»). \
Do not describe what they see."
    } else {
        "Put in the chat under your answer; the person has no screen beside them now. Say so briefly («Положил в \
чат») and tell the main thing in words."
    }
    .to_string();
    if !problems.is_empty() {
        words.push_str(&format!("\nNot shown:\n{}", problems.join("\n")));
    }
    words
}

impl Connector for ShowInChatConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "show-in-chat".into(),
            kind: ConnectorKind::Lookup,
            title: crate::tr!(own_agent::things_in_chat),
            description: crate::tr!(own_agent::things_in_chat_what),
            cloud: false,
            env: Vec::new(),
            capabilities: None,
            setup: None,
        }
    }

    fn listed(&self) -> bool {
        false
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async move { ConnectorStatus::ready(crate::tr!(own_agent::things_in_chat_what)) })
    }

    fn tools(&self) -> Vec<ToolContribution> {
        let Some(talk) = self.talk.upgrade().filter(|talk| talk.chat().is_some()) else { return Vec::new() };
        let media = talk.quick_answers().into_iter().find(|answer| answer.kind == MEDIA);
        vec![ToolContribution {
            line: None,
            app: None,
            tool: tool(media.as_ref()),
            permission: use_of(CapabilityName::Chat),
            run: run(self),
            // It changes nothing, so it is offered after a text from outside too: what it may name then is judged
            // before the call.
            read_only: true,
            plays: false,
            outside: false,
            spoken: false,
            kept: None,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_say_where_the_person_has_it() {
        assert!(said(true, &[]).contains("on the screen in front of the person"));
        let words = said(false, &["there is no g-1 here for this person".into()]);
        assert!(words.contains("«Положил в чат»") && words.ends_with("there is no g-1 here for this person"));
        assert_eq!(site_of("https://www.example.com/a.png").as_deref(), Some("example.com"));
        assert_eq!(tool(None).parameters["properties"]["what"]["maxItems"], json!(SHOWN_MOST));
        let media = |on| QuickAnswer { kind: MEDIA.into(), words: "when it is better seen".into(), on };
        assert!(tool(Some(&media(true))).description.contains("or when it is better seen."));
        let off = tool(Some(&media(false))).description;
        assert!(off.contains("only when they asked") && !off.contains("better seen"), "{off}");
    }
}
