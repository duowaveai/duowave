//! The model's `look_at` (docs/plans/chat-attach.md, section 9): a thing this talk was about, or one a tool named, seen
//! or read again. A picture is given to the model whole, a film by its frames (at the seconds asked, or a few over its
//! length), a document by its words, a sound and what is said in a film by the words heard (capabilities/said.rs).
//!
//! - **What it takes**, by the names `show_in_chat` takes; the person's own rights say what they may see.
//! - **A closed folder stays closed:** a file goes to a model in the cloud only when its folder is open to it, or the
//!   person sent it in a chat themselves (`TalkLayer::may_have`).
//! - **Heard at home** while the home hears for itself; a hearing in a cloud gets only what may leave the home
//!   (`TalkLayer::may_leave`).
//! - **Offered** as `show_in_chat` is: once the turn has something it may name.

use std::sync::{Arc, Weak};
use std::time::Duration;

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::agent_media::AgentMedia;
use super::show_in_chat::{names_in, Shower};
use super::thinking_card::origin_of;
use crate::bus::Bus;
use crate::capabilities::said::{ear_for, said_in, Ask, Speech};
use crate::core::identity::permissions::use_of;
use crate::course::{self, kinds, Event, How};
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, ModelWords, ToolContext, ToolContribution, ToolRun,
};
use crate::dialog::llm::LlmTool;
use crate::skills::capabilities::CapabilityName;
use crate::storage::Db;
use crate::talk::given::SEEN_A_ROUND;
use crate::talk::subject::{order, Shot, Sight, Thing, FRAMES_ONLY, LOOK};
use crate::talk::TalkLayer;

/// The characters of the documents one call reads, shared between them.
const READ: usize = 16_000;
/// The letters of what one call hears, shared between the things.
const HEARD: usize = 12_000;
/// The time one call hears: a person waits for the answer.
const HEARS: Duration = Duration::from_secs(20);
/// Around a second asked: what led to it, and how it went on.
const BEFORE: f64 = 10.0;
const AFTER: f64 = 20.0;

pub struct LookAtConnector {
    talk: Weak<TalkLayer>,
    bus: Weak<Bus>,
    media: Option<Arc<AgentMedia>>,
    hearing: Option<Hearing>,
}

/// The home's hearing, and where what was heard is written down.
#[derive(Clone)]
struct Hearing {
    speech: Speech,
    db: Arc<Db>,
}

impl LookAtConnector {
    pub fn new(talk: &Arc<TalkLayer>, bus: &Arc<Bus>, media: Option<Arc<AgentMedia>>) -> LookAtConnector {
        LookAtConnector { talk: Arc::downgrade(talk), bus: Arc::downgrade(bus), media, hearing: None }
    }

    /// With the home's hearing: what is said in a film and in a recording.
    pub fn hearing(mut self, speech: &Arc<crate::speech::SpeechService>, db: &Arc<Db>) -> LookAtConnector {
        self.hearing = Some(Hearing { speech: Arc::downgrade(speech), db: db.clone() });
        self
    }
}

fn tool() -> LlmTool {
    LlmTool {
        name: LOOK.into(),
        description: format!(
            "See, read or hear a thing yourself: a picture, a film (its frames, and with `hear` what is said in it), a \
sound recording (what is said in it), a document. For a thing this talk is about that is not before you now, and for \
another second of a film. `what`: up to {SEEN_A_ROUND} names exactly as you read \
them: files/…, results:r-1a2b3c4d5e6f, g-1a2b3c4d5e6f, https://… a tool of this turn gave, or the own name of a file \
sent in this chat. The person does not see what you look at."
        ),
        parameters: json!({ "type": "object", "additionalProperties": false, "required": ["what"], "properties": {
            "what": { "type": "array", "minItems": 1, "maxItems": SEEN_A_ROUND, "items": { "type": "string" },
                "description": "The names of the things." },
            "at": { "type": "array", "maxItems": SEEN_A_ROUND, "items": { "type": "number" },
                "description": "Of a film or a sound: the seconds to see or to hear around, 75 for 1:15. None: a film's \
frames over its length, a sound from its start." },
            "hear": { "type": "boolean",
                "description": "Of a film: what is said in it, with the times, in place of its frames; with `at` both. When \
asked of its words or its sound." },
            "from": { "type": "number", "minimum": 0,
                "description": "Hear from this second on: to go on where the words given before ended." } } }),
    }
}

/// What the model reads of a call.
struct Seen {
    shots: Vec<Shot>,
    /// What is said in a film or a recording is among the texts.
    heard: bool,
    texts: Vec<String>,
    problems: Vec<String>,
}

