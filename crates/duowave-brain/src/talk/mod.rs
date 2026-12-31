//! The talk without a station (docs/plans/mic-mode.md): a phrase — said after the panel's «Сказать» or typed — goes
//! to the brain with the household's character, its memory and the tools of a conversation, and comes back in
//! phrases the computer says aloud. The same brain and the same history as the panel's check chat
//! (`panel:<person>`): one talk, by voice and in text. Every phrase is a request of the journal with the device
//! `computer` and its steps — the ear, the brain, the tools, the voice — so the panel draws its trip as a station's.
//!
//! «Как говорить с DuoWave» and the lock on «Своё» are input.rs; the routes of all of it routes.rs. The audio
//! interface's first stage builds on this layer (docs/plans/audio-interface.md, «Слой разговора»): `TalkLayer`
//! (layer.rs) keeps the records of works (works.rs) its executors report to (executor.rs; the workshop —
//! workshop.rs) and tells the brain what goes on (now.rs).

/// A work the home's account at DuoWave holds (docs/plans/cloud-subscription.md, stage 3).
pub mod account;
pub mod actions;
// The one path of an act on a work (docs/plans/continuous-talk-b9.md, step 1).
pub mod acts;
// Where the words go: an address for every phrase (docs/plans/agent-first-decisions.md, stage 5).
pub mod address;
/// Events for an agent of its own: its timers become tasks of its system (docs/plans/always-on.md).
pub mod agent_events;
/// `agents.changed`: «Кто берёт задачи» looked at again, told when it differs (the phones' note of 17.12).
pub mod agents_watch;
/// A yes to a dangerous question: the one place that judges it (docs/plans/dangerous-yes.md).
pub mod allow;
/// A question shown in its program first, said aloud when nobody answered it there (docs/plans/agent-sessions.md).
pub mod aloud;
pub mod asked;
/// Files attached at the chat's line: the model's question, the line's card (docs/plans/chat-attach.md).
pub mod attach;
/// Our Thinking in the background lane: a turn nobody waits for (docs/plans/always-on.md, sections 1, 3 and 9).
pub mod background;
/// The board of «Проекты»: a row for every piece of work under way (docs/plans/projects-board.md, §3).
pub mod board;
/// The routes of the board (docs/plans/projects-board.md, §12).
pub mod board_routes;
/// Where a thing's build goes: the Workshop's own places, else the queue (docs/plans/agent-first.md, stage 5).
pub mod builds;
/// The check of a card nobody showed (docs/plans/chat-flow.md, section 2).
pub mod card_check;
/// The chat: a person's general chat and their projects (docs/plans/own-agent/home-agent.md, stages 6 and 8).
pub mod chat;
/// The panel's desks as kept: their rows, what changed, the apps a project's desk shows.
pub mod desks;
/// What a task does at this moment (docs/plans/chat-flow.md, section 1).
pub mod doing;
/// A work with a time: it waits and starts when due (docs/plans/agent-first-decisions.md, stage 2).
pub mod due;
pub mod executor;
/// Which work a phrase that names none means (docs/plans/continuous-talk-b9-fixes.md, layer 2).
pub mod focus;
pub mod folder;
/// The hub's card of a folder work and its branch among the things made (docs/plans/projects-board.md, §8).
pub mod folder_card;
/// The folders of before those names, named anew with what the base holds of them (docs/plans/task-threads-fixes.md, 71).
pub mod folder_moves;
/// The names of the folders made for projects and tasks (docs/plans/task-threads-fixes.md, 71).
pub mod folder_names;
/// A Турбо's works in folders behind the folder executor's port (docs/plans/self-host.md, stage 2, 2.2).
pub mod folder_route;
/// The gates of a work's plan and «Не сейчас» (docs/plans/projects-board.md, §4).
pub mod gates;
/// What tools gave, held until it is shown in the chat (docs/plans/show-in-chat.md).
pub mod given;
/// Handoff: a work goes on with another system, or with its own in its session (docs/plans/course-and-lessons.md).
pub mod handoff;
pub mod handover;
/// A question the home has about what an agent asked for (docs/plans/home-questions.md).
pub mod home_asks;
pub mod home_tools;
/// A project on time: its rhythm, its week, a task's own timer (docs/plans/projects-board.md, §9).
pub mod on_time;
/// One's own words for the actions on works (docs/plans/work-systems.md, stage 7).
/// A file of the person's own folder, changed in a copy: into the folder, beside, back.
pub mod own_files;
pub mod own_words;
pub mod passport;
/// The path of a screen run: ScreenWave's card in the chat (docs/plans/screen-path.md).
pub mod path;
/// Pause and go on (docs/plans/projects-board.md, §6).
pub mod pause;
/// Who answers a work's question in a project of several people (docs/plans/projects-board.md, §10).
pub mod people;
pub mod pinned;
/// Where a phrase is said and whose short memory it goes to (docs/plans/task-threads.md, section 4).
pub mod place;
pub mod places;
/// The plan of a work: the agent's entries and their states (docs/plans/projects-board.md, §1).
pub mod plans;
pub mod player_tools;
/// Sending a folder work's branch after the yes (docs/plans/projects-board.md, §5).
pub mod publish;
/// The rule line of a project or a task (docs/plans/projects-board.md, §5).
pub mod rules_line;
/// The voice input — the station or the computer's microphone — is the ear contract's (src/ear/input.rs).
pub use crate::ear::input;
pub mod lanes;
pub mod layer;
/// The panel's microphone: a phrase heard, judged whole or not (was speech/listen.rs).
pub mod listen;
pub mod marks;
/// A contact's messages from Telegram through the inbox (docs/plans/always-on.md, stage 1).
pub mod messages;
/// The home's modes and their acts (М2 of docs/plans/continuous-talk-b9-fixes.md).
pub mod modes;
/// Answers by events: a word at once, a work's news where the person listens, the marks of their words
/// (docs/plans/continuous-talk-b9.md, step 5).
pub mod news;
pub mod now;
pub mod offers;
/// The works an older version began while the base had the tasks already (docs/plans/task-threads.md, section 13).
mod older;
pub mod once;
/// Where a phrase came from is the base floor's (core/origin.rs): the request journal keeps it.
pub use crate::core::origin;
#[cfg(test)]
mod marks_tests;
pub mod pack;
pub mod reader;
/// One reading at the door: the picture of the moment and the questions of a phrase kept together
/// (docs/plans/sense-decision-models.md, stage Б).
pub mod reading;
pub mod ready;
pub mod recent;
/// What tasks made and a person kept, with its versions (docs/plans/task-threads.md, section 5).
/// Small pictures of the results only a browser can draw, taken by the DuoWave app (section 17).
pub mod result_shots;
#[cfg(test)]
mod result_shots_tests;
pub mod result_view;
pub mod results;
#[cfg(test)]
mod results_tests;
mod retold;
pub mod routes;
pub mod rules;
/// A question of a choice said with its options, for the voice.
mod said_options;
/// A program's step in a few words, for the voice.
mod said_step;
/// The works and the chat in the home's search, and the model's `find` and `open` (docs/architecture/search.md).
pub mod search_sources;
pub mod shape;
pub mod sheet;
/// What an answer shows in the chat (docs/plans/show-in-chat.md).
pub mod shown;
pub mod store;
/// What a talk is about now: the chat, the voice and the marks in one memory.
pub mod subject;
pub mod system;
pub mod systems;
/// What is said when words or a wish are taken in while something else goes: one choice for every door.
pub mod taken;
pub mod task_files;
pub mod task_memory;
pub mod task_routes;
#[cfg(test)]
mod task_tests;
pub mod task_work;
/// A task as its row and its page show it, and what is done with a whole one (docs/plans/task-threads.md, 10 and 14).
pub mod tasks;
/// The talk layer behind the door to the audio side (docs/plans/audio-thinking-contract.md).
pub mod thinking;
/// The chat's store: threads and their lines (migration 0021).
pub mod threads;
/// The thought's numbers and the words of the language pack are «Чутьё»'s (crates/duowave-sense, since 27.11.2026).
pub use crate::sense::{thought, words};
pub mod tools;
/// «Управление экраном»'s door: a phrase said by its own key becomes a work on this computer's screen
/// (docs/plans/touch.md).
pub mod touch;
/// A program turned off in «Программы с ИИ», asked to do a task: said so, never done by another in silence.
pub mod turned_off;
/// What a person put on did not begin to sound: said where they asked.
pub mod unplayed;
pub mod window;
/// How far the home listens: every window of the talk in one table (docs/plans/continuous-talk-b9-fixes.md, layer 2).
pub mod windows;
pub mod work_tools;
pub mod works;

