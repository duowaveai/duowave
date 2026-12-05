//! The reader (docs/plans/audio-interface.md, «Доводка после проверки руками 14.11», 1): a phrase about the works is
//! read into an act before any conversation, and the layer does and says it. The model on the seat «Чутьё» reads it
//! (since 05.12, docs/plans/works-context.md; the brain's model before) — one call of
//! the tool `read`, nothing said — and the act is the rules' `Heard`. Asked in words, a model got «Готово: слова
//! теперь крупнее» out of «сделай в испанском слова покрупнее» without a call (live 14.11); read first, the same
//! phrase is a new version of the thing, «выйди из режима мастерской» is the exit and «Ос» a scrap of speech.
//!
//! A phrase is read when the device is in the works' context: the workshop's door is open, the layer asked a question,
//! a work goes on or was talked about in the last `READ_WINDOW_MS`, or the phrase has a word of things («виджет»,
//! «игру») or names a work of the device. A verb of making is no sign: «сделай так, чтобы музыка замолчала» and
//! «поставь таймер» are commands. Else — and when the model reads it as conversation — the brain answers as before,
//! with the works' tools. A model that answers the call in words gets its
//! JSON read all the same: some servers do not hold a model to a tool. An act that needs a work no work of the device
//! fits (show, details…) goes to the conversation too, where the model can look in the home's past
//! (docs/plans/home-search.md, «The way out of the reader»).

use std::sync::{Arc, Weak};

use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::asked::Kind;
use super::layer::TalkLayer;
use super::origin::Origin;
use super::pack;
use super::ready::Answer;
use super::rules::{Heard, TalkRules};
use super::work_tools::{alike, stems, Found};
use super::works::Face;
use crate::dialog::llm::{LlmTool, ToolCall};
use crate::dialog::{AnsweredBy, DialogContext, DialogService};
use crate::utils::time::now_ms;

/// A work talked about this long ago keeps the device's phrases read first.
pub const READ_WINDOW_MS: u64 = 10 * 60_000;
/// The reader's tool.
pub const READ: &str = "read";

/// What a phrase asks of the works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Act {
    New,
    /// A work for an agent in a work folder (router-and-works, stage 5).
    Folder,
    /// A task for an agent of its own, connected by its address (docs/plans/own-agent/first-version.md).
    Agent,
    Add,
    Status,
    Show,
    Desk,
    Details,
    Stop,
    Open,
    Close,
    Answer,
    Noise,
    Talk,
}

/// A phrase as the model read it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Reading {
    pub act: Act,
    #[serde(default)]
    pub thing: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub face: Option<String>,
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
}

pub fn read_tool() -> LlmTool {
    LlmTool {
        name: READ.into(),
        description: "Read the person's last phrase before anything is said: what it asks of the home's things being \
                      made — widgets for the desk, skills, games, themes; «Сейчас» lists them — or that it is plain \
                      conversation. Call it once and say nothing."
            .into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "act": {
                    "type": "string",
                    "enum": ["new", "folder", "agent", "add", "status", "show", "desk", "details", "stop", "open", "close", "answer", "noise", "talk"]
                },
                "thing": { "type": "string", "description": "The thing it is about, by its id as «Сейчас» shows it: a work's label ([р3]) or the id of an app that is on ([weather]); its name only when it has neither; leave it out for the thing talked about last." },
                "text": { "type": "string", "description": "new: the whole wish in the person's words, with what the conversation added; folder and agent: the task for the agent; add: what to add or change." },
                "folder": { "type": "string", "description": "folder: the work folder's name as the person said it; leave it out when they named none." },
                "agent": { "type": "string", "description": "folder: the agent they asked for, by the program's name; leave it out for the folder's own. agent: the agent's name as said." },
                "title": { "type": "string", "description": "new: the thing's short name, one to four words, a noun phrase («Курс доллара», «Часы с секундами») — never the request itself." },
                "face": { "type": "string", "enum": ["widget", "skill", "game", "theme"], "description": "new: what it becomes; a widget when the person did not say." },
                "answer": { "type": "string", "enum": ["yes", "fit", "no", "park", "details", "redo", "drop", "new", "edit", "first", "second", "third", "last", "wait", "stop", "raise"], "description": "answer: the person's answer to the question waiting; to «change it, or make a new one?» — edit or new; to «which one?» — first, second, third or last as they were named; to «wait or stop?» — wait or stop; to «the budget is used up: add more or stop?» — raise or stop." }
            },
            "required": ["act"],
            "additionalProperties": false
        }),
    }
}

