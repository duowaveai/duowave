//! The reader (docs/plans/audio-interface.md, «Доводка после проверки руками 14.11», 1): a phrase about the works is
//! read into an act before any conversation, and the layer does and says it. The model on the seat «Чутьё» reads it
//! (since 05.12, docs/plans/works-context.md; the brain's model before) — one call of
//! the tool `read`, nothing said — and the act is the rules' `Heard`. Asked in words, a model got «Готово: слова
//! теперь крупнее» out of «сделай в испанском слова покрупнее» without a call (live 14.11); read first, the same
//! phrase is a new version of the thing, and «Ос» a scrap of speech. A wish for something new is no act of the reader:
//! the conversation gives it to the home's agent (docs/plans/agent-first.md).
//!
//! A phrase is read when the device is in the works' context: the layer asked a question, a work goes on or was talked
//! about in the last `READ_WINDOW_MS`, or the phrase names a work of the device or a work system. Else — and when the model reads it as conversation — the brain answers as before,
//! with the works' tools. A model that answers the call in words gets its
//! JSON read all the same: some servers do not hold a model to a tool. An act that needs a work no work of the device
//! fits (show, desk…) goes to the conversation too, where the model can look in the home's past
//! (docs/plans/home-search.md, «The way out of the reader»); so does `details` always: the face has the results and
//! `work_open` (the hand check of 11.12, finding 12). What the layer said is kept in the history as said.
//!
//! The reader decides with the device's picture (talk/recent.rs) in its prompt's tail beside «Сейчас»: the works going,
//! the results said here lately with their items' names, the question open, what each recent phrase began. In the open
//! window (`read_in` with `window`, stage 4 of docs/plans/agent-first-decisions.md) it also says whether the phrase is
//! said to the home at all: `noise` lets go of it.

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
    Add,
    Status,
    Show,
    Desk,
    Details,
    Stop,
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
    pub answer: Option<String>,
    /// `noise`: the model's best guess of what a misheard request meant, as a question to ask back in the person's
    /// language (the hand check of 11.12, V2).
    #[serde(default)]
    pub guess: Option<String>,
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
                    "enum": ["add", "status", "show", "desk", "details", "stop", "answer", "noise", "talk"]
                },
                "thing": { "type": "string", "description": "The thing it is about, by its id as «Сейчас» or the picture shows it: a work's label ([р3]) or the id of an app that is on ([weather]); its name only when it has neither. add always names it: words for no thing you can name are talk." },
                "text": { "type": "string", "description": "add: what to add or change." },
                "guess": { "type": "string", "description": "noise: when it may be a request heard wrong, your best guess of what was meant, as a short question back in the person's language; none when it means nothing." },
                "answer": { "type": "string", "enum": ["yes", "fit", "no", "park", "details", "redo", "drop", "new", "edit", "first", "second", "third", "last", "wait", "stop", "raise"], "description": "answer: the person's answer to the question waiting; to «change it, or make a new one?» — edit or new; to «which one?» — first, second, third or last as they were named; to «wait or stop?» — wait or stop; to «the budget is used up: add more or stop?» — raise or stop." }
            },
            "required": ["act"],
            "additionalProperties": false
        }),
    }
}

/// What the reader is told before it reads.
const INSTRUCTIONS: &str = "Read the person's last phrase first. Do not answer it in words: call `read` once.
- add — words that change what a work makes: they add to its thing or want it changed, its look too, and the \
phrase is about that thing: it names it or goes on with what was just said of it. Words for a thing being made go \
into that same work; a thing that is ready or already on the desk gets a new version. Anything else the phrase asks \
for is not add, whatever goes on — a new thing built from a work's result too: that is new talk, which the \
conversation starts as a new work that continues the old one.
- status — how a thing goes, whether it is ready («как там виджет?», «делаешь?»). show — open it to try on. desk — put \
it on the desk. details — what was done, what it found, how it ended, its result. stop — stop its work: only when they ask in so many words to stop, cancel or not make it («останови», «отмени», «не делай»); a «нет» or «не надо» alone is never stop.
- answer — the answer to the question waiting for one (below), in `answer`.
- noise — a scrap of speech, a lone word or a sound that says nothing to do («Ос», «Виджут»). A phrase heard by ear \
may be a request misheard: read it against the names of the home's things first; still unclear, it is noise with \
`guess`.
- talk — anything else: a question, chat, thanks, a command for the home or its memory, a watch or a check on a \
schedule. A question about something done or said before that «Сейчас» does not list (yesterday's search, an agent's \
work that ended) is talk too: the conversation looks in the home's past.
A wish for something new — a thing to make, a task, a search, a thing built from a result — is talk too: the \
conversation gives it to the home's agent.";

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

