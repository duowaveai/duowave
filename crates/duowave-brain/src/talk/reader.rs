//! The reader (docs/plans/audio-interface.md, «Доводка после проверки руками 14.11», 1): a phrase about the works is
//! read into an act before any conversation, and the layer does and says it. The model on the seat «Чутьё» reads it
//! (since 05.12, docs/plans/works-context.md; the brain's model before) — one call of
//! the tool `read`, nothing said — and the act is the rules' `Heard`. Asked in words, a model got «Готово: слова
//! теперь крупнее» out of «сделай в испанском слова покрупнее» without a call (live 14.11); read first, the same
//! phrase is a new version of the thing, and «Ос» a scrap of speech. A wish for something new is no act of the reader:
//! the conversation gives it to the home's agent (docs/plans/agent-first.md).
//!
//! A phrase is read when the device is in the works' context: the layer asked a question, a work goes on or was talked
//! about in the last `READ_WINDOW_MS`, or the phrase names a work of the device or a work system. A work that goes and
//! takes no words (a session its system only watches) does not put the device there by going: only a phrase that names
//! it is read; so it is with a work that a reading of the decision model was sure the phrase does nothing to
//! (talk/reading.rs, stage Б3 of docs/plans/sense-decision-models.md). Else — and when the model reads it as
//! conversation — the brain answers as before, with the works' tools. A model that answers the call in words gets its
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
use super::focus::Spot;
use super::layer::TalkLayer;
use super::origin::{Origin, Voice};
use super::pack;
use super::ready::Answer;
use super::rules::{Heard, TalkRules};
use super::work_tools::{alike, stems, Found};
use crate::dialog::llm::{LlmTool, ToolCall};
use crate::dialog::{AnsweredBy, DialogContext, DialogService, TalkKey};
use crate::utils::time::now_ms;

/// A work talked about this long ago keeps the device's phrases read first (`windows.rs`).
pub const READ_WINDOW_MS: u64 = super::windows::READ_WINDOW;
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
    Resume,
    Cancel,
    /// Make a project: of a work, or a new empty one (item 72 of docs/plans/task-threads-fixes.md).
    Project,
    Answer,
    Noise,
    Talk,
    /// End the mode on (talk/modes.rs, М2 of docs/plans/continuous-talk-b9-fixes.md): offered only while one is.
    End,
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
    /// `show` of a past work: the day the phrase names it by, «YYYY-MM-DD» in the home's time zone (fix 21 of the
    /// recheck of 21.12: «Покажи вчерашние рецепты»).
    #[serde(default)]
    pub day: Option<String>,
    /// `stop` or `cancel` said with the end of the mode on too («отпусти экран»): offered only in a mode whose acts
    /// touch its work (talk/modes.rs, fix 37 of docs/plans/continuous-talk-b9-fixes.md).
    #[serde(default)]
    pub leave: bool,
}

pub fn read_tool() -> LlmTool {
    read_tool_in(&[])
}

/// The same with the acts of the modes on (talk/modes.rs): `end` is a choice only while a mode is on.
pub fn read_tool_in(modes: &[&super::modes::Mode]) -> LlmTool {
    let mut acts = vec![
        "add", "status", "show", "desk", "details", "stop", "resume", "cancel", "project", "answer", "noise", "talk",
    ];
    if !modes.is_empty() {
        acts.push(super::modes::END);
    }
    let mut tool = LlmTool {
        name: READ.into(),
        description: "Read the person's last phrase before anything is said: what it asks of the home's things being \
                      made — widgets for the desk, skills, games, themes; «Сейчас» lists them — or that it is plain \
                      conversation. Call it once and say nothing."
            .into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "act": { "type": "string", "enum": acts },
                "thing": { "type": "string", "description": "The thing the phrase names, by its id as «Сейчас» or the picture shows it: a work's label ([р3]) or the id of an app that is on ([weather]); its name only when it has neither. Only a thing the phrase itself names — by its words, its label, or by going on with what was just said of it; a phrase that names none («стоп», «как там?») leaves it empty: the home takes the work talked about just now or asks which, never you." },
                "text": { "type": "string", "description": "add: what to add or change. project: the project's name, only when the phrase gives one." },
                "day": { "type": "string", "description": "show: the day the phrase names a past work by, YYYY-MM-DD (today's date is given below)." },
                "guess": { "type": "string", "description": "noise: when it may be a request heard wrong, your best guess of what was meant, as a short question back in the person's language; none when it means nothing." },
                "answer": { "type": "string", "enum": ["yes", "fit", "no", "park", "details", "redo", "drop", "new", "edit", "first", "second", "third", "last", "wait", "stop", "raise"], "description": "answer: the person's answer to the question waiting; to «change it, or make a new one?» — edit or new; to «which one?» — first, second, third or last as they were named; to «wait or stop?» — wait or stop; to «the budget is used up: add more or stop?» — raise or stop." }
            },
            "required": ["act"],
            "additionalProperties": false
        }),
    };
    if modes.iter().any(|mode| mode.leaves()) {
        tool.parameters["properties"]["leave"] = json!({ "type": "boolean", "description": super::modes::LEAVE_ASKED });
    }
    tool
}