/// What the reader is told before it reads.
const INSTRUCTIONS: &str = "Read the person's last phrase first. Do not answer it in words: call `read` once.
- new — they want a new thing made: a widget for the desk, a skill, a game, a theme. `text`: the whole wish; `title`: \
its short name.
- add — they add to a thing or want it changed, and the phrase is about that thing: it names it or goes on with \
what was just said of it. Words for a thing being made go into that same work; a thing that is ready or already on \
the desk gets a new version. Size, colours, beauty, layout are changes of the thing too. A new command with its own \
verb («поставь…», «следи…», «напомни…», «запомни…», «забудь…», «вспомни…») is never add, whatever goes on.
- status — how a thing goes, whether it is ready («как там виджет?», «делаешь?»). show — open it to try on. desk — put \
it on the desk. details — what was done, what it found, how it ended, its result. stop — stop its work: only when they ask in so many words to stop, cancel or not make it («останови», «отмени», «не делай»); a «нет» or «не надо» alone is never stop.
- open — open the workshop. close — leave the workshop, in any words («выйди из режима мастерской», «хватит \
мастерской»).
- answer — the answer to the question waiting for one (below), in `answer`.
- noise — a scrap of speech, a lone word or a sound that says nothing to do («Ос», «Виджут»).
- talk — anything else: a question about the world, chat, thanks, a command for the home not about the things being \
made (music, timers, the weather), watching or checking something on a schedule («следи за ценой», «проверяй каждый \
час», «скажи, когда подешевеет»), the home's memory («запомни», «забудь», «вспомни»). A question about something done or said before that «Сейчас» does not list \
(yesterday's search, an agent's work that ended) is talk too: the conversation looks in the home's past.
Never read words that only ask, thank or leave as `new`. A watch or a reminder is never `new`: it is no widget. A \
search for something to buy, book or find in the world («подбери отель», «найди билеты», «сравни ноутбуки») is never \
`new` either: it is talk, an agent's task, not a thing to make.";

/// The apps the reader names at most: the line stays short whatever is installed.
const READER_APPS: usize = 24;

/// What the model's choice reads — its words and its calls: the call of `read`, or the same JSON in its words; None —
/// nothing readable.
pub fn reading_of(text: &str, calls: &[ToolCall]) -> Option<Reading> {
    if let Some(call) = calls.iter().find(|call| call.name == READ) {
        return serde_json::from_value(serde_json::Value::Object(call.input.clone())).ok();
    }
    let (start, end) = (text.find('{')?, text.rfind('}')?);
    (start < end).then(|| serde_json::from_str(&text[start..=end]).ok()).flatten()
}

/// What the reader did: the layer's phrase, and whether it asks (the station listens after it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub said: String,
    pub listen: bool,
}

/// Reads the phrases about the works with the model on the seat «Чутьё».
pub struct Reader {
    layer: Weak<TalkLayer>,
    dialog: Weak<DialogService>,
    rules: Arc<TalkRules>,
}

impl Reader {
    pub fn new(layer: &Arc<TalkLayer>, dialog: &Arc<DialogService>) -> Arc<Reader> {
        Arc::new(Reader { layer: Arc::downgrade(layer), dialog: Arc::downgrade(dialog), rules: TalkRules::new(layer) })
    }

    /// Whether a model can read: one is chosen and it calls tools.
    pub fn ready(&self) -> bool {
        self.dialog.upgrade().is_some_and(|dialog| dialog.enabled() && dialog.tools_enabled())
    }

    /// Whether a device's phrase is read before the talk.
    pub fn wants(&self, device: &str, text: &str) -> bool {
        self.ready() && self.layer.upgrade().is_some_and(|layer| layer.wants_reading(device, text))
    }