/// What the reader did: the layer's phrase, whether it asks (the station listens after it), and the act read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub said: String,
    pub listen: bool,
    pub act: Act,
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
        match self.read_in(key, origin, text, context, cancel, false).await {
            Verdict::Did(read) => Some(read),
            _ => None,
        }
    }

    /// The same, for a phrase of the open window (`window`, stage 4 of docs/plans/agent-first-decisions.md): the
    /// model is told the phrase came without the wake word and decides with the device's picture (talk/recent.rs, in
    /// the prompt beside «Сейчас») whether it is said to the home — an act on a work, or the conversation's (the face
    /// with the hot result) — or not (`noise`): no list of acts the window takes.
    pub async fn read_in(
        &self,
        key: &str,
        origin: Origin,
        text: &str,
        context: DialogContext,
        cancel: CancellationToken,
        window: bool,
    ) -> Verdict {
        let (Some(layer), Some(dialog)) = (self.layer.upgrade(), self.dialog.upgrade()) else { return Verdict::Unread };
        let device = origin.device.clone();
        let mut instructions = layer.reading_instructions(&device);
        if window {
            instructions.push_str(&window_part(&layer));
        }
        // On the seat «Чутьё» (docs/plans/works-context.md, 05.12): the model the person put there — in the cloud, or
        // a local one with no internet — and not the chat's own choice; its deals show as «Чутьё»'s.
        let mut context = context;
        context.seat = Some(crate::router::Seat::Sense);
        context.model = None;
        let choice = match dialog.decide(key, text, context, cancel, vec![read_tool()], Some(instructions)).await {
            Ok(choice) => choice,
            Err(error) => {
                tracing::warn!(target: "talk", "the reader could not read a phrase on {device}: {error:#}");
                return Verdict::Unread;
            }
        };
        let Some(reading) = reading_of(&choice.text, &choice.calls) else {
            tracing::info!(target: "talk", "the reader read nothing on {device}: the brain answers");
            return Verdict::Unread;
        };
        tracing::info!(target: "talk", "read on {device}: {:?}", reading.act);
        // In the window `noise` is a phrase not said to the home: nobody answers it, nothing keeps it.
        if window && reading.act == Act::Noise {
            return Verdict::Noise;
        }
        let act = reading.act;
        let Some(heard) = layer.heard_of(&device, text, reading) else { return Verdict::Talk };
        let adds = matches!(heard, Heard::Add { .. });
        // The way out (docs/plans/home-search.md): no work fits the act, or it asks for a result — the conversation
        // answers, with the picture, `work_open` and `find`.
        if layer.misses_its_work(&device, &heard) {
            tracing::info!(target: "talk", "read on {device}: {act:?} is the conversation's, the face answers");
            return Verdict::Talk;
        }
        let since = now_ms();
        let Some(said) = self.rules.act(heard, origin.clone()).await else { return Verdict::Talk };
        // Where its words went (stage 5 of docs/plans/agent-first-decisions.md): the work the addition touched.
        if let Some(work) = layer.touched_since(&device, since).filter(|_| adds) {
            layer.picked(&origin, text, super::address::Pick::work("reader", &work));
        }
        // The history keeps the pair as it was said: the phrase and the layer's words to it. A line of the work the act
        // touched, which nobody said, is no answer (the hand check of 11.12, finding 12: another work's status line
        // stood as the answer, marked as real data); the works themselves reach the face through its picture.
        dialog.remember(key, text, &said, AnsweredBy::Skill, None);
        let listen = said.trim_end().ends_with('?');
        Verdict::Did(Read { said, listen, act })
    }
}

/// What the reader made of a phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// An act on the works: the layer did and said it.
    Did(Read),
    /// Conversation: the face answers.
    Talk,
    /// In the window: not said to the home (talk in the room, the TV, a scrap).
    Noise,
    /// Nothing readable: no model, it failed, or it answered nothing the reader knows.
    Unread,
}