impl Seen {
    fn words(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.shots.is_empty() {
            let one = || format!("«{}» is before you now.", self.shots[0].of);
            let order = order(&self.shots).unwrap_or_else(one);
            // Heard too: its words are below.
            parts.push(if self.heard { order.replace(FRAMES_ONLY, "") } else { order });
        }
        parts.extend(self.texts.iter().cloned());
        if !self.problems.is_empty() {
            parts.push(format!("Not seen:\n{}", self.problems.join("\n")));
        }
        parts.join("\n\n")
    }
}

/// Reads and draws the things: never on an async worker.
/// `heard`: the films are only listened to.
fn look(talk: &TalkLayer, things: &[Thing], at: &[f64], heard: bool) -> Seen {
    let mut seen = Seen { shots: Vec::new(), heard: false, texts: Vec::new(), problems: Vec::new() };
    let (open, closed): (Vec<Thing>, Vec<Thing>) = things.iter().cloned().partition(|thing| talk.may_have(thing));
    seen.problems.extend(closed.iter().map(|thing| {
        format!(
            "{}: its folder is closed to a model in the cloud. The person opens it in «Папки», or sends the file here.",
            thing.name
        )
    }));
    let shown: Vec<Thing> = open.iter().filter(|thing| !heard || thing.sight() != Sight::Film).cloned().collect();
    seen.shots = talk.shots_of(&shown, at, SEEN_A_ROUND);
    seen.shots.truncate(SEEN_A_ROUND);
    let files = talk.chat().and_then(|chat| chat.files());
    let texts = open.iter().filter(|thing| thing.sight() == Sight::None && !thing.is_sound());
    let read = READ / texts.count().max(1);
    for thing in &open {
        let drawn = seen.shots.iter().any(|shot| shot.name == thing.name);
        match thing.sight() {
            // Heard after this (`listen`).
            Sight::None if thing.is_sound() => {}
            Sight::Film if heard => {}
            Sight::None => match files.as_ref().and_then(|files| files.text_at(&thing.file)) {
                Some(text) if !text.trim().is_empty() => {
                    let whole = text.chars().count() <= read;
                    let shown: String = text.chars().take(read).collect();
                    let rest = if whole { "" } else { " (its beginning)" };
                    seen.texts.push(format!("«{}» says{rest}:\n{}", thing.title, shown.trim_end()));
                }
                _ => seen.problems.push(format!("{}: it has no words to read here and is not a picture", thing.name)),
            },
            Sight::Film if !drawn && !at.is_empty() => {
                let long = "this computer gives no frame at that second, or the film is shorter";
                seen.problems.push(format!("{}: {long}. Look without `at` for its frames", thing.name));
            }
            _ if !drawn => seen.problems.push(format!("{}: it could not be opened as a picture here", thing.name)),
            _ => {}
        }
    }
    seen
}

/// What of a recording to hear: from a second on, around the seconds asked, or from its start.
fn spans(at: &[f64], from: Option<f64>) -> Vec<(f64, Option<f64>)> {
    if from.is_some() || at.is_empty() {
        return vec![(from.unwrap_or(0.0), None)];
    }
    let mut at = at.to_vec();
    at.sort_by(f64::total_cmp);
    let mut spans: Vec<(f64, f64)> = Vec::new();
    for second in at {
        let (begins, ends) = ((second - BEFORE).max(0.0), second + AFTER);
        match spans.last_mut() {
            Some(last) if begins <= last.1 => last.1 = ends,
            _ => spans.push((begins, ends)),
        }
    }
    spans.into_iter().map(|(begins, ends)| (begins, Some(ends))).collect()
}

/// Hears the things of a call, one after another, within the time and the letters it has: into `seen`.
async fn listen(
    hearing: &Hearing,
    talk: &TalkLayer,
    things: &[Thing],
    spans: &[(f64, Option<f64>)],
    who: &str,
    cancel: &CancellationToken,
    seen: &mut Seen,
) {
    let parts = (things.len() * spans.len()).max(1) as u32;
    for thing in things {
        let ear = match ear_for(hearing.speech.upgrade(), talk.may_leave(thing)) {
            Ok(ear) => ear,
            Err(why) => {
                seen.problems.push(format!("{}: not heard: {why}", thing.name));
                continue;
            }
        };
        for (from, to) in spans {
            let (letters, wait) = (HEARD / parts as usize, HEARS / parts);
            let ask = Ask { from: *from, to: *to, language: None, letters, wait };
            match said_in(&ear, &thing.file, &ask, cancel).await {
                Ok(said) => {
                    let course = course::course_or_new(course::current().as_deref());
                    let event = Event::new(course, kinds::FILE_HEARD, who, How::Seen);
                    hearing.db.course().write(event.data(said.event(&ask, ear.at_home, &thing.file)));
                    let on = |rest: f64| {
                        format!("This is not all of it: for the rest call `{LOOK}` with `from`: {rest:.0}.")
                    };
                    seen.texts.push(said.in_words(&thing.title, &ask, false, on));
                    seen.heard = true;
                }
                Err(why) => {
                    seen.problems.push(format!("{}: not heard: {why}", thing.name));
                    break;
                }
            }
        }
    }
}