use std::sync::Arc;
use std::time::Instant;

use futures::StreamExt;
use serde::Serialize;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub use layer::{Beside, BesideOf, Countdown, PhoneEars, TalkLayer, WorkNotes, AGAIN, NOT_STARTED};

/// Whether this gateway runs on the station itself — the voice input is chosen there differently (ear/input.rs): the
/// gateway gives it per request from its placement (src/links/http.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnStation(pub bool);
pub use origin::{Activator, Origin, Via, Why, COMPUTER};
pub use routes::routes;

use crate::config::ModelProfile;
use crate::core::identity::Principal;
use crate::core::requests::{Place, RequestHandle, RequestKind, RequestPhase, RequestStart, RequestStatus};
use crate::dialog::connectors::ToolContribution;
use crate::dialog::{DialogContext, DialogService};
use crate::platform::http::ApiError;
use crate::secrets::SecretsService;
use crate::skills::SkillsService;
use crate::speech::VoiceService;

/// A phrase at most this long: a question, not a document.
pub const MAX_TEXT: usize = 1000;

/// What a talk works with: the layer, the brain, the voice, the secrets (kept out of errors), the skills and their
/// routes, MCP and the pool of models — and, from the floors above (gateway/layers.json), the journal of requests and
/// the connectors' tools, as functions the gateway gives. The gateway makes it (src/links/http.rs); a talk holds it
/// while its answer runs.
#[derive(Clone)]
pub struct Parts {
    pub talk: Arc<TalkLayer>,
    pub dialog: Arc<DialogService>,
    pub voice: Arc<VoiceService>,
    pub secrets: Arc<SecretsService>,
    pub skills: Arc<SkillsService>,
    /// The MCP servers' tools (src/mcp, a floor above, gives them: `tools::McpTools`).
    pub mcp: Arc<dyn tools::McpTools>,
    pub router: Arc<crate::router::Router>,
    /// A talk's request in the journal, answered by our side (src/requests).
    pub journal: Journal,
    /// The connectors' tools a person may use (src/connectors).
    pub connector_tools: ConnectorTools,
}

crate::route_needs!(
    Parts,
    Arc<TalkLayer>,
    Arc<chat::Chat>,
    Arc<crate::router::Router>,
    Arc<crate::dialog::PersonaService>,
    Arc<crate::settings::SettingsService>,
    OnStation,
    Arc<crate::ear::mode::ModeService>,
    Arc<crate::thinking::OurThinking>,
    Arc<crate::thinking::OwnParts>,
);

/// A request's start → its handle in the journal, answered by our side.
pub type Journal = Arc<dyn Fn(RequestStart) -> Arc<RequestHandle> + Send + Sync>;

/// A person → the connectors' tools they may use.
pub type ConnectorTools = Arc<dyn Fn(&Principal) -> Vec<ToolContribution> + Send + Sync>;

/// Where the phrase was recognized before it came here (the panel's `POST /api/v1/listen`), for the journal's step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub by: Place,
    pub ms: Option<u64>,
    /// The recognition model, when the panel knows it.
    pub what: Option<String>,
}