/// What the reader is told of a phrase of the open window.
const WINDOW: &str =
    "\nThis phrase was heard in the open window: right after the home spoke here, without the wake word \
or the button. People in the room may be talking to each other, or a TV. Decide with «Recent on this device» (above) \
whether it is said to the home. Said to the home — the answer to the question waiting, words or a question about \
what was just said here or its items, words for a work going — read it as any other: talk for a question the \
conversation answers (it has the result said last whole). Not said to the home, a scrap, or a new wish with no tie to \
what was just said (new things begin with the wake word or the button): noise.";

/// What the open window adds to the reader's instructions: how to read a phrase heard in it, and this home's phrases
/// it read as noise and the person then said again (stage 7 of docs/plans/agent-first-decisions.md) — only those
/// «Чутьё учится» applied, about 600 characters at most.
fn window_part(layer: &TalkLayer) -> String {
    let examples = layer.settings().and_then(|settings| crate::sleep::sense_lessons::window_examples(settings));
    format!("{WINDOW}{}", examples.unwrap_or_default())
}

impl TalkLayer {
    /// Whether an act the reader read needs a work no work of the device fits: showing, the desk, how a named thing
    /// goes. Such a phrase is about something else — an agent's work of yesterday, a thing on another device, an app —
    /// and the conversation, which can look in the home's past (`find`), answers it instead of «Сейчас в работе ничего
    /// нет» (the hand check of 01.12). A bare «как там?» with nothing in work stays the layer's.
    ///
    /// What was done, what it found, its result (`details`) is always the conversation's: the face has the results in
    /// its picture and opens any work whole with `work_open`, while the layer's act names no work and would take the
    /// one in focus (the hand check of 11.12, finding 12: «расскажи больше о втором» got «Подробностей нет.» of a
    /// session going outside).
    ///
    /// The rule is the layer's own: every act it would refuse for want of a work — words to add, stopping, watching
    /// too — is the conversation's, whose picture holds the home's other things (its timers and reminders, devices,
    /// apps) and their tools. Only the bare «как там?» keeps the layer's «nothing in work» (the stage check of 11.12:
    /// «напомни купить хлеб завтра в 10», read as words for a work while one was going, got «Сейчас в работе ничего
    /// нет.» and no reminder; finding 31 was the same for the face's own tools).
    pub(super) fn misses_its_work(&self, device: &str, heard: &Heard) -> bool {
        // Words for a thing on the desk begin its new version: a thing found is the layer's for `add` alone.
        let (thing, a_thing_will_do) = match heard {
            Heard::Add { thing, .. } => (thing.as_deref(), true),
            Heard::Show { thing }
            | Heard::Desk { thing }
            | Heard::Stop { thing }
            | Heard::Watch { thing }
            | Heard::Unwatch { thing } => (thing.as_deref(), false),
            Heard::Status { thing: Some(thing) } => (Some(thing.as_str()), false),
            Heard::Details => return true,
            _ => return false,
        };
        match self.find(device, thing) {
            Found::None => true,
            Found::Thing(..) => !a_thing_will_do,
            // Words for a work that takes none (a session its system only watches) are no act on it: the phrase goes
            // where it would without that work, to the conversation (the re-check of 11.12, N44: «составь список …»
            // read as words for an outside Claude Code session was refused there, yet «Добавлю» was said).
            Found::One(work) if a_thing_will_do => !self.takes_words(&work),
            Found::One(_) | Found::Many(_) | Found::Gone(_) => false,
        }
    }