fn run(connector: &LookAtConnector) -> ToolRun {
    let (talk, bus, media) = (connector.talk.clone(), connector.bus.clone(), connector.media.clone());
    let hearing = connector.hearing.clone();
    Arc::new(move |args: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let (talk, bus, media, hearing) = (talk.clone(), bus.clone(), media.clone(), hearing.clone());
        async move {
            let origin = origin_of(&context);
            let talk = talk.upgrade().ok_or_else(|| anyhow::anyhow!("the talk is not running"))?;
            let chat = talk.chat().ok_or_else(|| anyhow::anyhow!("the chat is not running"))?;
            let attached = talk.chat_files(&origin.device);
            let shower = Shower { chat, bus: bus.upgrade(), media, attached };
            let mut names = names_in(&args);
            names.truncate(SEEN_A_ROUND);
            let at = args.get("at").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_f64);
            let at: Vec<f64> = at.filter(|at| at.is_finite() && *at >= 0.0).take(SEEN_A_ROUND).collect();
            let (mut things, mut problems): (Vec<Thing>, Vec<String>) = (Vec::new(), Vec::new());
            for name in &names {
                match shower.thing(&context.principal, name, None).await {
                    Ok(thing) => match talk.thing_shown(&thing) {
                        Some(thing) => things.push(thing),
                        None => problems.push(format!("{name}: it is no file: open it with `open_found`")),
                    },
                    Err(why) => problems.push(why),
                }
            }
            let from = args.get("from").and_then(Value::as_f64).filter(|from| from.is_finite() && *from >= 0.0);
            let hears = from.is_some() || args.get("hear").and_then(Value::as_bool).unwrap_or_default();
            let sounds = |thing: &&Thing| thing.is_sound() || (hears && thing.sight() == Sight::Film);
            let heard: Vec<Thing> =
                things.iter().filter(sounds).filter(|thing| talk.may_have(thing)).cloned().collect();
            let spans = spans(&at, from);
            // Seen whole, it is before the model with the next phrases too; one second of a film is a look aside.
            let aside = !at.is_empty();
            let layer = talk.clone();
            let looked = things.clone();
            let mut seen = tokio::task::spawn_blocking(move || look(&layer, &looked, &at, hears && !aside)).await?;
            problems.append(&mut seen.problems);
            seen.problems = problems;
            match &hearing {
                _ if heard.is_empty() => {}
                Some(hearing) => {
                    let who = course::person(&context.principal.id);
                    listen(hearing, &talk, &heard, &spans, &who, &context.cancel, &mut seen).await
                }
                None => seen.problems.push("This computer has no hearing for recordings.".into()),
            }
            if seen.shots.is_empty() && seen.texts.is_empty() {
                let why =
                    if seen.problems.is_empty() { "`what` names nothing".into() } else { seen.problems.join("\n") };
                return Err(ModelWords(format!("Nothing was seen:\n{why}\nSay so plainly, do not guess.")).into());
            }
            if !(seen.shots.is_empty() && heard.is_empty()) && !aside {
                talk.looked_at(&origin, things);
            }
            let words = seen.words();
            context.told.gave(Vec::new(), seen.shots.into_iter().map(|shot| shot.picture).collect());
            Ok(words)
        }
        .boxed()
    })
}

impl Connector for LookAtConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "look-at".into(),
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
        if self.talk.upgrade().is_none_or(|talk| talk.chat().is_none()) {
            return Vec::new();
        }
        vec![ToolContribution {
            line: None,
            app: None,
            tool: tool(),
            permission: use_of(CapabilityName::Chat),
            run: run(self),
            // It changes nothing; what it may name after a text from outside is judged before the call.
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
    fn a_recording_is_heard_around_the_seconds_asked_or_from_one_on() {
        assert_eq!(spans(&[], None), [(0.0, None)]);
        assert_eq!(spans(&[42.0], Some(600.0)), [(600.0, None)], "to go on");
        assert_eq!(spans(&[42.0], None), [(32.0, Some(62.0))]);
        assert_eq!(spans(&[300.0, 5.0, 30.0], None), [(0.0, Some(50.0)), (290.0, Some(320.0))], "near ones are one");
    }
}