/// The recognition that heard a turn, as the models are told of it (the hand check of 11.12, V2: the Mac's local
/// recognition heard «Сделай гиджет. Цитата дня», «угу» as «Кефир», and no model knew the words were heard): where and
/// by what — the panel's own (`heard`), or the device's when it came by voice with none. None — typed.
pub fn ear_of(turn: &Turn) -> Option<String> {
    if turn.origin.via != Via::Voice {
        return None;
    }
    let what = |heard: &Heard| heard.what.as_deref().map(|what| format!(", {what}")).unwrap_or_default();
    Some(match &turn.heard {
        Some(heard) if heard.by == Place::Cloud => format!("speech recognition in the cloud{}", what(heard)),
        Some(heard) => format!("speech recognition on this home's computer{}", what(heard)),
        None if turn.origin.device == COMPUTER => "the computer's speech recognition".to_string(),
        None => "the speaker's own speech recognition".to_string(),
    })
}

/// One phrase of a talk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub text: String,
    pub origin: Origin,
    pub heard: Option<Heard>,
    /// The answer will be said aloud by the computer: the journal gets the voice's step.
    pub voice: bool,
    /// The answer is shown on a screen (the panel, the computer's own ear): the voice says its first part, the rest
    /// is only shown (dialog/voice_part.rs). False — a device with no screen, which hears all of it.
    pub screen: bool,
    /// Start the talk over.
    pub fresh: bool,
    /// Its own words named the project it is in («в проекте переезд …», talk/place.rs): the talk it was said at
    /// remembers it too.
    pub named: bool,
    /// Which tools the brain is offered: what can be done where the phrase was said (the door's `hands`). A phrase
    /// of the computer has no hands: the conversation's tools.
    pub tools: crate::skills::tools::ToolsKind,
    /// The files attached at the chat's line, placed and read (attach.rs). A message with files goes to the model
    /// itself: the window, the rules and the reader leave it. So does one with marks (`Origin::marks`, marks.rs).
    pub files: Vec<attach::AttachedFile>,
}

impl Turn {
    /// It carries files or marks: nobody's «да», and nothing for the rules.
    fn carries(&self) -> bool {
        !self.files.is_empty() || self.origin.marks.is_some()
    }

    /// What the journal and the chat keep of it: the person's words, else the names of what it carries.
    fn said(&self, layer: &TalkLayer) -> String {
        let said = attach::said_of(&self.text, &self.files);
        let marks = self.origin.marks.as_ref().filter(|_| said.is_empty());
        let title = marks.and_then(|marks| layer.marks()?.get(&marks.set));
        title.map_or(said, |set| set.title(pack::of(layer.lang_of_origin(&self.origin))))
    }
}

/// One event of a talk's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TalkEvent {
    /// The request of the journal, and where the brain thinks: `home` or `cloud`.
    Start { request: String, by: &'static str },
    /// A phrase ready to be said. `written`: the model's text it was cut from, as written — line breaks, spaces and
    /// Markdown kept; a screen joins the pieces as they are (a panel before it joins `text` with spaces).
    Phrase {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        written: Option<String>,
    },
    /// A piece of the answer only shown, not said: a screen's details (dialog/voice_part.rs), as the model wrote them.
    /// A panel before it ignores it, and the chat's line brings the whole answer.
    Details { written: String },
    /// The phrases from here on are only said (core/private.rs; the door's `private`): whoever shows or keeps the
    /// answer has `instead` in their place. `home`: only a voice of the home may say them. `shown`: the phrase was
    /// typed, and the screen it was typed on shows them while it is open. A panel before it shows them as they come,
    /// and `done` brings the line.
    Private {
        instead: String,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        home: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        shown: bool,
    },
    /// Pictures beside the private words, for the screen the phrase was typed on (the door's `given`).
    Given { things: Vec<serde_json::Value>, until: u64 },
    /// A tool works: its short name for people in the talk's language (thinking/words.rs `tool`, an app's or a
    /// connection's own title); none when it has none, and the screen says a plain «Смотрю…» (the hand check of
    /// 11.12, finding 20). Never the tool's id.
    Tool {
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// What is being done now: `kind`, and with it a `site` or a `name` (door/doing.rs; docs/plans/chat-flow.md,
    /// section 1). It comes after `tool` and in its place: a screen that knows it says its line by it, one from before
    /// it goes on by `tool`.
    Doing(crate::door::Doing),
    Done {
        said: String,
        /// The answer as the model wrote it, when its phrases carried `written`: what a screen shows in place of
        /// `said`, which stays the spoken words.
        #[serde(skip_serializing_if = "Option::is_none")]
        written: Option<String>,
        by: &'static str,
        ms: u64,
        /// The work the phrase began or added to, when it did (docs/plans/audio-interface.md, «Пульт»).
        #[serde(skip_serializing_if = "Option::is_none")]
        work: Option<String>,
        /// The answer asks: the device's question is open, the panel listens for the answer
        /// (docs/plans/audio-interface-2.md, «К3»).
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        asks: bool,
        /// A work's question nobody answered, asked once more after this answer: the panel says it and listens.
        #[serde(skip_serializing_if = "Option::is_none")]
        remind: Option<String>,
        /// Said in the closed window and not taken (window.rs): nobody answers it, nothing kept it.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        dropped: bool,
    },
    /// The panel's own action «Чутьё» `command` picked among the phrases on its screen (docs/plans/widgets-apps.md,
    /// stage 3): the panel runs it as if its phrase was said. Only the talk route sends it, before `done`.
    Action { id: String },
    Error {
        message: String,
        /// The failure's own words, when it has them (`SpokenFailure`: no model on the line, the plan's limit): said
        /// in place of «Не получилось ответить. Подробности в чате.» (owner's hand check 01.12).
        #[serde(skip_serializing_if = "Option::is_none")]
        spoken: Option<String>,
    },
}

/// Whether an answer ends with a question: the microphone listens after it.
pub fn ends_with_question(text: &str) -> bool {
    text.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '»' | '"' | ')' | ']' | '”' | '\''))
        .ends_with(['?', '？'])
}