    /// Whether a phrase on a device is about the works: read before the talk. The desk's apps by name do not count —
    /// «какая погода» is not about the app «Погода».
    pub fn wants_reading(&self, device: &str, text: &str) -> bool {
        if self.asked.open(device).is_some() {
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
        false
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

    /// The reader's instructions for a device: the acts, and what waits there — a question.
    fn reading_instructions(&self, device: &str) -> String {
        let mut text = INSTRUCTIONS.to_string();
        // An app with tools of its own does its wish in the conversation: «сделай 3D-модель кружки» is the app
        // «3D-модели», not a new widget (the hand check of 03.12 — the workshop got two drafts of it).
        let apps = self.apps_with_tools();
        if !apps.is_empty() {
            text.push_str(&format!(
                "\n- talk too: a wish that one of the home's apps does with its own tools — the conversation calls the \
                 app, even with a verb of making. The apps and their tools: {}.",
                apps.join("; ")
            ));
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
            // Words go only to the work they are about (stage 5 of docs/plans/agent-first-decisions.md): one named, or
            // the one the question waiting here is about. Named by none, the conversation answers: the face names its
            // work or asks — never the one in focus.
            Act::Add => {
                let asked = self.asked.open(device).map(|question| question.work).filter(|work| !work.is_empty());
                Heard::Add { text, thing: Some(thing.or(asked)?) }
            }
            Act::Status => Heard::Status { thing },
            Act::Show => Heard::Show { thing },
            Act::Desk => Heard::Desk { thing },
            Act::Details => Heard::Details,
            Act::Stop => Heard::Stop { thing },
            Act::Noise => Heard::Noise { guess: filled(reading.guess) },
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
    use crate::talk::works::Face;
    use crate::talk::works::{NewWork, APP};
    use serde_json::{Map, Value};

    fn choice(text: &str, call: Option<Value>) -> Option<Reading> {
        let calls: Vec<ToolCall> = call
            .map(|input| ToolCall {
                id: "r1".into(),
                name: READ.into(),
                input: input.as_object().cloned().unwrap_or_else(Map::new),
                error: None,
                written: None,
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
                answer: None,
                guess: None,
            })
        );
        assert_eq!(choice("Вот: {\"act\": \"stop\"}", None).map(|reading| reading.act), Some(Act::Stop));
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
    /// named.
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
        let text = layer.reading_instructions(COMPUTER);
        assert!(text.contains("«3D-модели» (model_3d_order, model_3d_show)"), "{text}");
        assert!(!text.contains("«Часы»"), "{text}");
        assert!(text.contains("the conversation gives it to the"), "{text}");
        // The hand check of 11.12, finding 11: `add` is told by what it changes, not by a list of verbs; a new thing
        // built from a result is new talk, a new work that continues the old one.
        assert!(text.contains("add — words that change what a work makes"), "{text}");
        assert!(text.contains("a new thing built from a work's result too: that is new talk"), "{text}");
        assert!(!text.contains("«поставь…»"), "{text}");
    }

    /// The hand check of 01.12: «посмотри, что агент нашёл» read as details with no work in focus went to «Сейчас в
    /// работе ничего нет». An act that needs a work none fits goes to the conversation, which can look in the past;
    /// `details` goes there whatever is in focus (the hand check of 11.12, finding 12).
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
        // The stage check of 11.12: words or a stop no work fits are the conversation's — a reminder, a timer, a
        // device — not «Сейчас в работе ничего нет».
        assert!(layer.misses_its_work(COMPUTER, &Heard::Stop { thing: None }), "«отмени напоминание»");
        assert!(layer.misses_its_work(
            COMPUTER,
            &Heard::Add {
                text: "напомни купить хлеб завтра в 10".into(), thing: Some("хлеб".into())
            }
        ));
        assert!(layer.misses_its_work(COMPUTER, &Heard::Watch { thing: None }));
        work(&layer, "Испанский: слова дня");
        assert!(!layer.misses_its_work(COMPUTER, &Heard::Stop { thing: None }), "stops the work in focus");
        assert!(!layer
            .misses_its_work(COMPUTER, &Heard::Add { text: "и покрупнее".into(), thing: Some("испанский".into()) }));
        assert!(layer.misses_its_work(COMPUTER, &Heard::Details), "a result is the face's, a work in focus or not");
        assert!(!layer.misses_its_work(COMPUTER, &Heard::Show { thing: Some("испанский".into()) }));
        assert!(!layer.misses_its_work(COMPUTER, &Heard::Status { thing: None }), "how the work in focus goes");
    }

    /// The phrases of 14.11 that went wrong: each is read when the device is in the works' context, and only then.
    #[test]
    fn a_phrase_is_read_in_the_works_context_and_conversation_is_not() {
        let layer = TalkLayer::new(None, EventBus::new());
        assert!(!layer.wants_reading(COMPUTER, "Который час?"), "nothing goes on: the brain answers");
        assert!(!layer.wants_reading(COMPUTER, "Какая погода завтра?"));
        assert!(!layer.wants_reading(COMPUTER, "Виджет с курсом доллара."), "a wish is the agent's, not read");
        assert!(!layer.wants_reading(COMPUTER, "Поставь таймер."));
        work(&layer, "Испанский: слова дня");
        assert!(layer.wants_reading(COMPUTER, "Они что-то крупнее не стали."), "a work goes on");
        assert!(!layer.wants_reading("kitchen", "Они что-то крупнее не стали."), "another device's work");
    }

    /// The window's examples go into the reader's instructions while «Чутьё учится» is on and they are applied.
    #[test]
    fn the_window_reads_this_homes_examples_when_applied() {
        use crate::sleep::sense_lessons::{Example, Lessons, Part, State, SENSE_FOUND, SENSE_LESSONS};
        let layer = TalkLayer::new(None, EventBus::new());
        assert_eq!(window_part(&layer), WINDOW, "no settings: the code's words");
        let settings =
            Arc::new(crate::settings::SettingsService::new(Arc::new(crate::storage::Db::memory()), EventBus::new()));
        layer.keep_words_in(settings.clone());
        let example = |state: State| Example {
            id: "x-1".into(),
            part: Part::Window,
            said: "добавь ещё хлеб в список".into(),
            right: "take".into(),
            why: "again".into(),
            at: 1,
            night: "n1".into(),
            state,
        };
        settings
            .set(&SENSE_FOUND, &Lessons { examples: vec![example(State::Proposed)], ..Lessons::default() }, None)
            .unwrap();
        settings.set(&SENSE_LESSONS, &true, None).unwrap();
        assert_eq!(window_part(&layer), WINDOW, "a proposal is not used");
        settings
            .set(&SENSE_FOUND, &Lessons { examples: vec![example(State::Applied)], ..Lessons::default() }, None)
            .unwrap();
        let part = window_part(&layer);
        assert!(part.starts_with(WINDOW) && part.ends_with("\n- «добавь ещё хлеб в список»"), "{part}");
        settings.set(&SENSE_LESSONS, &false, None).unwrap();
        assert_eq!(window_part(&layer), WINDOW, "the part off");
    }

    #[test]
    fn a_reading_is_what_the_rules_hear_and_conversation_is_none() {
        let layer = TalkLayer::new(None, EventBus::new());
        let read = |act: Act| Reading { act, thing: None, text: None, answer: None, guess: None };
        let add =
            Reading { thing: Some("р1".into()), text: Some("слова покрупнее".into()), ..read(Act::Add) };
        assert_eq!(
            layer.heard_of(COMPUTER, "Сделай в испанском слова покрупнее", add),
            Some(Heard::Add { text: "слова покрупнее".into(), thing: Some("р1".into()) })
        );
        // Stage 5 of docs/plans/agent-first-decisions.md: an addition that names no work goes to the conversation,
        // unless the question waiting here is about one.
        let unnamed = Reading { text: Some("слова покрупнее".into()), ..read(Act::Add) };
        assert_eq!(layer.heard_of(COMPUTER, "Слова покрупнее", unnamed.clone()), None, "no work named: talk");
        let extra = work(&layer, "Испанский: слова дня");
        layer.asked.ask(COMPUTER, &extra, Kind::Extra, false);
        assert_eq!(
            layer.heard_of(COMPUTER, "Слова покрупнее", unnamed),
            Some(Heard::Add { text: "слова покрупнее".into(), thing: Some(extra) }),
            "the question's work"
        );
        layer.asked.answered(COMPUTER);
        assert_eq!(layer.heard_of(COMPUTER, "Ос", read(Act::Noise)), Some(Heard::Noise { guess: None }));
        // The hand check of 11.12, V2: a misheard request is asked back with the model's own guess.
        let guessed = Reading { guess: Some(" Виджет «Цитата дня»? ".into()), ..read(Act::Noise) };
        assert_eq!(
            layer.heard_of(COMPUTER, "Сделай гиджет", guessed),
            Some(Heard::Noise { guess: Some("Виджет «Цитата дня»?".into()) })
        );
        assert_eq!(layer.heard_of(COMPUTER, "Спасибо", read(Act::Talk)), None);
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