    /// Reads a phrase of the conversation `key` and acts on it: what the layer said — the history keeps the work's
    /// line — or None: the brain answers it (conversation, nothing readable, the model failed).
    pub async fn read(
        &self,
        key: &str,
        origin: Origin,
        text: &str,
        context: DialogContext,
        cancel: CancellationToken,
    ) -> Option<Read> {
        self.read_only(key, origin, text, context, cancel, None).await
    }

    /// The same, taking only the acts `only` names (the closed window, docs/plans/audio-interface-2.md, «К2»): a
    /// phrase read as another act — a new thing, conversation, the door — is not acted on and not remembered: None.
    pub async fn read_only(
        &self,
        key: &str,
        origin: Origin,
        text: &str,
        context: DialogContext,
        cancel: CancellationToken,
        only: Option<&[Act]>,
    ) -> Option<Read> {
        let (layer, dialog) = (self.layer.upgrade()?, self.dialog.upgrade()?);
        let device = origin.device.clone();
        let instructions = layer.reading_instructions(&device);
        // On the seat «Чутьё» (docs/plans/works-context.md, 05.12): the model the person put there — in the cloud, or
        // a local one with no internet — and not the chat's own choice; its deals show as «Чутьё»'s.
        let mut context = context;
        context.seat = Some(crate::router::Seat::Sense);
        context.model = None;
        let choice = match dialog.decide(key, text, context, cancel, vec![read_tool()], Some(instructions)).await {
            Ok(choice) => choice,
            Err(error) => {
                tracing::warn!(target: "talk", "the reader could not read a phrase on {device}: {error:#}");
                return None;
            }
        };
        let Some(reading) = reading_of(&choice.text, &choice.calls) else {
            tracing::info!(target: "talk", "the reader read nothing on {device}: the brain answers");
            return None;
        };
        tracing::info!(target: "talk", "read on {device}: {:?}", reading.act);
        if only.is_some_and(|only| !only.contains(&reading.act)) {
            tracing::info!(target: "talk", "the window on {device} does not take {:?}", reading.act);
            return None;
        }
        let heard = layer.heard_of(&device, text, reading)?;
        // The way out (docs/plans/home-search.md): no work fits the act — the conversation answers, with `find`.
        if layer.misses_its_work(&device, &heard) {
            tracing::info!(target: "talk", "read on {device}: no work fits the act, the conversation answers");
            return None;
        }
        let since = now_ms();
        let said = self.rules.act(heard, origin).await?;
        // The history keeps the work's line, not the phrase (change 2).
        let kept = layer.fact_since(&device, since);
        dialog.remember(key, text, kept.as_deref().unwrap_or(&said), AnsweredBy::Skill, None);
        let listen = said.trim_end().ends_with('?');
        Some(Read { said, listen })
    }
}

impl TalkLayer {
    /// Whether an act the reader read needs a work no work of the device fits: showing, the desk, what was done, how
    /// a named thing goes. Such a phrase is about something else — an agent's work of yesterday, a thing on another
    /// device, an app — and the conversation, which can look in the home's past (`find`), answers it instead of «Сейчас
    /// в работе ничего нет» (the hand check of 01.12). A bare «как там?» with nothing in work stays the layer's.
    pub(super) fn misses_its_work(&self, device: &str, heard: &Heard) -> bool {
        let thing = match heard {
            Heard::Show { thing } | Heard::Desk { thing } => thing.as_deref(),
            Heard::Status { thing: Some(thing) } => Some(thing.as_str()),
            Heard::Details => None,
            _ => return false,
        };
        matches!(self.find(device, thing), Found::None | Found::Thing(..))
    }