/// The end of a spoken answer on a device: whether it asks, and the reminder of a work's question nobody answered — once,
/// and never on top of a new question. `brain` — the brain answered: its question is the device's now.
pub(crate) fn closing(parts: &Parts, device: &str, said: &str, voice: bool, brain: bool) -> (bool, Option<String>) {
    let asks = ends_with_question(said);
    if !voice {
        return (asks, None);
    }
    if asks {
        // A background tool's «Запускать?» asked in this answer stays the device's question: «да» runs it.
        let run = parts.talk.asked.open(device).is_some_and(|question| question.kind == asked::Kind::Run);
        if brain && !run {
            // Its words stay with it: the device's picture shows the question open (talk/recent.rs).
            let question = asked::Pending { question: Some(last_sentence(said)), ..asked::Pending::default() };
            parts.talk.asked.ask_with(device, "", asked::Kind::Talk, question);
        }
        return (true, None);
    }
    // The person was told how to give a yes that did not count: the device listens for it.
    if parts.talk.tries_again(device) {
        return (true, None);
    }
    (false, parts.talk.remind(device))
}

/// The last sentence of an answer — its question —, at most `QUESTION_CHARS`.
fn last_sentence(said: &str) -> String {
    const QUESTION_CHARS: usize = 200;
    let said = said.trim();
    let body = said.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '?' | '？' | '»' | '"' | ')'));
    let start =
        body.rfind(['.', '!', '?', '…']).map_or(0, |at| at + body[at..].chars().next().map_or(1, char::len_utf8));
    let sentence = said[start..].trim();
    let mut kept: Vec<char> = sentence.chars().collect();
    if kept.len() > QUESTION_CHARS {
        kept = kept.split_off(kept.len() - QUESTION_CHARS);
        kept.insert(0, '…');
    }
    kept.into_iter().collect()
}

/// The brain of a talk: where its question goes and which model answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brain {
    pub by: Place,
    pub what: String,
}

impl Brain {
    /// The fast profile's, as the station's conversation names it.
    pub(crate) fn of(parts: &Parts) -> Brain {
        let brain = parts.dialog.brain();
        let slot = brain.profiles.fast.as_ref();
        let cloud = slot.map_or(brain.cloud, |slot| slot.cloud);
        let what = slot.map(|slot| slot.model.clone()).unwrap_or_else(|| brain.models.fast.clone());
        Brain { by: if cloud { Place::Cloud } else { Place::Own }, what }
    }

    /// The smart profile's: the model that answers once «Чутьё» says `think` (thinking/turn.rs).
    pub(crate) fn smart_of(parts: &Parts) -> Brain {
        let brain = parts.dialog.brain();
        let slot = brain.profiles.smart.as_ref();
        let cloud = slot.map_or(brain.cloud, |slot| slot.cloud);
        let what = slot.map(|slot| slot.model.clone()).unwrap_or_else(|| brain.models.smart.clone());
        Brain { by: if cloud { Place::Cloud } else { Place::Own }, what }
    }

    pub(crate) fn place(&self) -> &'static str {
        if self.by == Place::Cloud {
            "cloud"
        } else {
            "home"
        }
    }
}

/// An answer on its way: its events as they come. Dropping `cancel`'s guard — the panel closed the stream — stops it.
pub struct Talk {
    pub events: mpsc::UnboundedReceiver<TalkEvent>,
    pub cancel: CancellationToken,
}

/// A phrase goes to the talk layer's rules first (docs/plans/audio-interface.md, «Порядок разбора»): the answer to
/// the computer's question, the open door, the works' words — what they take never reaches the model. The rest goes
/// to the brain; the answer comes as events. Refused in words when no model is chosen.
pub fn begin(parts: &Parts, principal: &Principal, mut turn: Turn) -> Result<Talk, ApiError> {
    let carries = turn.carries();
    // The layer's rules and words are the phrase's language's; its origin keeps it for the works begun from it and the
    // request's journal.
    let language = turn.origin.language.clone().unwrap_or_else(|| crate::locale::of_phrase(None, None, &turn.text));
    parts.talk.turn_in(&turn.origin, &language);
    turn.origin.language = Some(language);
    // What came with it is told from what comes with the next one, said before this one is answered.
    if carries && turn.origin.turn.is_none() {
        turn.origin.turn = Some(format!("chat-{}", crate::utils::ids::uuid()));
    }
    // The question its yes would answer, and what the person sees and hears at this moment (allow.rs).
    parts.talk.phrase_came(&turn.origin, turn.origin.why == Some(origin::Why::Barge));
    // A work this phrase hands over keeps it as said (`Work.said`).
    parts.talk.works().phrase_said(&turn.origin, &turn.text);
    // A phrase the microphone heard by itself goes through the closed window first: what it does not take, nothing
    // keeps (docs/plans/audio-interface-2.md, «К2»).
    if let Some(talk) = (!carries).then(|| window::begin(parts, principal, &turn)).flatten() {
        return Ok(talk);
    }
    // The brain's question is answered now — or the person went on with the button: it is not awaited any more.
    let device = &turn.origin.device;
    if parts.talk.asked.open_any(device).is_some_and(|question| question.kind == asked::Kind::Talk) {
        parts.talk.asked.take(device);
    }
    if let Some(talk) = (!carries).then(|| by_rules(parts, principal, &turn)).flatten() {
        return Ok(talk);
    }
    if let Some(talk) = to_its_agent(parts, principal, &turn) {
        return Ok(talk);
    }
    answer(parts, principal, turn, true)
}