/// The answers to the account's question at a budget's end (talk/account.rs): a choice only while it waits, so a home
/// without the subscription never hears of them.
fn with_account(mut tool: LlmTool) -> LlmTool {
    let answer = &mut tool.parameters["properties"]["answer"];
    if let Some(answers) = answer["enum"].as_array_mut() {
        answers.extend([json!("own"), json!("buy")]);
    }
    let told = answer["description"].as_str().unwrap_or_default().trim_end_matches('.').to_string();
    answer["description"] = json!(format!(
        "{told}; to «DuoWave's budget is used up: buy tokens, go on with your own key, or wait?» — buy, own, wait or stop."
    ));
    tool
}

/// What the reader is told before it reads.
const INSTRUCTIONS: &str = "Read the person's last phrase first. Do not answer it in words: call `read` once.
- add — words that change what a work makes: they add to its thing or want it changed, its look too, and the \
phrase is about that thing: it names it or goes on with what was just said of it. Words for a thing being made go \
into that same work; a thing that is ready or already on the desk gets a new version. Anything else the phrase asks \
for is not add, whatever goes on — a new thing built from a work's result too: that is new talk, which the \
conversation starts as a new work that continues the old one.
- status — how a thing goes, whether it is ready («как там виджет?», «делаешь?»). show — open it to try on. desk — put \
it on the desk. details — what was done, what it found, how it ended, its result. stop — stop its work: only when they ask in so many words to stop or not make it («останови», «не делай»); a «нет» or «не надо» alone is never stop. cancel — end it for good, never to go on («отмени», «брось это совсем»). resume — go on with a work that is held («продолжай», «давай дальше с отелями»).
- project — they ask for a project, in any words. Of a work, which goes into it whole («сделай из этого проект», \
«turn it into a project called Lisbon»): thing — the work the phrase means, the one just talked about too. A new one \
with nothing in it («нужен проект для ремонта»): no thing, its name in text.
- thing: only the thing the phrase names. Of several works never choose one yourself: a phrase that names none \
leaves thing empty, and the home picks the work talked about just now or asks which.
- show — also a past work named by its words, with its day when the phrase says one («покажи вчерашние рецепты»: \
thing рецепты, day yesterday's date): the home finds it among the works done and kept.
- answer — the answer to the question waiting for one (below), in `answer`.
- noise — a scrap of speech, a lone word or a sound that says nothing to do («Ос», «Виджут»). A phrase heard by ear \
may be a request misheard: read it against the names of the home's things first; still unclear, it is noise with \
`guess` — the request of the home's own you think was meant, never the person's words turned into a question.
- talk — anything else: a question, chat, thanks, a command for the home or its memory, a watch or a check on a \
schedule. A question about something done or said before that «Сейчас» does not list (yesterday's search, an agent's \
work that ended) is talk too: the conversation looks in the home's past.
A wish for something new — a thing to make, a task, a search, a thing built from a result — is talk too: the \
conversation gives it to the home's agent.";

/// The apps the reader names at most: the line stays short whatever is installed.
const READER_APPS: usize = 24;
/// The countdown timers named to the reader.
const TIMERS: usize = 5;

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

    /// The dialog, while it stands: the gate for outside text says a line again on the seat «Чутьё» (retold.rs).
    pub(super) fn dialog(&self) -> Option<Arc<DialogService>> {
        self.dialog.upgrade()
    }

    /// Whether a model can read: one is chosen and it calls tools.
    pub fn ready(&self) -> bool {
        self.dialog.upgrade().is_some_and(|dialog| dialog.enabled() && dialog.tools_enabled())
    }

    /// Whether a device's phrase is read before the talk.
    pub fn wants(&self, device: &str, text: &str) -> bool {
        self.wants_but(device, text, &[])
    }

    /// `wants` for a phrase known to do nothing to the works `apart` (`TalkLayer::read_apart`).
    pub fn wants_but(&self, device: &str, text: &str, apart: &[String]) -> bool {
        self.ready() && self.layer.upgrade().is_some_and(|layer| layer.wants_reading_but(device, text, apart))
    }

    /// Reads a phrase of the conversation `key` and acts on it: what the layer said — the history keeps the work's
    /// line — or None: the brain answers it (conversation, nothing readable, the model failed).
    pub async fn read(
        &self,
        key: &TalkKey,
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

    /// The act model alone (М1 of docs/plans/continuous-talk-b9-fixes.md): what a phrase asks, read with the same
    /// instructions and «Сейчас», and done by nobody here — the caller does it to the work the pick gives it (the
    /// screen's session, talk/touch.rs, to its own work), with what the caller adds (`Aside`). None — no model that
    /// reads, it failed, or it read nothing.
    pub async fn reading(
        &self,
        key: &TalkKey,
        origin: &Origin,
        text: &str,
        context: DialogContext,
        cancel: CancellationToken,
        aside: Aside<'_>,
    ) -> Option<Reading> {
        if !self.ready() {
            return None;
        }
        let (layer, dialog) = (self.layer.upgrade()?, self.dialog.upgrade()?);
        let mut instructions = layer.reading_instructions(&origin.device);
        instructions.push_str(aside.told);
        let mut context = context;
        context.seat = Some(crate::router::Seat::Sense);
        context.model = None;
        let tool = layer.read_tool_at(&origin.device, aside.modes);
        let choice = match dialog.decide(key, text, context, cancel, vec![tool], Some(instructions)).await {
            Ok(choice) => choice,
            Err(error) => {
                tracing::warn!(target: "talk", "the reader could not read a phrase on {}: {error:#}", origin.device);
                return None;
            }
        };
        reading_of(&choice.text, &choice.calls)
    }

    /// The same, for a phrase of the open window (`window`, stage 4 of docs/plans/agent-first-decisions.md): the
    /// model is told the phrase came without the wake word and decides with the device's picture (talk/recent.rs, in
    /// the prompt beside «Сейчас») whether it is said to the home — an act on a work, or the conversation's (the face
    /// with the hot result) — or not (`noise`): no list of acts the window takes.
    pub async fn read_in(
        &self,
        key: &TalkKey,
        origin: Origin,
        text: &str,
        context: DialogContext,
        cancel: CancellationToken,
        window: bool,
    ) -> Verdict {
        let (Some(layer), Some(dialog)) = (self.layer.upgrade(), self.dialog.upgrade()) else { return Verdict::Unread };
        let device = origin.device.clone();
        // The work talked about here just now that takes words (the focus, talk/focus.rs): words named by none go on
        // with it, and in the window it is never let go as noise (the owner's check 65 of 20.12).
        let near = layer.near_work(&origin);
        let near_label = near.as_ref().map(|work| format!("{}{}", pack::of(layer.lang(&device)).work.label, work.id));
        let mut instructions = layer.reading_instructions(&device);
        // The modes on here offer their acts (М2): the device's picture in the prompt says which and what each is.
        let modes = layer.modes_of(&origin);
        if !modes.is_empty() {
            instructions.push_str(super::modes::READER_END);
        }
        if window {
            instructions.push_str(&window_part(&layer));
            match (&near, &near_label) {
                _ if origin.voice == Some(Voice::Other) => instructions.push_str(OTHER),
                (Some(work), Some(label)) => instructions.push_str(&near_part(label, &work.title)),
                _ => {}
            }
        }
        // On the seat «Чутьё» (docs/plans/works-context.md, 05.12): the model the person put there — in the cloud, or
        // a local one with no internet — and not the chat's own choice; its deals show as «Чутьё»'s.
        let mut context = context;
        context.seat = Some(crate::router::Seat::Sense);
        context.model = None;
        let tool = layer.read_tool_at(&device, &modes);
        let choice = match dialog.decide(key, text, context, cancel, vec![tool], Some(instructions)).await {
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
        let mut reading = reading;
        // In the window `noise` is a phrase not said to the home: nobody answers it, nothing keeps it — unless a work
        // was talked about here just now: then it is more of that wish.
        if window && reading.act == Act::Noise {
            let (Some(work), Some(label)) = (&near, &near_label) else { return Verdict::Noise };
            // By its voice (docs/plans/voices-apart.md): another's words are what the reader says they are; the person's
            // own are asked about, aloud; where nobody can tell the question is only shown. With no question put over
            // one already waiting here, or one of a work that is about to be asked here (31.12: «Это к …?» was shown
            // while the agent's question about the folder was said).
            let free = layer.asked.open(&device).is_none_or(|question| question.kind == super::asked::Kind::Meant)
                && !layer.question_comes(&device);
            match origin.voice {
                Some(Voice::Other) => return Verdict::Noise,
                Some(voice) if free => {
                    let said = layer.ask_meant(&origin, work, text);
                    tracing::info!(target: "talk", "read on {device}: noise after {label}, the voice {voice:?}: asked");
                    let aloud = voice == Voice::Same;
                    return Verdict::Asked { said, aloud };
                }
                Some(Voice::Unsure) => return Verdict::Noise,
                _ => {}
            }
            tracing::info!(target: "talk", "read on {device}: noise, but {label} was talked about just now: words for it");
            reading = Reading {
                act: Act::Add,
                thing: Some(label.clone()),
                text: None,
                answer: None,
                guess: None,
                day: None,
                leave: false,
            };
        }
        // One decider of the work a phrase means (М1): the work the model named stands only as the pick lets it.
        reading.thing = layer.named_thing(&origin, text, reading.act, reading.thing.take());
        // A past work named with its day: the one of that day (fix 21).
        if let (Act::Show, Some(day)) = (reading.act, reading.day.as_deref()) {
            reading.thing = layer.of_day(&device, reading.thing.take(), day);
        }
        // Words named by none: the question waiting here names their work (`heard_of`), else the work talked about
        // just now.
        let asks = layer.asked.open(&device).is_some_and(|question| !question.work.is_empty());
        if reading.act == Act::Add && reading.thing.as_deref().is_none_or(|thing| thing.trim().is_empty()) && !asks {
            reading.thing = near_label.clone();
        }
        let act = reading.act;
        let Some(heard) = layer.heard_of(&device, text, reading) else { return Verdict::Talk };
        let adds = matches!(heard, Heard::Add { .. });
        // The way out (docs/plans/home-search.md): no work fits the act, or it asks for a result — the conversation
        // answers, with the picture, `work_open` and `find`.
        if layer.misses_its_work(&origin, &heard) {
            tracing::info!(target: "talk", "read on {device}: {act:?} is the conversation's, the face answers");
            return Verdict::Talk;
        }
        let since = now_ms();
        let ends = matches!(heard, Heard::End);
        let Some(said) = self.rules.act(heard, origin.clone()).await else { return Verdict::Talk };
        // A mode ended by the act model's reading (М2): the course says who read it.
        if ends {
            layer.picked(&origin, text, super::address::Pick::nowhere("reader", "mode_end"));
        }
        // Where its words went (stage 5 of docs/plans/agent-first-decisions.md): the work the addition touched.
        if let Some(work) = layer.touched_since(&origin, since).filter(|_| adds) {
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

/// What the caller of `Reader::reading` adds: its words to the instructions, and the modes on whose acts it does itself
/// (talk/modes.rs, М2).
#[derive(Debug, Clone, Copy)]
pub struct Aside<'a> {
    pub told: &'a str,
    pub modes: &'a [&'a super::modes::Mode],
}

/// What the reader made of a phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// An act on the works: the layer did and said it.
    Did(Read),
    /// In the window: words that may be for the work talked about just now, and the layer asks. Not `aloud`: the
    /// question is only shown, and nothing listens for its answer.
    Asked { said: String, aloud: bool },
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

/// What the reader is told of a window's phrase in another's voice (docs/plans/voices-apart.md).
const OTHER: &str =
    "\nThe microphone heard this phrase in another voice than the person's the home talks with now: most \
likely people talking in the room, or a TV. It is noise unless it plainly speaks to the home.";

/// What the reader is told of the work talked about on the device just now, in the open window.
fn near_part(label: &str, title: &str) -> String {
    format!(
        "\nJust now the person talked here about the work [{label}] «{title}»: a phrase that goes on with it — more \
of the wish, a correction, a detail — is words for it (add, thing {label}), never noise."
    )
}

/// The home's day of a moment (ms since the epoch), «YYYY-MM-DD» in its time zone, else this machine's.
pub(super) fn home_day(at_ms: u64) -> String {
    let at = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(at_ms as i64).unwrap_or_default();
    match crate::dialog::llm::limits::home_timezone().and_then(|zone| zone.parse::<chrono_tz::Tz>().ok()) {
        Some(zone) => at.with_timezone(&zone).date_naive().to_string(),
        None => at.with_timezone(&chrono::Local).date_naive().to_string(),
    }
}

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
    /// нет» (the hand check of 01.12).
    ///
    /// What was done, what it found, its result (`details`) is always the conversation's: the face has the results in
    /// its picture and opens any work whole with `work_open`, while the layer's act names no work and would take the
    /// one in focus (the hand check of 11.12, finding 12: «расскажи больше о втором» got «Подробностей нет.» of a
    /// session going outside).
    ///
    /// The rule is the layer's own: every act it would refuse for want of a work — words to add, stopping, watching
    /// too — is the conversation's, whose picture holds the home's other things (its timers and reminders, devices,
    /// apps) and their tools (the stage check of 11.12: «напомни купить хлеб завтра в 10», read as words for a work while
    /// one was going, got «Сейчас в работе ничего нет.» and no reminder; finding 31 was the same for the face's own
    /// tools). A bare «как там?» with nothing in work too (finding 27 of the hand checks of 26.12: «сколько осталось?»,
    /// said of a timer set a moment before, got the same words).
    pub(super) fn misses_its_work<'a>(&self, at: impl Into<Spot<'a>>, heard: &Heard) -> bool {
        // Words for a thing on the desk begin its new version: a thing found is the layer's for `add` alone.
        let (thing, a_thing_will_do) = match heard {
            Heard::Add { thing, .. } => (thing.as_deref(), true),
            Heard::Show { thing }
            | Heard::Desk { thing }
            | Heard::Stop { thing }
            | Heard::Resume { thing }
            | Heard::Cancel { thing }
            | Heard::Watch { thing }
            | Heard::Unwatch { thing } => (thing.as_deref(), false),
            Heard::Status { thing } => (thing.as_deref(), false),
            Heard::Project { thing: Some(thing), .. } => (Some(thing.as_str()), false),
            Heard::Details => return true,
            _ => return false,
        };
        match self.find(at, thing) {
            Found::None => true,
            // Several works of the past alike by their names' words, none by the name itself: the conversation chooses,
            // which reads what each came to and searches the home's past («Покажи план поездки в Лиссабон» offered two
            // plans for Porto, and the work about Lisbon still had its first name: finding 46 of
            // docs/plans/continuous-talk-b9-fixes.md). Works going now, or one called just so, are asked about here: by
            // its task's name, or by the run's own.
            Found::Many(works) if matches!(heard, Heard::Show { thing: Some(_) }) => {
                let called = |name: &str| crate::memory::text::normalize(name);
                let name = called(thing.unwrap_or_default());
                let so = |work: &super::works::Work| {
                    called(&work.title) == name || called(&self.works().name_of_task(work)) == name
                };
                !works.iter().any(|work| work.going() || so(work))
            }
            Found::Thing(..) => !a_thing_will_do,
            // Words for a work that takes none (a session its system only watches) are no act on it: the phrase goes
            // where it would without that work, to the conversation (the re-check of 11.12, N44: «составь список …»
            // read as words for an outside Claude Code session was refused there, yet «Добавлю» was said).
            Found::One(work) if a_thing_will_do => !self.takes_words(&work),
            // How a work goes that has ended, named by nobody: the question may be of anything that goes («сколько
            // осталось?» of a timer got the weather a work had just brought: finding 37 of the hand checks of 27.12).
            // The conversation sees that work and the rest.
            Found::One(work) if matches!(heard, Heard::Status { thing: None }) => work.ended(),
            Found::One(_) | Found::Many(_) | Found::Gone(_) => false,
        }
    }

    /// The countdown timers that run on a device, for the reader: what a «сколько осталось?» may be about besides the
    /// works. None run: nothing.
    fn countdowns_part(&self, device: &str) -> String {
        let running = self.countdowns.get().map(|running| running(device)).unwrap_or_default();
        if running.is_empty() {
            return String::new();
        }
        let clock = |seconds: u64| format!("{}:{:02}", seconds / 60, seconds % 60);
        let timers: Vec<String> = running
            .iter()
            .take(TIMERS)
            .map(|timer| {
                let name = timer.name.as_deref().map(|name| format!("«{name}», ")).unwrap_or_default();
                format!("{name}{} in all, {} left", clock(timer.seconds), clock(timer.left))
            })
            .collect();
        format!(
            "\nCountdown timers that run here, none of them a work: {}. A phrase about one of them — how much is left, \
             stop it, add time — is talk: the conversation has the timers. So is one that may mean a timer or a work \
             and does not say which.",
            timers.join("; ")
        )
    }

    /// Whether a phrase on a device is about the works: read before the talk. The desk's apps by name do not count —
    /// «какая погода» is not about the app «Погода».
    pub fn wants_reading(&self, device: &str, text: &str) -> bool {
        self.wants_reading_but(device, text, &[])
    }

    /// `wants_reading` when a reading at the door was sure the phrase does nothing to the works `apart`
    /// (`read_apart`): their going or being held does not make it worth reading, one more model's call on every phrase
    /// while a task goes. A question open here, a work or a system named in the phrase, and a work that ended here of
    /// late (the act question knows only those that go or wait) do as ever: the reader has acts that question has not
    /// — show, put on the desk, make a project, answer.
    pub fn wants_reading_but(&self, device: &str, text: &str, apart: &[String]) -> bool {
        if self.asked.open(device).is_some() {
            return true;
        }
        let now = now_ms();
        // A work going on here makes every phrase here worth reading; another device's does not — its talk would
        // wait for one more model call. A phrase that names a work by its title is read wherever it began (Н2).
        // A work that goes and takes no words (a session its system only watches) does not either: nothing said can
        // reach it and a «стоп» cannot stop it, yet it cost one more model call on every phrase for as long as it
        // went (stage 0 of docs/plans/sense-decision-models.md). Named by its title or its system it is read as any
        // work, below, and so is a phrase said while a question is open, above.
        let works = self.home_works(device);
        let read = |work: &&super::works::Work| match work.going() {
            true => self.takes_words(work),
            false => now.saturating_sub(work.updated_at) < READ_WINDOW_MS,
        };
        if works.iter().filter(|work| work.device() == device && !apart.contains(&work.id)).any(|work| read(&work)) {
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
        text.push_str(&format!("\nToday is {}.", home_day(now_ms())));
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
        text.push_str(&self.countdowns_part(device));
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
            if question.kind == Kind::Off {
                text.push_str(
                    "\nIt asks whether to do a task without the program it names, which is turned off: any agreement \
                     («да», «давай», «сделай сам») is `answer` yes; a refusal («нет», «не надо», «я включу») is no; \
                     anything else is what it is.",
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

    /// The reader's tool for a phrase of this device: the acts of the modes on, and the answers to the account's
    /// question while it waits here.
    fn read_tool_at(&self, device: &str, modes: &[&super::modes::Mode]) -> LlmTool {
        let tool = read_tool_in(modes);
        match self.asked.open(device) {
            Some(question) if question.kind == Kind::Account => with_account(tool),
            _ => tool,
        }
    }

    /// The thing a reading names, as the one pick rule lets it stand (М1 of docs/plans/continuous-talk-b9-fixes.md, fix
    /// 15 of the recheck of 21.12: «Stop.» with two works being made held the one the reader chose, with no «какую?»).
    /// What a phrase names is the model's; which work a phrase that names none means is the pick's (`sense::pick`: the
    /// work talked about just now, the only one the act fits, else «какую?»). So a work the reader named stands when it
    /// is the pick's own, when the question waiting is about it, or when the phrase has words beyond the reflexes (it can
    /// name a work); a phrase of reflex words alone («стоп», «как там?») names none, and the work the model chose goes —
    /// the pick decides (`find_by` with none named). Things other than works (an app, a draft by its name) are no pick.
    pub(super) fn named_thing<'a>(
        &self,
        at: impl Into<Spot<'a>>,
        phrase: &str,
        act: Act,
        thing: Option<String>,
    ) -> Option<String> {
        let at = at.into();
        let device = at.device;
        let named = thing.filter(|thing| !thing.trim().is_empty())?;
        let Found::One(work) = self.find(at, Some(&named)) else { return Some(named) };
        let fits = match act {
            Act::Stop => Some(crate::sense::Act::Pause),
            Act::Resume => Some(crate::sense::Act::Resume),
            Act::Cancel => Some(crate::sense::Act::Cancel),
            Act::Status => Some(crate::sense::Act::Status),
            Act::Add => Some(crate::sense::Act::Add),
            _ => None,
        };
        let picked = match self.meant(at, fits) {
            crate::sense::Pick::Near(meant) | crate::sense::Pick::Only(meant) => meant.id == work.id,
            _ => false,
        };
        let asked = self.asked.open(device).is_some_and(|question| question.work == work.id);
        let lang = pack::of(self.lang(device)).language;
        if picked || asked || !self.sense().reflex_only(phrase, Some(lang)) {
            return Some(named);
        }
        tracing::info!(target: "talk", "«{phrase}» on {device}: the reader chose work {}, the phrase names none: the pick decides", work.id);
        None
    }

    /// A past work named by its words and its day (fix 21 of the recheck of 21.12): of the works alike by name, the one
    /// begun that day in the home's time zone, by its label. Several that day, or none: the name as it was, and `find`
    /// tells namesakes apart or asks which.
    pub(super) fn of_day(&self, device: &str, thing: Option<String>, day: &str) -> Option<String> {
        let named = thing.filter(|thing| !thing.trim().is_empty())?;
        let wanted = stems(&named);
        if wanted.is_empty() {
            return Some(named);
        }
        let that_day: Vec<_> = self
            .home_works(device)
            .into_iter()
            .filter(|work| !work.removed() && alike(&stems(&work.title), &wanted))
            .filter(|work| home_day(work.started_at) == day.trim())
            .collect();
        match that_day.as_slice() {
            [work] => Some(self.label_of(device, work)),
            _ => Some(named),
        }
    }

    /// What the layer hears in a reading: None — conversation, or an answer when nothing is asked.
    pub(super) fn heard_of(&self, device: &str, phrase: &str, reading: Reading) -> Option<Heard> {
        let filled =
            |value: Option<String>| value.map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        let thing = filled(reading.thing);
        let named = filled(reading.text.clone());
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
            Act::Resume => Heard::Resume { thing },
            Act::Cancel => Heard::Cancel { thing },
            Act::Project => Heard::Project { thing, title: named },
            Act::End => Heard::End,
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
                    "wait" if matches!(question.kind, Kind::Wait | Kind::Signin | Kind::Account) => Answer::Wait,
                    "stop" if matches!(question.kind, Kind::Wait | Kind::Budget | Kind::Signin | Kind::Account) => {
                        Answer::Stop
                    }
                    "own" if question.kind == Kind::Account => Answer::OwnKey,
                    "buy" | "raise" if question.kind == Kind::Account => Answer::Buy,
                    "raise" if question.kind == super::asked::Kind::Budget => Answer::Raise,
                    _ => return None,
                };
                // Nobody's reading but talk/allow.rs's makes a yes to a dangerous question.
                let refuses = matches!(answer, Answer::No | Answer::Drop | Answer::Stop);
                if !refuses && self.risky_question(&question).is_some() {
                    return None;
                }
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
                day: None,
                leave: false,
            })
        );
        assert_eq!(choice("Вот: {\"act\": \"stop\"}", None).map(|reading| reading.act), Some(Act::Stop));
        assert_eq!(choice("Готово: слова теперь крупнее.", None), None, "words are no reading");
        assert_eq!(choice("", Some(json!({ "act": "dance" }))), None, "an act it does not know");
    }

    /// Item 72 of docs/plans/task-threads-fixes.md: a project by any words. Its name is only one the phrase gives.
    #[test]
    fn a_project_is_read_of_a_work_or_new() {
        let read = |call: Value| choice("", Some(call)).unwrap();
        let of_work = read(json!({ "act": "project", "thing": "р1" }));
        assert_eq!((of_work.act, of_work.thing.as_deref(), of_work.text), (Act::Project, Some("р1"), None));
        let new = read(json!({ "act": "project", "text": "Ремонт" }));
        assert_eq!((new.thing, new.text.as_deref()), (None, Some("Ремонт")));
    }

    /// М1, fix 15 of the recheck of 21.12: «Stop.» with two works being made held the one the reader chose. The work
    /// the reader names stands only when the phrase can name one, or it is the pick's own; else the pick decides.
    #[test]
    fn the_work_the_reader_chose_stands_only_as_the_pick_lets_it() {
        use crate::talk::acts::tests::{going, layer};
        let (layer, _keeper) = layer();
        let _hotels = going(&layer, "Отели в Сочи");
        let dinner = going(&layer, "Рецепты ужина");
        let label = layer.label_of(COMPUTER, &dinner);
        let named = |phrase: &str, thing: &str| layer.named_thing(COMPUTER, phrase, Act::Stop, Some(thing.into()));
        assert_eq!(named("Stop.", &label), None, "a bare stop names none: the pick asks which");
        assert_eq!(named("Стоп", &label), None);
        assert_eq!(named("останови рецепты", &label), Some(label.clone()), "named by its words");
        assert_eq!(named("Стоп", "weather"), Some("weather".into()), "an app is no pick");
        // One work being made: the pick's own.
        let (layer, _keeper) = crate::talk::acts::tests::layer();
        let only = going(&layer, "Рецепты ужина");
        let label = layer.label_of(COMPUTER, &only);
        assert_eq!(layer.named_thing(COMPUTER, "Стоп", Act::Stop, Some(label.clone())), Some(label));
    }

    /// Fix 21 of the recheck of 21.12: «Покажи вчерашние рецепты» was read as noise and asked back. The reader names a
    /// past work by its words and its day; of the works alike by name, the one of that day.
    #[test]
    fn a_past_work_is_found_by_its_name_and_its_day() {
        use crate::talk::acts::tests::{going, layer};
        let (layer, _keeper) = layer();
        let old = going(&layer, "Рецепты ужина");
        let day = 24 * 60 * 60 * 1000;
        layer.works.rewrite(&old.id, |work| work.started_at = now_ms() - day);
        let _new = going(&layer, "Рецепты ужина");
        let yesterday = home_day(now_ms() - day);
        assert_eq!(layer.of_day(COMPUTER, Some("рецепты".into()), &yesterday), Some(layer.label_of(COMPUTER, &old)));
        let today = home_day(now_ms());
        assert_ne!(layer.of_day(COMPUTER, Some("рецепты".into()), &today), Some(layer.label_of(COMPUTER, &old)));
        assert_eq!(layer.of_day(COMPUTER, Some("отели".into()), &yesterday), Some("отели".into()), "none: as named");
        assert!(read_tool().parameters["properties"]["day"].is_object());
        assert!(layer.reading_instructions(COMPUTER).contains(&format!("Today is {today}.")));
    }

    /// The answers at the end of DuoWave's budget are the reader's to choose only while the account's question waits on
    /// that device: a home without the subscription is told nothing of them.
    #[test]
    fn the_accounts_answers_are_a_choice_only_while_its_question_waits() {
        use crate::talk::acts::tests::{going, layer};
        let (layer, _keeper) = layer();
        let work = going(&layer, "Отели в Порту");
        let answers = |device: &str| layer.read_tool_at(device, &[]).parameters["properties"]["answer"].clone();
        let plain = read_tool().parameters["properties"]["answer"].clone();
        assert!(!plain.to_string().contains("DuoWave") && !plain["enum"].to_string().contains("\"own\""));
        assert_eq!(answers(COMPUTER), plain);
        layer.asked.ask(COMPUTER, &work.id, Kind::Budget, false);
        assert_eq!(answers(COMPUTER), plain, "a work's own budget is another question");
        layer.asked.ask(COMPUTER, &work.id, Kind::Account, false);
        let asked = answers(COMPUTER);
        assert!(["\"own\"", "\"buy\"", "\"raise\""].iter().all(|answer| asked["enum"].to_string().contains(answer)));
        assert!(asked["description"].as_str().unwrap().ends_with("— buy, own, wait or stop."));
        assert_eq!(answers("kitchen"), plain, "asked at the computer, not here");
    }

    /// Finding 46 of docs/plans/continuous-talk-b9-fixes.md: «Покажи план поездки в Лиссабон» offered two plans for
    /// another town by the words «план поездки». Past works alike by their names' words are the conversation's to
    /// choose from; with one called just so, or going now, the home asks which.
    #[test]
    fn a_past_work_alike_by_common_words_is_the_conversation_s_to_choose() {
        use crate::talk::acts::tests::{going, layer};
        let (layer, _keeper) = layer();
        let ended = |title: &str| {
            let work = going(&layer, title);
            layer.works.rewrite(&work.id, |work| work.state = crate::talk::works::WorkState::Done);
            work
        };
        ended("План поездки в Порту");
        ended("План поездки в Порту на три дня");
        let show = |thing: &str| Heard::Show { thing: Some(thing.into()) };
        assert!(layer.misses_its_work(COMPUTER, &show("план поездки в Лиссабон")));
        assert!(!layer.misses_its_work(COMPUTER, &show("план поездки в Порту")), "called just so");
        going(&layer, "План поездки в Прагу");
        going(&layer, "План поездки в Прагу на три дня");
        assert!(!layer.misses_its_work(COMPUTER, &show("план поездки в Лиссабон")), "asked which of those going");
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
            layer.misses_its_work(COMPUTER, &Heard::Status { thing: None }),
            "«сколько осталось?» of a timer: the picture has it, the layer does not"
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

    /// Finding 37 of the hand checks of 27.12: a task about the weather had just ended, a timer went, and «сколько
    /// осталось?» got the weather once more. How an ended work goes, asked with no name, is the conversation's; the
    /// reader knows of the timers.
    #[test]
    fn how_much_is_left_is_not_a_question_of_an_ended_work() {
        use crate::talk::Countdown;
        let layer = TalkLayer::new(None, EventBus::new());
        let weather = work(&layer, "Погода на выходные");
        let status = |thing: Option<&str>| Heard::Status { thing: thing.map(str::to_string) };
        assert!(!layer.misses_its_work(COMPUTER, &status(None)), "it goes");
        layer.works.rewrite(&weather, |work| work.state = crate::talk::works::WorkState::Done);
        assert!(layer.misses_its_work(COMPUTER, &status(None)));
        assert!(!layer.misses_its_work(COMPUTER, &status(Some("погода"))), "asked by its name");

        assert!(!layer.reading_instructions(COMPUTER).contains("Countdown timers"), "none run");
        layer.set_countdowns(std::sync::Arc::new(|device: &str| match device {
            COMPUTER => vec![Countdown { name: Some("Чай".into()), seconds: 120, left: 95 }],
            _ => Vec::new(),
        }));
        let told = layer.reading_instructions(COMPUTER);
        assert!(told.contains("Countdown timers that run here, none of them a work: «Чай», 2:00 in all, 1:35 left."));
        assert!(!layer.reading_instructions("kitchen").contains("Countdown timers"), "another device's");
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

    /// Stage Б3 of docs/plans/sense-decision-models.md, found by the look of 25.12: the decision model was sure a phrase
    /// is no act on the work that goes, and the fast model read it once more before the face could begin. Now a sure
    /// reading is the word on those works. What the act question does not know stays the reader's: a work named by its
    /// title, an open question, a work that ended here a moment ago.
    #[test]
    fn a_phrase_a_reading_was_sure_of_is_not_read_again() {
        use crate::talk::reading::Told;
        let layer = TalkLayer::new(None, EventBus::new());
        let hotels = work(&layer, "Отели в Сочи");
        let origin = Origin { turn: Some("t1".into()), ..Origin::computer(Activator::Text) };
        let phrase = "Какая погода завтра?";
        assert!(layer.read_apart(&origin, phrase).is_empty(), "nothing was sure: read as before");
        let told = Told { text: phrase.into(), act: "home".into(), p: 0.97, works: vec![hotels.clone()] };
        layer.readings().tell(origin.lane(), told);
        let apart = layer.read_apart(&origin, phrase);
        assert_eq!(apart, [hotels]);
        assert!(!layer.wants_reading_but(COMPUTER, phrase, &apart), "the face begins at once");
        assert!(layer.read_apart(&origin, "И на неделю?").is_empty(), "another phrase");
        let other = Origin { turn: Some("t2".into()), ..origin.clone() };
        assert!(layer.read_apart(&other, phrase).is_empty(), "the same words written beside it: their own reading");

        assert!(layer.wants_reading_but(COMPUTER, "Покажи отели в Сочи", &apart), "a work named by its title");
        let ended = work(&layer, "Испанский: слова дня");
        layer.works.rewrite(&ended, |work| work.state = crate::talk::works::WorkState::Done);
        assert!(layer.wants_reading_but(COMPUTER, phrase, &apart), "one that ended here just now was not asked about");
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
        let read =
            |act: Act| Reading { act, thing: None, text: None, answer: None, guess: None, day: None, leave: false };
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

    /// The reader's «yes» to a dangerous question is not taken: only talk/allow.rs reads one. Its no is.
    #[test]
    fn a_reading_never_allows_anything_dangerous() {
        let layer = TalkLayer::new(None, EventBus::new());
        let id = work(&layer, "Билеты");
        let asks = crate::talk::works::Question::new("…".into(), u64::MAX, Kind::Permission);
        let asks = asks.risky(Some(crate::core::danger::Danger::Outside));
        layer.works.update(&id, |work| work.question = Some(asks.clone())).unwrap();
        layer.asked.ask(COMPUTER, &id, Kind::Permission, false);
        let heard = |answer: &str| {
            let reading = choice("", Some(json!({ "act": "answer", "answer": answer }))).unwrap();
            assert_eq!(reading.answer.as_deref(), Some(answer), "read as the model said it");
            layer.heard_of(COMPUTER, "Да нормально всё", reading)
        };
        for agrees in ["yes", "fit", "new", "edit", "first", "last"] {
            assert_eq!(heard(agrees), None, "{agrees}");
        }
        assert!(matches!(heard("no"), Some(Heard::Answer { answer: Answer::No, .. })));
    }
}