    /// Whether a phrase on a device is about the works: read before the talk. The desk's apps by name do not count —
    /// «какая погода» is not about the app «Погода».
    pub fn wants_reading(&self, device: &str, text: &str) -> bool {
        if self.door.is_open(device) || self.asked.open(device).is_some() {
            return true;
        }
        let now = now_ms();
        // A work going on here makes every phrase here worth reading; another device's does not — its talk would
        // wait for one more model call. A phrase that names a work by its title is read wherever it began (Н2).
        let works = self.home_works(device);
        let here = works.iter().filter(|work| work.device() == device);
        if here.into_iter().any(|work| work.going() || now.saturating_sub(work.updated_at) < READ_WINDOW_MS) {
            return true;
        }
        let normalized = crate::skills::text::normalize(text);
        let rules = &pack::of(self.lang(device)).work.rules;
        if normalized.split_whitespace().any(|word| rules.things.iter().any(|(thing, _)| *thing == word)) {
            return true;
        }
        let wanted = stems(text);
        if !wanted.is_empty() && works.iter().any(|work| alike(&stems(&work.title), &wanted)) {
            return true;
        }
        // Any work system by its name, whatever is connected — none, one or several: Claude Code run by hand, bb,
        // T3 Code, an agent of its own («попроси Гермеса …», «как там клод код»; docs/plans/works-context.md). The
        // names are the systems' cards', not ours.
        if self.systems().is_some_and(|systems| systems.said_in(text).is_some()) {
            return true;
        }
        // A work folder by its word («в папке…») or by its name, while there are folders to work in.
        let cues = pack::of(self.lang(device)).work.folder.cues;
        let folders = self.folder_names();
        !folders.is_empty()
            && (normalized.split_whitespace().any(|word| cues.iter().any(|cue| word.starts_with(cue)))
                || folders.iter().any(|name| alike(&stems(name), &wanted)))
    }

    /// The apps that are on with tools for the brain, as the reader names them: «3D-модели» (model_3d_order, …).
    fn apps_with_tools(&self) -> Vec<String> {
        let apps = self.desk.get().map(|desk| desk()).unwrap_or_default();
        apps.into_iter()
            .filter(|app| !app.tools.is_empty())
            .take(READER_APPS)
            .map(|app| {
                format!("«{}» ({})", app.title, app.tools.iter().take(6).cloned().collect::<Vec<_>>().join(", "))
            })
            .collect()
    }

    /// The reader's instructions for a device: the acts, and what waits there — the open door, a question.
    fn reading_instructions(&self, device: &str) -> String {
        let mut text = INSTRUCTIONS.to_string();
        let folders = self.folder_names();
        if !folders.is_empty() {
            let names: Vec<String> = folders.iter().map(|name| format!("«{name}»")).collect();
            text.push_str(&format!(
                "\n- folder — they want a coding agent to do a task in a work folder (code, a site, a repository): \
                 «в папке Сайт поправь опечатку». `text`: the task; `folder`: the folder's name as said; `agent`: \
                 the agent if they named one. The work folders: {}.",
                names.join(", ")
            ));
        }
        let agents = self.systems().map(|systems| systems.anywhere()).unwrap_or_default();
        if !agents.is_empty() {
            let names: Vec<String> = agents
                .iter()
                .map(|(title, names)| match names.iter().find(|name| *name != title) {
                    Some(name) => format!("«{title}» ({name})"),
                    None => format!("«{title}»"),
                })
                .collect();
            text.push_str(&format!(
                "\n- agent — they ask a connected agent to do something: «попроси Гермеса сравнить три ноутбука». \
                 `text`: the task; `agent`: its name as said. The agents: {}.",
                names.join(", ")
            ));
        }
        // An app with tools of its own does its wish in the conversation: «сделай 3D-модель кружки» is the app
        // «3D-модели», not a new widget (the hand check of 03.12 — the workshop got two drafts of it).
        let apps = self.apps_with_tools();
        if !apps.is_empty() {
            text.push_str(&format!(
                "\n- talk too: a wish that one of the home's apps does with its own tools — the conversation calls the \
                 app; it is never `new`, even with a verb of making. The apps and their tools: {}.",
                apps.join("; ")
            ));
        }
        if self.door.is_open(device) {
            text.push_str(
                "\nThe workshop is open: a wish that is not about the thing being made is a new thing, unless an app \
                 above does it.",
            );
        }
        if let Some(question) = self.asked.open(device) {
            let asked = question.pending.and_then(|pending| pending.question).or_else(|| {
                self.works.get(&question.work).and_then(|work| work.question.map(|question| question.text))
            });
            match asked {
                Some(asked) => text.push_str(&format!("\nA question waits for its answer: «{asked}».")),
                None => text.push_str("\nA question about a work waits for its answer."),
            }
            if question.kind == Kind::Wake {
                text.push_str(
                    "\nIt asks whether to wake a sleeping computer over the home network: any agreement («давай», \
                     «буди», «ага», «конечно») is `answer` yes; a refusal («не надо», «я сам», «потом») is no; anything \
                     else is what it is.",
                );
            }
            if question.kind == Kind::Project {
                text.push_str(
                    "\nIt asks whether to work in a project folder found by itself: any agreement is `answer` yes and \
                     begins the work that waited; a refusal is no and the folder is not offered again.",
                );
            }
            if question.kind == Kind::Extra {
                text.push_str(
                    "\nIt asks whether to add anything to the thing being made: «нет», «не надо», «ничего», «так \
                     оставь» are `answer` no — the work goes on; something to add is add; stop only in words of \
                     stopping.",
                );
            }
        }
        text
    }