/// A person and a live model said this to each other, and nobody asked Thinking (`Told::Aside`): a line of the chat it
/// was said in, with the model named under it, and the short memory of `key`.
pub(crate) fn keep_aside(parts: &Parts, principal: &Principal, turn: &Turn, key: crate::dialog::TalkKey, said: &str) {
    let trip = (parts.journal)(RequestStart {
        device: turn.origin.device.clone(),
        session: None,
        kind: RequestKind::Voice,
        text: Some(turn.text.clone()),
        parent: None,
    });
    if let Some(heard) = &turn.heard {
        trip.heard_before(heard.by, heard.what.as_deref(), heard.ms.unwrap_or(0));
    }
    trip.set_origin(turn.origin.clone().of(principal).for_journal());
    trip.routed(Some("chat"), "model");
    // The model that heard it is the one that answered.
    trip.step(RequestPhase::Think, Some(Place::Cloud), turn.heard.as_ref().and_then(|heard| heard.what.as_deref()));
    trip.answered(said);
    trip.finish_unclaimed(RequestStatus::Answered, None);
    parts.dialog.remember(key, &turn.text, said, crate::dialog::AnsweredBy::Model, None);
}

/// The brain answers a phrase the rules did not take: read first when it is about the works (`read`; the window has
/// read it already), else the model with its tools. The answer comes as events.
pub(crate) fn answer(parts: &Parts, principal: &Principal, turn: Turn, read: bool) -> Result<Talk, ApiError> {
    let with_files = !turn.files.is_empty();
    if !parts.dialog.enabled() {
        return Err(ApiError::conflict(crate::tr!(plugins::no_model_chosen)));
    }
    let key = parts.talk.key_of(&turn, principal);
    if turn.fresh {
        parts.dialog.forget(&key);
        parts.talk.subject_over(&key);
    }
    let brain = Brain::of(parts);
    let kind = if turn.origin.via == Via::Voice { RequestKind::Voice } else { RequestKind::Text };
    // The files' words and text are the model's: the journal and the chat keep the person's words (or the files'
    // names), the line's card the files.
    let said = turn.said(&parts.talk);
    let pack = pack::of(parts.talk.lang(&turn.origin.device));
    // As a model that does not see pictures gets it; a seeing one gets the pictures with their own question (below).
    let words = marks::for_model(&turn.origin).told(&turn.text);
    let to_model = if with_files { attach::question(&words, &turn.files, pack, &[]) } else { words.clone() };
    if with_files {
        parts.talk.attached(&turn.origin, &turn.files);
    }
    if turn.carries() {
        parts.talk.spoken_of(&key, &turn.files, &turn.origin);
    }
    // «Своё» whatever the mode: a talk without a station never goes to Yandex.
    let trip = (parts.journal)(RequestStart {
        device: turn.origin.device.clone(),
        session: None,
        kind,
        text: Some(said.clone()),
        parent: None,
    });
    if let Some(heard) = &turn.heard {
        trip.heard_before(heard.by, heard.what.as_deref(), heard.ms.unwrap_or(0));
    }
    trip.set_origin(turn.origin.clone().of(principal).for_journal());
    trip.routed(Some("chat"), "model");
    trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
    let started = Instant::now();
    let since = crate::utils::time::now_ms();
    let (events, receiver) = mpsc::unbounded_channel();
    let _ = events.send(TalkEvent::Start { request: trip.id(), by: brain.place() });
    let cancel = CancellationToken::new();
    let toolbox = tools::toolbox(tools::Deps {
        parts: parts.clone(),
        principal: principal.clone(),
        text: said.clone(),
        origin: turn.origin.clone().of(principal),
        trip: trip.clone(),
        events: events.clone(),
        brain: brain.clone(),
        kind: turn.tools,
        // The home's devices as Thinking knows them: where a speaker's own can be done, and the computer's own hands.
        speakers: parts.talk.home_devices(),
        titles: None,
    });
    // What stands in front of the person: a project's desk by the apps' ids (docs/plans/widgets-apps.md, stage 2), the
    // result their words point at.
    let desk = parts.talk.in_front(&turn.origin, None);
    // The answer as the model writes it goes to the screen and the chat; its phrases, cleaned, to the voice.
    let written = crate::dialog::AsWritten::new();
    // On a screen the voice says the answer's first part, the rest is only shown (dialog/voice_part.rs).
    let aloud = crate::dialog::Aloud::of(turn.screen, &turn.text);
    let max_tokens = if aloud == crate::dialog::Aloud::All { None } else { Some(crate::dialog::SCREEN_MAX_TOKENS) };
    let context = DialogContext {
        desk,
        written: Some(written.clone()),
        aloud,
        language: turn.origin.language.clone(),
        brings: turn.carries(),
        ..answer_context()
    };
    let context = DialogContext { max_tokens: max_tokens.or(context.max_tokens), ..context };
    // The message's pictures go to the model only when it sees them (docs/plans/chat-attach.md, section 8).
    let marked = parts.talk.shots_of_marks(turn.origin.marks.as_ref().map(|marks| marks.set.as_str()));
    let of = |content: attach::Content| turn.files.iter().any(|file| file.content == content);
    let film = of(attach::Content::Film);
    let pictured = !marked.is_empty() || film || of(attach::Content::Picture);
    let sees = pictured && parts.dialog.sees_pictures(&context);
    let mut to_model = to_model;
    for note in [(!marked.is_empty()).then_some(marks::BLIND), film.then_some(subject::FILM_UNSEEN)] {
        to_model.extend(note.map(|note| format!("\n\n{note}")));
    }
    // A phrase about the works is read first: the layer does and says it (reader.rs).
    let reader =
        parts.talk.reader().filter(|reader| read && !turn.carries() && reader.wants(&turn.origin.device, &turn.text));
    let origin = turn.origin.clone().of(principal);
    let (parts, answering) = (parts.clone(), cancel.clone());
    tokio::spawn(async move {
        if let Some(reader) = reader {
            let read = tokio::select! {
                _ = answering.cancelled() => {
                    trip.finish_unclaimed(RequestStatus::Cancelled, None);
                    return;
                }
                read = reader.read(&key, origin, &turn.text, context.clone(), answering.clone()) => read,
            };
            if let Some(read) = read {
                trip.step(RequestPhase::Tool, Some(Place::Own), Some("talk:read"));
                if turn.voice {
                    let voice = parts.voice.own_choice().map(|choice| choice.voice);
                    trip.step(RequestPhase::Speak, Some(Place::Own), voice.as_deref());
                }
                trip.answered(&read.said);
                trip.finish_unclaimed(RequestStatus::Answered, None);
                let _ = events.send(TalkEvent::Phrase { text: read.said.clone(), written: None });
                let ms = started.elapsed().as_millis() as u64;
                let work = parts.talk.touched_since(&turn.origin, since);
                let (asks, remind) = closing(&parts, &turn.origin.device, &read.said, turn.voice, false);
                let _ = events.send(TalkEvent::Done {
                    said: read.said,
                    written: None,
                    by: brain.place(),
                    ms,
                    work,
                    asks,
                    remind,
                    dropped: false,
                });
                return;
            }
        }
        let (to_model, context) = if sees {
            let things: Vec<subject::Thing> = turn.files.iter().map(subject::Thing::of_file).collect();
            let layer = parts.talk.clone();
            let drawn = tokio::task::spawn_blocking(move || layer.shots_of(&things, &[], subject::FRAMES)).await;
            let mut shots = drawn.unwrap_or_default();
            shots.extend(marked);
            if shots.is_empty() {
                (to_model, context)
            } else {
                let was_seen = |file: &&attach::AttachedFile| shots.iter().any(|shot| shot.name == file.address);
                let seen: Vec<String> = turn.files.iter().filter(was_seen).map(|file| file.id.clone()).collect();
                let mut seeing =
                    if with_files { attach::question(&words, &turn.files, pack, &seen) } else { words.clone() };
                let unseen =
                    |file: &attach::AttachedFile| file.content == attach::Content::Film && !seen.contains(&file.id);
                let unseen = turn.files.iter().any(unseen).then(|| subject::FILM_UNSEEN.to_string());
                for note in [subject::order(&shots).map(|order| format!("[{order}]")), unseen] {
                    seeing.extend(note.map(|note| format!("\n\n{note}")));
                }
                let pictures = shots.into_iter().map(|shot| shot.picture).collect();
                let given = crate::dialog::Pictures { pictures, blind: to_model };
                (seeing, DialogContext { pictures: Some(given), ..context })
            }
        } else {
            (to_model, context)
        };
        let mut phrases = parts.dialog.answer(&key, &to_model, context, answering.clone(), toolbox);
        let mut said: Vec<String> = Vec::new();
        let mut writing = crate::dialog::Writing::new(Some(written));
        loop {
            let next = tokio::select! {
                _ = answering.cancelled() => {
                    trip.finish_unclaimed(RequestStatus::Cancelled, None);
                    return;
                }
                next = phrases.next() => next,
            };
            match next {
                Some(Ok(text)) => {
                    // The journal and the chat keep the answer as written: its paragraphs, lists and code; and what
                    // the voice said of it, apart.
                    let piece = writing.piece(&text);
                    trip.answered(writing.text());
                    trip.voiced(&writing.voice());
                    let Some(voice) = piece.voice else {
                        let _ = events.send(TalkEvent::Details { written: piece.written });
                        continue;
                    };
                    if said.is_empty() && turn.voice {
                        let voice = parts.voice.own_choice().map(|choice| choice.voice);
                        trip.step(RequestPhase::Speak, Some(Place::Own), voice.as_deref());
                    }
                    said.push(voice.clone());
                    let _ = events.send(TalkEvent::Phrase { text: voice, written: Some(piece.written) });
                }
                Some(Err(error)) => {
                    if answering.is_cancelled() {
                        trip.finish_unclaimed(RequestStatus::Cancelled, None);
                        return;
                    }
                    let message: String = parts.secrets.redact(&format!("{error:#}")).chars().take(300).collect();
                    let spoken = crate::talk::pack::spoken_of(&error);
                    let pack = pack::of(parts.talk.lang(&turn.origin.device));
                    broke_off(&trip, pack, writing.text(), spoken.as_deref(), &message);
                    let _ = events.send(TalkEvent::Error { message, spoken });
                    return;
                }
                None => {
                    let silent = said.is_empty() && writing.text().is_empty();
                    let status = if silent { RequestStatus::Silent } else { RequestStatus::Answered };
                    trip.finish_unclaimed(status, None);
                    let ms = started.elapsed().as_millis() as u64;
                    let work = parts.talk.touched_since(&turn.origin, since);
                    let said = said.join(" ");
                    // A work's line («Делаю: … Что-то ещё добавить?») is the layer's question, not the brain's.
                    let (asks, remind) = closing(&parts, &turn.origin.device, &said, turn.voice, work.is_none());
                    let written = Some(writing.text().to_string()).filter(|text| !text.is_empty());
                    let _ = events.send(TalkEvent::Done {
                        said,
                        written,
                        by: brain.place(),
                        ms,
                        work,
                        asks,
                        remind,
                        dropped: false,
                    });
                    return;
                }
            }
        }
    });
    Ok(Talk { events: receiver, cancel })
}

/// How the model answers a talk: the fast profile, a few spoken sentences, the home's clock (the time zone a station
/// named last; none — the computer's own clock: it is the hub). The chat's chip asks by it whether the model sees.
pub fn answer_context() -> DialogContext {
    DialogContext {
        spoken: true,
        timezone: crate::dialog::llm::limits::home_timezone(),
        profile: Some(ModelProfile::Fast),
        channel: crate::dialog::Channel::Computer,
        // A spoken answer: a few sentences (docs/plans/audio-interface.md, decision 14).
        max_tokens: Some(crate::dialog::SPEECH_MAX_TOKENS),
        ..DialogContext::default()
    }
}

/// The phrase as the talk layer's rules take it, without the model: the answer to the computer's question (a phrase
/// said after it, `answer`), the works' words. None — the brain's.
fn by_rules(parts: &Parts, principal: &Principal, turn: &Turn) -> Option<Talk> {
    let rules = rules::TalkRules::new(&parts.talk);
    let device = turn.origin.device.clone();
    let normalized = crate::skills::text::normalize(&turn.text);
    let answer = (turn.origin.activator == Activator::Answer).then(|| rules.answer_on(&normalized, &device)).flatten();
    let heard = answer.or_else(|| rules.hear(&normalized, &turn.origin))?;
    Some(by_heard(parts, principal, turn, rules, heard))
}