    /// What the layer hears in a reading: None — conversation, or an answer when nothing is asked.
    pub(super) fn heard_of(&self, device: &str, phrase: &str, reading: Reading) -> Option<Heard> {
        let filled =
            |value: Option<String>| value.map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        let thing = filled(reading.thing);
        let text = filled(reading.text).unwrap_or_else(|| phrase.trim().to_string());
        // To «Что-то ещё добавить?» a model's «stop» stands only on words of stopping: «нет, не надо» is the answer
        // «nothing to add» (owner 20.11).
        if reading.act == Act::Stop {
            if let Some(question) = self.asked.open(device).filter(|question| question.kind == Kind::Extra) {
                let normalized = crate::skills::text::normalize(phrase);
                let answer = super::ready::extra_answer(pack::of(self.lang(device)), &normalized)?;
                if answer != Answer::Drop {
                    return Some(Heard::Answer { work: question.work, question: Kind::Extra, again: false, answer });
                }
            }
        }
        Some(match reading.act {
            Act::New => Heard::Start {
                face: filled(reading.face).as_deref().and_then(Face::parse),
                ask: text,
                title: filled(reading.title),
            },
            Act::Folder => Heard::Folder { ask: text, folder: filled(reading.folder), agent: filled(reading.agent) },
            // An agent of its own takes the task with no folder (folder.rs, `start_folder_said`).
            Act::Agent => Heard::Folder { ask: text, folder: None, agent: filled(reading.agent) },
            Act::Add => Heard::Add { text, thing },
            Act::Status => Heard::Status { thing },
            Act::Show => Heard::Show { thing },
            Act::Desk => Heard::Desk { thing },
            Act::Details => Heard::Details,
            Act::Stop => Heard::Stop { thing },
            Act::Open => Heard::DoorOpen,
            Act::Close => Heard::DoorClose,
            Act::Noise => Heard::Noise,
            Act::Answer => {
                let question = self.asked.open(device)?;
                let answer = match filled(reading.answer)?.as_str() {
                    "yes" => Answer::Yes,
                    "fit" => Answer::Fit,
                    "no" => Answer::No,
                    "park" => Answer::Park,
                    "details" => Answer::Details,
                    "drop" => Answer::Drop,
                    "new" => Answer::New,
                    "edit" => Answer::Edit,
                    "first" => Answer::Choice(0),
                    "second" => Answer::Choice(1),
                    "third" => Answer::Choice(2),
                    "last" => Answer::Choice(usize::MAX),
                    "redo" => Answer::Redo { text },
                    "wait" if question.kind == super::asked::Kind::Wait => Answer::Wait,
                    "stop" if matches!(question.kind, super::asked::Kind::Wait | super::asked::Kind::Budget) => {
                        Answer::Stop
                    }
                    "raise" if question.kind == super::asked::Kind::Budget => Answer::Raise,
                    _ => return None,
                };
                Heard::Answer { work: question.work, question: question.kind, again: question.again, answer }
            }
            Act::Talk => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::talk::asked::Kind;
    use crate::talk::origin::{Activator, COMPUTER};
    use crate::talk::works::{NewWork, APP};
    use serde_json::{Map, Value};

    fn choice(text: &str, call: Option<Value>) -> Option<Reading> {
        let calls: Vec<ToolCall> = call
            .map(|input| ToolCall {
                id: "r1".into(),
                name: READ.into(),
                input: input.as_object().cloned().unwrap_or_else(Map::new),
                error: None,
            })
            .into_iter()
            .collect();
        reading_of(text, &calls)
    }

    #[test]
    fn reads_the_call_or_the_same_json_in_words_and_nothing_else() {
        assert_eq!(
            choice("", Some(json!({ "act": "add", "thing": "р1", "text": "слова покрупнее" }))),
            Some(Reading {
                act: Act::Add,
                thing: Some("р1".into()),
                text: Some("слова покрупнее".into()),
                title: None,
                face: None,
                answer: None,
                folder: None,
                agent: None,
            })
        );
        assert_eq!(choice("Вот: {\"act\": \"close\"}", None).map(|reading| reading.act), Some(Act::Close));
        assert_eq!(choice("Готово: слова теперь крупнее.", None), None, "words are no reading");
        assert_eq!(choice("", Some(json!({ "act": "dance" }))), None, "an act it does not know");
    }

    fn work(layer: &TalkLayer, title: &str) -> String {
        layer
            .works
            .create(NewWork {
                kind: APP,
                face: Some(Face::Widget),
                executor: "workshop".into(),
                target: Some("widget-1".into()),
                title: title.into(),
                brief: "испанские слова дня".into(),
                origin: Origin::computer(Activator::Button),
                again: false,
            })
            .id
    }

    /// The hand check of 03.12: «сделай 3D-модель кружки» on the computer after a widget went to the workshop as a
    /// new widget, twice. The reader is told which apps do wishes with their own tools; an app without tools is not
    /// named, and the open door's rule gives way to them.
    #[test]
    fn the_reader_knows_the_apps_that_do_wishes_with_their_own_tools() {
        let layer = TalkLayer::new(None, EventBus::new());
        assert!(!layer.reading_instructions(COMPUTER).contains("The apps and their tools"), "no apps, no line");
        layer.set_desk(Arc::new(|| {
            vec![
                crate::talk::layer::DeskApp {
                    id: "p-549df03648cf".into(),
                    title: "3D-модели".into(),
                    turbo: false,
                    tools: vec!["model_3d_order".into(), "model_3d_show".into()],
                },
                crate::talk::layer::DeskApp {
                    id: "clock".into(), title: "Часы".into(), turbo: false, tools: vec![]
                },
            ]
        }));
        layer.door.open(COMPUTER);
        let text = layer.reading_instructions(COMPUTER);
        assert!(text.contains("«3D-модели» (model_3d_order, model_3d_show)"), "{text}");
        assert!(!text.contains("«Часы»"), "{text}");
        assert!(text.contains("never `new`"), "{text}");
        assert!(text.contains("«подбери отель»"), "{text}");
        assert!(text.contains("unless an app above does it"), "{text}");
    }

    /// The hand check of 01.12: «посмотри, что агент нашёл» read as details with no work in focus went to «Сейчас в
    /// работе ничего нет». An act that needs a work none fits goes to the conversation, which can look in the past.
    #[test]
    fn an_act_that_needs_a_work_none_fits_goes_to_the_conversation() {
        let layer = TalkLayer::new(None, EventBus::new());
        assert!(layer.misses_its_work(COMPUTER, &Heard::Details));
        assert!(layer.misses_its_work(COMPUTER, &Heard::Show { thing: None }));
        assert!(layer.misses_its_work(COMPUTER, &Heard::Desk { thing: Some("платы".into()) }));
        assert!(layer.misses_its_work(COMPUTER, &Heard::Status { thing: Some("поиск на Лазаде".into()) }));
        assert!(
            !layer.misses_its_work(COMPUTER, &Heard::Status { thing: None }),
            "a bare «как там?» stays the layer's"
        );
        assert!(!layer.misses_its_work(COMPUTER, &Heard::Stop { thing: None }));
        work(&layer, "Испанский: слова дня");
        assert!(!layer.misses_its_work(COMPUTER, &Heard::Details), "the work in focus");
        assert!(!layer.misses_its_work(COMPUTER, &Heard::Show { thing: Some("испанский".into()) }));
        assert!(layer.misses_its_work("kitchen", &Heard::Details), "another device's work is no focus here");
    }

    /// The phrases of 14.11 that went wrong: each is read when the device is in the works' context, and only then.
    #[test]
    fn a_phrase_is_read_in_the_works_context_and_conversation_is_not() {
        let layer = TalkLayer::new(None, EventBus::new());
        assert!(!layer.wants_reading(COMPUTER, "Который час?"), "nothing goes on: the brain answers");
        assert!(!layer.wants_reading(COMPUTER, "Какая погода завтра?"));
        assert!(layer.wants_reading(COMPUTER, "Виджет с курсом доллара."), "a word of things");
        assert!(layer.wants_reading(COMPUTER, "Можешь поправить плагин и сделать его более красивым?"));
        assert!(!layer.wants_reading(COMPUTER, "Сделай так, чтобы музыка замолчала."), "a command, not a thing");
        assert!(!layer.wants_reading(COMPUTER, "Поставь таймер."));
        layer.door.open(COMPUTER);
        assert!(layer.wants_reading(COMPUTER, "Ос."), "the open door: every phrase");
        layer.door.close(COMPUTER);
        work(&layer, "Испанский: слова дня");
        assert!(layer.wants_reading(COMPUTER, "Они что-то крупнее не стали."), "a work goes on");
        assert!(!layer.wants_reading("kitchen", "Они что-то крупнее не стали."), "another device's work");
    }

    #[test]
    fn a_reading_is_what_the_rules_hear_and_conversation_is_none() {
        let layer = TalkLayer::new(None, EventBus::new());
        let read = |act: Act| Reading {
            act,
            thing: None,
            text: None,
            title: None,
            face: None,
            answer: None,
            folder: None,
            agent: None,
        };
        let new = Reading {
            text: Some("виджет с курсом доллара к рублю".into()),
            title: Some("Курс доллара".into()),
            ..read(Act::New)
        };
        assert_eq!(
            layer.heard_of(COMPUTER, "Виджет с курсом доллара.", new),
            Some(Heard::Start {
                face: None,
                ask: "виджет с курсом доллара к рублю".into(),
                title: Some("Курс доллара".into())
            })
        );
        let add =
            Reading { thing: Some("р1".into()), text: Some("слова покрупнее".into()), ..read(Act::Add) };
        assert_eq!(
            layer.heard_of(COMPUTER, "Сделай в испанском слова покрупнее", add),
            Some(Heard::Add { text: "слова покрупнее".into(), thing: Some("р1".into()) })
        );
        assert_eq!(layer.heard_of(COMPUTER, "Выйди из режима мастерской", read(Act::Close)), Some(Heard::DoorClose));
        assert_eq!(layer.heard_of(COMPUTER, "Ос", read(Act::Noise)), Some(Heard::Noise));
        assert_eq!(layer.heard_of(COMPUTER, "Спасибо", read(Act::Talk)), None);
        // A work for an agent in a work folder (router-and-works, stage 5): the task, the folder and the agent said.
        let folder = Reading {
            text: Some("поправь опечатку в README".into()),
            folder: Some(" Сайт ".into()),
            agent: Some(String::new()),
            ..read(Act::Folder)
        };
        assert_eq!(
            layer.heard_of(COMPUTER, "В папке Сайт поправь опечатку в README", folder),
            Some(Heard::Folder {
                ask: "поправь опечатку в README".into(), folder: Some("Сайт".into()), agent: None
            })
        );
        let yes = Reading { answer: Some("yes".into()), ..read(Act::Answer) };
        assert_eq!(layer.heard_of(COMPUTER, "Давай", yes.clone()), None, "nothing asked: not an answer");
        let id = work(&layer, "Часы");
        layer.asked.ask(COMPUTER, &id, Kind::Ready, false);
        assert_eq!(
            layer.heard_of(COMPUTER, "Давай", yes),
            Some(Heard::Answer { work: id, question: Kind::Ready, again: false, answer: Answer::Yes })
        );
    }
}