/// Marks on things of a task go straight to its agent (docs/plans/file-marks.md, section 4): a list of changes is work,
/// and nobody retells it on the way. None: it carries no marks, or was said in no task, and the model has it.
fn to_its_agent(parts: &Parts, principal: &Principal, turn: &Turn) -> Option<Talk> {
    turn.origin.marks.as_ref()?;
    let work = parts.talk.works().in_task(turn.origin.task.as_deref()?).pop()?;
    if !matches!(work.kind.as_str(), works::APP | works::FOLDER | works::SYSTEM) {
        return None;
    }
    let layer = parts.talk.clone();
    layer.spoken_of(&layer.key_of(turn, principal), &turn.files, &turn.origin);
    let mut said = Turn { text: turn.said(&layer), ..turn.clone() };
    if !turn.files.is_empty() {
        layer.attached(&turn.origin, &turn.files);
        let files = layer.files_with(&turn.origin);
        if let Some(marks) = &mut said.origin.marks {
            marks.words = attach::brief_with(&marks.words, &files, pack::of(layer.lang_of_origin(&turn.origin)));
        }
    }
    let words = said.text.clone();
    Some(by_layer(parts, principal, &said, "talk:marks", move |origin| async move {
        layer.give_marks(origin, &work, &words).await
    }))
}

/// The part of a phrase as it was said that the normalized words `captured` stand for; the captured words when they
/// are not found in it.
pub(crate) fn as_said(original: &str, captured: &str) -> String {
    let target: Vec<&str> = captured.split_whitespace().collect();
    if target.is_empty() {
        return captured.to_string();
    }
    let words: Vec<&str> = original.split_whitespace().collect();
    let flat: Vec<(String, usize)> = words
        .iter()
        .enumerate()
        .flat_map(|(at, word)| {
            crate::skills::text::normalize(word)
                .split_whitespace()
                .map(|part| (part.to_string(), at))
                .collect::<Vec<_>>()
        })
        .collect();
    let found = (0..flat.len().saturating_sub(target.len() - 1))
        .find(|&from| flat[from..from + target.len()].iter().zip(&target).all(|((part, _), word)| part == word));
    match found {
        Some(from) => {
            let (first, last) = (flat[from].1, flat[from + target.len() - 1].1);
            words[first..=last].join(" ").trim_end_matches([',', ';']).to_string()
        }
        None => captured.to_string(),
    }
}

/// A line of the layer's own said to a phrase, with nothing done: a request of the journal, and the device listens on
/// while its question waits.
pub(crate) fn by_line(parts: &Parts, principal: &Principal, turn: &Turn, line: String) -> Talk {
    by_layer(parts, principal, turn, "talk:works", move |_| async move { line })
}

/// What the layer's rules heard in a phrase, done and said: a request of the journal, the work's line in the history.
pub(crate) fn by_heard(
    parts: &Parts,
    principal: &Principal,
    turn: &Turn,
    rules: Arc<rules::TalkRules>,
    heard: rules::Heard,
) -> Talk {
    let text = turn.origin.told(&turn.text);
    // Words given to a work go as said, with their dots and case (the hand check of 27.11: «numbers.txt» reached
    // Claude Code as «numbers txt»); the rules read the normalized phrase.
    let heard = match heard {
        rules::Heard::Add { text: added, thing } => rules::Heard::Add { text: as_said(&text, &added), thing },
        heard => heard,
    };
    by_layer(parts, principal, turn, "talk:works", move |origin| async move {
        rules.act(heard, origin).await.unwrap_or_default()
    })
}

/// A phrase the layer does by itself, by `rule`: a request of the journal, what was done said, the work's line in the
/// history.
fn by_layer<Done>(
    parts: &Parts,
    principal: &Principal,
    turn: &Turn,
    rule: &str,
    act: impl FnOnce(Origin) -> Done,
) -> Talk
where
    Done: std::future::Future<Output = String> + Send + 'static,
{
    let device = turn.origin.device.clone();
    let origin = turn.origin.clone().of(principal);
    let trip = journal(parts, turn, &origin.clone().for_journal(), "plugins", rule);
    let (events, receiver) = mpsc::unbounded_channel();
    let _ = events.send(TalkEvent::Start { request: trip.id(), by: "home" });
    let cancel = CancellationToken::new();
    let (parts, started, since, voice) = (parts.clone(), Instant::now(), crate::utils::time::now_ms(), turn.voice);
    let (key, text) = (parts.talk.key_of(turn, principal), turn.origin.told(&turn.text));
    let acting = act(origin.clone());
    tokio::spawn(async move {
        let said = acting.await;
        if said.is_empty() {
            trip.finish_unclaimed(RequestStatus::Silent, None);
        } else {
            // The conversation goes on with the brain: it knows what the layer did — the work's line, not the phrase.
            let kept = parts.talk.fact_since(&device, since);
            let remembered = kept.as_deref().unwrap_or(&said);
            parts.dialog.remember(&key, &text, remembered, crate::dialog::AnsweredBy::Skill, None);
            spoken(&parts, &trip, voice, &said);
            let _ = events.send(TalkEvent::Phrase { text: said.clone(), written: None });
        }
        let work = parts.talk.touched_since(&origin, since);
        let ms = started.elapsed().as_millis() as u64;
        let (asks, remind) =
            if said.is_empty() { (false, None) } else { closing(&parts, &device, &said, voice, false) };
        let _ =
            events.send(TalkEvent::Done { said, written: None, by: "home", ms, work, asks, remind, dropped: false });
    });
    Talk { events: receiver, cancel }
}

/// A request of the journal for a phrase the layer takes: where it was heard, where it came from, which rule.
pub(crate) fn journal(
    parts: &Parts,
    turn: &Turn,
    origin: &Origin,
    route: &str,
    rule: &str,
) -> Arc<crate::core::requests::RequestHandle> {
    let kind = if turn.origin.via == Via::Voice { RequestKind::Voice } else { RequestKind::Text };
    let trip = (parts.journal)(RequestStart {
        device: turn.origin.device.clone(),
        session: None,
        kind,
        text: Some(turn.text.clone()),
        parent: None,
    });
    if let Some(heard) = &turn.heard {
        trip.heard_before(heard.by, heard.what.as_deref(), heard.ms.unwrap_or(0));
    }
    trip.set_origin(origin.clone());
    trip.routed(Some(route), "own");
    trip.step(RequestPhase::Think, Some(Place::Own), Some(rule));
    trip
}

/// An answer that broke off ends its request: the journal keeps what went wrong, and the chat says it after what was
/// written so far, in words for people where the failure is of a known kind. The voice says «Подробности в чате.», and
/// a phrase never stands there with silence under it.
pub(crate) fn broke_off(
    trip: &crate::core::requests::RequestHandle,
    pack: &pack::Pack,
    written: &str,
    spoken: Option<&str>,
    message: &str,
) {
    let known = crate::dialog::brain::known_problem(message);
    let why = pack::failed_line(pack, spoken, known.as_deref().unwrap_or(message));
    let line = if written.trim().is_empty() { why } else { format!("{}\n\n{why}", written.trim()) };
    trip.answered(&line);
    trip.finish_unclaimed(RequestStatus::Failed, Some(message));
}

/// The layer's phrase is said: the voice's step when the computer says it, the answer in the journal.
pub(crate) fn spoken(parts: &Parts, trip: &crate::core::requests::RequestHandle, voice: bool, said: &str) {
    if voice {
        let voice = parts.voice.own_choice().map(|choice| choice.voice);
        trip.step(RequestPhase::Speak, Some(Place::Own), voice.as_deref());
    }
    trip.answered(said);
    trip.finish_unclaimed(RequestStatus::Answered, None);
}

#[cfg(test)]
mod as_said_tests {
    #[test]
    fn words_given_to_a_work_keep_their_dots_and_case() {
        let said = super::as_said("И допиши в numbers.txt слово «конец»", "в numbers txt слово конец");
        assert_eq!(said, "в numbers.txt слово «конец»");
        assert_eq!(super::as_said("и ещё крупнее", "крупнее"), "крупнее");
        assert_eq!(super::as_said("что-то другое", "не то"), "не то");
    }
}

#[cfg(test)]
mod ear_tests {
    use super::*;

    fn turn(activator: Activator, device: &str, heard: Option<Heard>) -> Turn {
        let mut origin = Origin::computer(activator);
        origin.device = device.to_string();
        origin.via = if activator == Activator::Text { Via::Text } else { Via::Voice };
        Turn {
            text: "Сделай гиджет".into(),
            origin,
            heard,
            voice: false,
            screen: true,
            fresh: false,
            named: false,
            tools: crate::skills::tools::ToolsKind::Conversation,
            files: Vec::new(),
        }
    }

    /// The hand check of 11.12, V2: a phrase heard by ear names the recognition that heard it; a typed one none.
    #[test]
    fn a_phrase_heard_by_ear_names_its_recognition_and_a_typed_one_none() {
        assert_eq!(ear_of(&turn(Activator::Text, COMPUTER, None)), None);
        let own = Heard { by: Place::Own, ms: Some(300), what: Some("gigaam-v3".into()) };
        assert_eq!(
            ear_of(&turn(Activator::Button, COMPUTER, Some(own))).as_deref(),
            Some("speech recognition on this home's computer, gigaam-v3")
        );
        let cloud = Heard { by: Place::Cloud, ms: None, what: None };
        assert_eq!(
            ear_of(&turn(Activator::Button, COMPUTER, Some(cloud))).as_deref(),
            Some("speech recognition in the cloud")
        );
        assert_eq!(
            ear_of(&turn(Activator::Word, "kitchen", None)).as_deref(),
            Some("the speaker's own speech recognition")
        );
    }

    /// The device's latest phrase keeps how it was heard; a newer one, or a typed one, ends it.
    #[test]
    fn the_ear_is_the_latest_phrases() {
        let works = works::Works::open(None);
        works.phrase_on("kitchen", "Сделай гиджет");
        works.heard_by("kitchen", "Сделай гиджет", Some("ear".into()));
        assert_eq!(works.ear_now("kitchen").as_deref(), Some("ear"));
        works.phrase_on("kitchen", "Цитата дня");
        assert_eq!(works.ear_now("kitchen"), None, "a newer phrase");
        works.heard_by("kitchen", "Цитата дня", None);
        assert_eq!(works.ear_now("kitchen"), None, "typed");
        assert_eq!(works.ear_now("hall"), None);
    }
}
