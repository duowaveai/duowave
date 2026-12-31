//! The chat's routes (docs/plans/own-agent/home-agent.md, stages 6 and 8): what the panel's «Чат» and «Проекты» draw.
//! The lines are the talk's (src/talk/chat.rs); a work's line carries the same card as «Сейчас» and the phone
//! (`card_of`, this protocol's), drawn as the work is now. The latest line of a work is drawn whole; its earlier lines
//! fold into one line each. A thing the workshop makes is drawn live beside its card, and what it waits for — keys, and
//! plain settings its manifest marks required — gets a form: a key goes straight into the safe, never into the chat's
//! words and never to the model.
//!
//! - `GET /api/v1/talk/threads` → `{main, projects}`: the person's general chat (their own and the home's shared one
//!   drawn as one) and their projects, the latest first, each with its last line and how many of its works wait for
//!   the person or go on.
//! - `POST /api/v1/talk/threads {title}` — a new project, with its folder `Projects/<name>` in DuoWave's home folder.
//! - `PATCH /api/v1/talk/threads/{id} {title?, archived?}` — a project renamed, archived or brought back.
//! - `DELETE /api/v1/talk/threads/{id}` — a project goes with its chat, its tasks and their results; its folder stays.
//!   `GET …/holds` → `{tasks, results}`: how many of them, for the question before it.
//! - `GET /api/v1/talk/threads/{id}/messages?before=&limit=` → `{thread, lines, more, kept}`: the newest lines
//!   before a line, in time order; `kept` false — the memory is paused, the chat keeps no words now. What was said
//!   inside a task is not among them (docs/plans/task-threads.md, section 3): a task has one row here, on the line that
//!   says a run of it began, as it stands now, and the line of a run's end with what it made. A task's own talk is
//!   `GET /api/v1/talk/tasks/{task}/messages` (tasks.rs).
//! - `POST /api/v1/talk/threads/{id}/settings {draft, values: {key: value}}` — what a thing of the workshop waits for,
//!   all at once: the keys into the safe, the plain ones among the apps' settings. The chat gets the line «Ключ …
//!   сохранён» or «Сохранено: …»; once nothing waits, the work's question asks to put it on the desk (talk/ready.rs).
//!   `POST …/key {draft, key, value}` is the same for one key.
//!
//! - `PUT /api/v1/talk/focus {thread, task?, about?, timer?}` — the project a screen shows, the task, the result and the
//!   regular task open there
//!   (null — none): the computer's own ear says its phrases there for 10 minutes; the panel says it again while they
//!   stay open.
//! - `POST /api/v1/talk/offers/{line} {start: n | decline: true | resume: true}` — the person's answer to a card of
//!   things to do an app put into their chat (docs/plans/day-offers.md, src/talk/offers.rs), once. «Начать» says the
//!   item's phrase first, as typed, then answers here.
//!
//! A phrase is said into a chat by `POST /api/v1/talk` with `thread` (src/talk/routes.rs). The live channel's
//! `talk.changed` says a chat changed. The right is the talk's (`use:chat`); a key is the admin's (`plugins.manage`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{card_handed, Beside, Client, ClientCard};
use crate::bus::Bus;
use crate::core::identity::permissions::{use_of, PLUGINS_MANAGE};
use crate::core::identity::Principal;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::plugins::workshop::Workshop;
use crate::plugins::PluginHost;
use crate::settings::definitions::ROOMS;
use crate::skills::capabilities::CapabilityName;
use crate::skills::own::timers_skill::TimersSkill;
use crate::skills::SkillsService;
use crate::stations::StationsService;
use crate::talk::chat::{names_a_rule, Chat, ProjectFolders};
use crate::talk::path::Path as RunPath;
use crate::talk::result_view::{AboutView, Look, ResultView, Views};
use crate::talk::shown;
use crate::talk::tasks::{TaskRow, Tasks};
use crate::talk::threads::{self, Message, NewMessage, Thread, ThreadKind, Who};
use crate::talk::works::{Work, WorkState, WORKSHOP};
use crate::talk::TalkLayer;
use crate::utils::time::now_ms;

crate::route_needs!(
    Arc<Chat>,
    Arc<TalkLayer>,
    Arc<Workshop>,
    Arc<PluginHost>,
    Arc<StationsService>,
    Arc<SkillsService>,
    Arc<Bus>
);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/talk/threads", get(list).post(create))
        .route("/api/v1/talk/threads/{id}", axum::routing::patch(update).delete(remove))
        .route("/api/v1/talk/threads/{id}/holds", get(holds))
        .route("/api/v1/talk/threads/{id}/messages", get(lines))
        .route("/api/v1/talk/threads/{id}/key", post(key))
        .route("/api/v1/talk/threads/{id}/settings", post(fill))
        .route("/api/v1/talk/focus", axum::routing::put(focus))
        .route("/api/v1/talk/offers/{line}", post(offer_answer))
        .route("/api/v1/talk/messages/{line}/show", post(show))
}

/// A page of lines at most.
const PAGE: usize = 60;
/// A line's words in the list of projects.
const LAST_CHARS: usize = 120;

/// The projects' folders on the disk: the home folder's `Projects` at this path.
pub struct HomeProjects(pub PathBuf);

impl ProjectFolders for HomeProjects {
    fn make(&self, names: &[String]) -> Result<String, String> {
        std::fs::create_dir_all(&self.0).map_err(|error| error.to_string())?;
        for name in names {
            match std::fs::create_dir(self.0.join(name)) {
                Ok(()) => return Ok(name.clone()),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Err("every name is taken".into())
    }

    fn names(&self) -> Vec<String> {
        let entries = std::fs::read_dir(&self.0).into_iter().flatten().flatten();
        let mut names: Vec<String> = entries
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    fn rename(&self, from: &str, to: &str) -> Result<(), String> {
        let to = self.0.join(to);
        // A rename would take the place of an empty folder.
        if to.symlink_metadata().is_ok() {
            return Err("the name is taken".into());
        }
        std::fs::rename(self.0.join(from), to).map_err(|error| error.to_string())
    }
}

/// A thread for the panel: its words, its last line, its works.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadView {
    pub id: String,
    pub kind: ThreadKind,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub archived: bool,
    pub created_at: u64,
    pub updated_at: u64,
    /// The last line, short: «Письмо хозяину ждёт вашего «да»».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    /// Its works that wait for the person, and that go on.
    pub waiting: usize,
    pub going: usize,
    /// The project's line under its name (docs/plans/projects-board.md, §11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    /// A project of the whole home (§10).
    pub shared: bool,
    /// Paused: its works and timers held (§6).
    pub paused: bool,
    /// Who leads its works: `agent:<id>`, `system:<id>`, `person:<id>` (§7).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
    /// The work folder its tasks go to, by id (§11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_folder: Option<String>,
    /// The person who made it, by id: they and an admin may make a shared project their own again (§10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_by: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Threads {
    pub main: ThreadView,
    pub projects: Vec<ThreadView>,
}

/// A line for the panel.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineView {
    pub id: i64,
    pub at: u64,
    pub who: Who,
    pub text: String,
    /// Where it was said: `speaker`, `computer`, `phone`, `telegram`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// The station's name, for a phrase said to a station: «Кухня».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// Whose answer it is when the device's room has a character of its own: a client draws that one's look
    /// (`GET /api/v1/character/look?character=`). None — the home's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    /// Who said it, when the home knows and it is not the person reading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<LineCard>,
    /// How a person's phrase came in: `voice` or `text` (docs/plans/landing-chat-tasks.md, §1). None on old lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// Who thought the character's answer: `{by, kind, name, place?}`, an app named by its title now. None on old
    /// lines and a work's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thought: Option<Value>,
    /// What the voice said of the character's answer, apart from `text`, which the chat shows: a screen's answer says
    /// only its first part (dialog/voice_part.rs). None on old lines, a station's and a typed question's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// What became of a person's words said into a work (docs/plans/continuous-talk-b9.md, step 5): `accepted`,
    /// `placed` (a step of its plan), `done`. None — words for no work, or an old line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub went: Option<&'static str>,
    /// The request of a phrase or its answer: «Шаги ответа» read its steps, «Все шаги» its course.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    /// The task it belongs to (docs/plans/task-threads.md, section 2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// Said inside the task: the chat's own column does not show it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub side: bool,
    /// The result the words are about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<AboutView>,
    /// The marks it carries (talk/marks.rs), each with what became of it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<crate::talk::marks::Mark>,
    /// The general words that came with them: `text` says these and the marks, each by its number.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub general: String,
    /// At a run's end: the marks it had, for an answer that says «Сделал 22 из 24» and asks under it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marked: Option<crate::talk::marks::RunMarks>,
    /// The result this line was kept as («В результаты»).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
    /// This quick answer may go to the task's agent instead: «Передать агенту».
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub give: bool,
    /// What the answer shows (docs/plans/show-in-chat.md), as it is now, at the version that was shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<ResultView>,
    /// What a tool gave and the answer did not show: a button for it, «Показать снимок».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unshown: Option<Unshown>,
    /// A program turned off that the answer told of, while it is off: «Открыть настройки».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off: Option<OffProgram>,
    /// The line says its run's last end (`last_end`): what the run came to stands here.
    #[serde(skip)]
    pub last_end: bool,
}

/// A program turned off in «Программы с ИИ», by its system's id.
#[derive(Debug, Clone, Serialize)]
pub struct OffProgram {
    pub id: String,
    pub title: String,
}

/// A thing given and not shown, by its id among the pieces held.
#[derive(Debug, Clone, Serialize)]
pub struct Unshown {
    pub id: String,
    pub look: Look,
}

/// What a line carries.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LineCard {
    /// A work's card: whole on its latest line, folded on the earlier ones (`folded`).
    #[serde(rename_all = "camelCase")]
    Work {
        work: String,
        title: String,
        /// Its state when the line was written: `working`, `ready`, `done`, `failed`…
        then: String,
        /// Folded: a later line carries this work, or the work is gone.
        folded: bool,
        /// The card as «Сейчас» draws it now; none on a folded line.
        #[serde(skip_serializing_if = "Option::is_none")]
        card: Option<Box<ClientCard>>,
        /// The workshop's draft it makes: the panel draws it live («Примерить», «На стол»).
        #[serde(skip_serializing_if = "Option::is_none")]
        draft: Option<Box<DraftCard>>,
        /// Where a workshop thing is now, read when the line is drawn: `desk` (installed), `draft` (only its draft:
        /// taken off the desk or never put there), `gone` (deleted). The chat follows it, not what the work recorded.
        #[serde(skip_serializing_if = "Option::is_none")]
        placed: Option<&'static str>,
        /// Its question waits as a sheet of its own (docs/plans/landing-chat-tasks.md §6): the row says «Ждёт вас» and
        /// has no buttons.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        sheet: bool,
        /// The line was the work's question to the person (its card's `asks`): folded, it says that the work asked
        /// then, not «передано» of a work that went (the hand check of 11.12, R3).
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        asked: bool,
        /// The task's row as it stands now, on the last line of the chat that says a run of it began: the row changes
        /// in place, whatever is said inside the task (docs/plans/task-threads.md, section 3).
        #[serde(skip_serializing_if = "Option::is_none")]
        row: Option<Box<TaskRow>>,
        /// At a run's end: what it made, as each thing is now.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        results: Vec<ResultView>,
        /// The path of a screen run, on the line that tells of it first (docs/plans/screen-path.md).
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<Box<RunPath>>,
    },
    /// A run of a task, in the task's own talk (docs/plans/task-threads.md, section 14): its beginning, its question or
    /// its end.
    #[serde(rename_all = "camelCase")]
    Run {
        work: String,
        /// Its state when the line was written.
        then: String,
        /// The line was its question.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        asked: bool,
        /// Who leads it, for people.
        agent: String,
        /// Where that agent stands, when it is the home's (`Leader::place`).
        #[serde(skip_serializing_if = "Option::is_none")]
        place: Option<&'static str>,
        /// At its end: its whole answer, when the line says less.
        #[serde(skip_serializing_if = "Option::is_none")]
        answer: Option<String>,
        /// At its end: what it made, at the version it left.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        results: Vec<ResultView>,
        /// As the chat's.
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<Box<RunPath>>,
    },
    /// A day of the general chat in one line.
    Day { day: String },
    /// A key saved by the chat's card: its name only.
    Key { title: String },
    /// The files a person's message carried (docs/plans/chat-attach.md): drawn as thumbnails under the words, a tap
    /// opens one in «Папки».
    Files { files: Vec<Value> },
    /// Things to do today from an app (docs/plans/day-offers.md): a row each with «Начать», then «Не сегодня» and
    /// «Настроить»; or, with `ask: "resume"`, the silence card with «Включить снова».
    #[serde(rename_all = "camelCase")]
    Offers {
        /// The app's id: «Настроить» opens its page.
        app: String,
        title: String,
        day: String,
        items: Vec<OfferItem>,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ask: Option<String>,
        /// The person's answer, once: `{started: n}`, `{declined: true}`, `{resume: true}`, or `{skipped: true}` when
        /// the app's next card came first. None — it waits.
        #[serde(skip_serializing_if = "Option::is_none")]
        answer: Option<Value>,
    },
    /// The window of an MCP tool's call, under the answer (docs/plans/mcp-apps.md, stage 2): the panel opens the view
    /// (`/mcp-view/<view>`) while it is `alive`; once it is gone (closed, an hour passed) the line shows the tool's
    /// text and «Окно закрыто».
    View { view: String, server: String, tool: String, text: String, alive: bool },
    /// The sentence that took back a claim of the answer above it (stage 6 of docs/plans/agent-first-decisions.md):
    /// the panel marks it as a correction.
    Correction,
    /// A task of this chat became a project (docs/plans/projects-board.md, §12): its talk went there, and the line has
    /// the way to it. None once the project is gone, or for a person who does not see it: the words stay.
    Promoted { project: String, title: String },
    /// A card under an answer (docs/architecture/cards.md, «The sources and their doors»): Thinking's `show_card`, a
    /// built-in skill's card, an app's card, a tool server's card. Its parts as this client draws them. With `app`, an
    /// app's card (its title now, and whether it stands on the desk); with `from`, the server whose card it is: the
    /// panel writes «из «…»». Neither: the character's own card.
    #[serde(rename_all = "camelCase")]
    Result {
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        parts: Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        app: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        app_title: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        on_desk: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    /// A timer the gateway keeps on the computer, under the answer that set it (docs/plans/landing-chat-tasks.md
    /// §4.4): while it is there, the card «Сейчас» draws (`timer_card`), with its taps; once gone, how it ended —
    /// `rang` at `endAt`, `cancelled`, `missed` — as the skill wrote it on the line.
    #[serde(rename_all = "camelCase")]
    Timer {
        timer: String,
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        card: Option<Box<ClientCard>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        end: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        end_at: Option<u64>,
    },
    /// The sheet before an action (docs/plans/landing-chat-tasks.md §5–§7): a line of its own under the work's row,
    /// answered by the work's question; after the answer, the hub's first word and the agent's tail.
    #[serde(rename_all = "camelCase")]
    Sheet {
        work: String,
        ask: String,
        /// `waiting`, `yes`, `no`, `expired`, `later`.
        state: String,
        sheet: Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        outcome: Option<Value>,
        folded: bool,
        dangerous: bool,
        always: bool,
        /// «Не сейчас» stands right of «Подробнее» (docs/plans/projects-board.md, §4): the question is a gate, not put
        /// off yet.
        later: bool,
        /// A question of the work stands behind it and waits for its answer now; a file's sheet (§8) is no question.
        /// A narrow window pins only such a sheet over the talk (the hand check of 11.12, finding 32).
        asks: bool,
        /// The question's id: an answer names it (docs/plans/dangerous-yes.md).
        #[serde(skip_serializing_if = "Option::is_none")]
        q: Option<String>,
        /// Whether this screen gives its yes: `here`; `unlock`, the phone's app after the phone asked; `app`, that app
        /// from a page inside it; `elsewhere`, at the computer.
        #[serde(skip_serializing_if = "Option::is_none")]
        gives: Option<crate::talk::allow::Gives>,
    },
    /// A line of the outbox (docs/plans/always-on.md, section 5): «Промолчал» with «Это надо было сказать», a
    /// suggested wish with «Да», «Распределитель»'s question with «Да», «Нет», «Всегда так» (`card.ask`). The tap's
    /// answer stays in `reaction`, so the buttons do not come back.
    Outbox {
        id: String,
        source: String,
        quiet: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        card: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reaction: Option<String>,
    },
}

/// One thing to do on a card. Its chat is read when the line is drawn: a renamed project shows its new name.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferItem {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What «Начать» says into the chat, as if typed.
    pub phrase: String,
    pub thread: String,
    /// The project's name; none — the general chat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_title: Option<String>,
    /// The chat is closed now: `archived` or `gone`. No «Начать» then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<&'static str>,
}

/// A draft of the workshop as the chat draws it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftCard {
    pub id: String,
    /// `working`, `ready`, `installed`, `parked`, `failed`…
    pub stage: String,
    /// `widget`, `skill`, `game`, `theme`.
    pub face: String,
    /// Changes when the draft does: the preview reads it again.
    pub nonce: u64,
    /// What it waits for (`SettingSpec::waited`): a field each, in one form.
    pub fields: Vec<FieldNeed>,
}

/// A field of the form: a key or a plain setting the thing waits for, never its value.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldNeed {
    pub key: String,
    pub title: String,
    /// `string`, `number`, `boolean`, `list` (items of the same fields, each with its own keys).
    pub r#type: crate::plugins::manifest::SettingType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    /// Typed only, never said or shown back.
    pub secret: bool,
    /// A key's rights, in the service's words (`needs`, as the panel's settings fields read it).
    #[serde(rename = "needs", skip_serializing_if = "Option::is_none")]
    pub rights: Option<String>,
    #[serde(rename = "where", skip_serializing_if = "Option::is_none")]
    pub r#where: Option<String>,
    /// The service refused the key given: when, and its words; the field asks again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<crate::plugins::key_refusal::Refusal>,
    /// A list's item fields.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<crate::plugins::workshop::meta::Need>,
    /// A list's items as they are now, keys as «••••••»: the form edits them and sends them back whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub thread: ThreadView,
    pub lines: Vec<LineView>,
    /// Older lines are there.
    pub more: bool,
    /// The words are kept now (the memory is on and not paused).
    pub kept: bool,
}

/// The works of each thread a person sees: how many wait for them and how many go on.
fn counts(chat: &Chat, talk: &TalkLayer, principal: &Principal) -> HashMap<String, (usize, usize)> {
    talk.settle();
    let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
    let mine = chat.main_of(principal).ok().map(|thread| thread.id);
    let home = chat.household().ok().map(|thread| thread.id);
    let mut counted: HashMap<String, (usize, usize)> = HashMap::new();
    for work in talk.works().all(None, None) {
        let thread = work.origin.thread.clone().or_else(|| home.clone()).unwrap_or_default();
        // The home's shared general chat is drawn as the person's own.
        let thread = if Some(&thread) == home.as_ref() { mine.clone().unwrap_or(thread) } else { thread };
        let entry = counted.entry(thread).or_default();
        if asking.contains(&work.id) {
            entry.0 += 1;
        } else if work.going() || work.state.queued() {
            entry.1 += 1;
        }
    }
    counted
}

fn view_of(chat: &Chat, thread: Thread, counted: &HashMap<String, (usize, usize)>) -> ThreadView {
    let last = threads::last_line(chat.db(), &thread.id)
        .ok()
        .flatten()
        .map(|line| line.text.chars().take(LAST_CHARS).collect::<String>())
        .filter(|text| !text.is_empty());
    let (waiting, going) = counted.get(&thread.id).copied().unwrap_or_default();
    let shared = thread.shared();
    ThreadView {
        shared,
        sub: thread.sub,
        paused: thread.paused_at.is_some(),
        leader: thread.leader,
        work_folder: thread.work_folder,
        made_by: thread.made_by,
        id: thread.id,
        kind: thread.kind,
        title: thread.title,
        folder: thread.folder,
        archived: thread.archived,
        created_at: thread.created_at,
        updated_at: thread.updated_at,
        last,
        waiting,
        going,
    }
}

fn signed_in(caller: &Caller) -> Result<Principal, ApiError> {
    Ok(caller.permitted(&use_of(CapabilityName::Chat))?.clone())
}

async fn list(Uses(chat): Uses<Arc<Chat>>, Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller) -> ApiResult<Threads> {
    let principal = signed_in(&caller)?;
    let counted = counts(&chat, &talk, &principal);
    let mine = chat.main_of(&principal)?;
    let mut projects: Vec<ThreadView> = chat
        .threads_of(&principal)?
        .into_iter()
        .filter(|thread| thread.kind == ThreadKind::Project)
        .map(|thread| view_of(&chat, thread, &counted))
        .collect();
    projects.sort_by_key(|thread| std::cmp::Reverse(thread.updated_at));
    Ok(ok(Threads { main: view_of(&chat, mine, &counted), projects }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Named {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    archived: Option<bool>,
    /// The line under the name; empty takes it away (docs/plans/projects-board.md, §11).
    #[serde(default)]
    sub: Option<String>,
    /// The work folder its tasks go to, by id; empty takes it away.
    #[serde(default)]
    work_folder: Option<String>,
    /// Shared with the home, or back to one's own (§10).
    #[serde(default)]
    shared: Option<bool>,
}

/// A value given, or none when it is empty: «take it away».
fn given(text: &str, most: usize) -> Option<String> {
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect();
    (!text.is_empty()).then_some(text)
}

async fn create(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<ThreadView> {
    let principal = signed_in(&caller)?;
    let named: Named = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    let mut thread = chat.create_project(&principal, named.title.as_deref().unwrap_or_default())?;
    // «Общий проект» in «Новый проект» (docs/plans/projects-board.md, §10): the home's from the start.
    if named.shared == Some(true) {
        let admin = principal.role == Some(crate::core::identity::Role::Admin);
        thread = chat.share(&principal, &thread.id, true, admin)?;
    }
    Ok(ok(view_of(&chat, thread, &counts(&chat, &talk, &principal))))
}

async fn update(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<ThreadView> {
    let principal = signed_in(&caller)?;
    let named: Named = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    let mut thread = if named.title.is_some() || named.archived.is_some() {
        chat.update_project(&principal, &id, named.title.as_deref(), named.archived)?
    } else {
        chat.own_project(&principal, &id)?
    };
    let said = crate::course::How::Said;
    if let Some(sub) = &named.sub {
        let sub = given(sub, crate::talk::plans::SUB_CHARS);
        if sub != thread.sub {
            thread = chat.set_field(&principal, &id, threads::Field::Sub(sub), said)?;
        }
    }
    if let Some(folder) = &named.work_folder {
        let folder = given(folder, 200);
        if folder != thread.work_folder {
            thread = chat.set_field(&principal, &id, threads::Field::WorkFolder(folder), said)?;
        }
    }
    if let Some(shared) = named.shared {
        let admin = principal.role == Some(crate::core::identity::Role::Admin);
        thread = chat.share(&principal, &id, shared, admin)?;
    }
    Ok(ok(view_of(&chat, thread, &counts(&chat, &talk, &principal))))
}

async fn remove(Uses(chat): Uses<Arc<Chat>>, caller: Caller, Path(id): Path<String>) -> ApiResult<Value> {
    let principal = signed_in(&caller)?;
    chat.delete_project(&principal, &caller.typed(), &id).await?;
    Ok(ok(json!({ "deleted": true })))
}

/// What goes with a project.
async fn holds(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let thread = [chat.own_project(&signed_in(&caller)?, &id)?.id];
    let tasks = talk.works().count_tasks(&thread).remove(&thread[0]).unwrap_or_default();
    let results = talk.results().and_then(|results| results.counts(&thread).remove(&thread[0])).unwrap_or_default();
    Ok(ok(json!({ "tasks": tasks, "results": results })))
}

#[derive(Debug, Default, Deserialize)]
struct Before {
    #[serde(default)]
    before: Option<i64>,
    #[serde(default)]
    limit: Option<usize>,
    /// The lines of one work only (docs/plans/projects-board.md, §12): a task's in the general chat.
    #[serde(default)]
    work: Option<String>,
    /// The lines about one result only (docs/plans/file-marks.md, section 2).
    #[serde(default)]
    about: Option<String>,
}

#[allow(clippy::too_many_arguments)]
async fn lines(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(stations): Uses<Arc<StationsService>>,
    Uses(skills): Uses<Arc<SkillsService>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<Before>,
) -> ApiResult<Page> {
    let principal = signed_in(&caller)?;
    let thread = chat.thread_for(&principal, Some(&id))?;
    let threads = chat.view_of(&principal, &thread)?;
    let limit = query.limit.unwrap_or(PAGE).clamp(1, 200);
    let given = |of: &Option<String>| of.as_deref().map(str::trim).filter(|of| !of.is_empty()).map(str::to_string);
    let found = match (given(&query.work), given(&query.about)) {
        (Some(work), _) => chat.lines_of_work(&threads, &work, query.before, limit + 1)?,
        (None, Some(result)) => chat.lines_about(&threads, &result, query.before, limit + 1)?,
        (None, None) => chat.lines(&threads, query.before, limit + 1)?,
    };
    let more = found.len() > limit;
    let found: Vec<Message> = found.into_iter().skip(usize::from(more)).collect();
    let client = Client::asked(&caller, &bus, &talk);
    let by = Drawer {
        chat: &chat,
        talk: &talk,
        workshop: &workshop,
        stations: &stations,
        timers: &skills.timers,
        principal: &principal,
        client: &client,
    };
    let mut drawn = by.draw(&found);
    by.tasks_in(&found, &mut drawn);
    drop_empty(&found, &mut drawn, &client);
    let counted = counts(&chat, &talk, &principal);
    Ok(ok(Page { thread: view_of(&chat, thread, &counted), lines: drawn, more, kept: chat.words_kept() }))
}

/// A line that only showed something says nothing once the thing is gone: it is not drawn. A card that this client does
/// not draw as a line gives its words, and is left out when it has none to add. The lines go in step.
pub(super) fn drop_empty(found: &[Message], drawn: &mut Vec<LineView>, client: &Client) {
    let only_showed = |line: &Message| line.meta.as_ref().is_some_and(|meta| meta.get(shown::RESULTS).is_some());
    let empty = |line: &LineView| line.text.is_empty() && line.card.is_none() && line.results.is_empty();
    let mut gone: Vec<i64> = found
        .iter()
        .zip(drawn.iter())
        .filter(|(line, view)| only_showed(line) && empty(view))
        .map(|(line, _)| line.id)
        .collect();
    for (line, view) in found.iter().zip(drawn.iter_mut()).filter(|(_, view)| view.text.is_empty()) {
        match words_of_card(line, view.card.as_ref(), client) {
            None => {}
            Some(words) if words.is_empty() => gone.push(line.id),
            Some(words) => view.text = words,
        }
    }
    drawn.retain(|line| !gone.contains(&line.id));
}

/// The words of a card under an answer for an app that would draw an empty bubble for it (`Client::draws_line`): what
/// it shows, as the voice says it, and that the panel shows it whole. Empty: the answer above says it all — a card made
/// of that answer's own words, a timer, an app's place. None: the line is drawn as it is. A message of files alone gives
/// their names.
fn words_of_card(line: &Message, drawn: Option<&LineCard>, client: &Client) -> Option<String> {
    let card = line.card.as_ref()?;
    let kind = kind_of(line).filter(|kind| !client.draws_line(kind))?;
    // A person's message of files alone: their names, or the answer under it would answer nothing.
    if kind == crate::talk::attach::CARD {
        return Some(crate::talk::attach::names_of(card).join(", ")).filter(|names| !names.is_empty());
    }
    let shown = match kind {
        crate::talk::chat::TIMER => String::new(),
        crate::talk::chat::VIEW => {
            let named =
                |key: &str| card.get(key).and_then(Value::as_str).map(str::trim).filter(|name| !name.is_empty());
            named("tool").or_else(|| named("server")).unwrap_or_default().to_string()
        }
        crate::talk::chat::RESULT => {
            let title = match drawn {
                Some(LineCard::Result { title, app_title, from, .. }) => {
                    title.as_deref().or(app_title.as_deref()).or(from.as_deref())
                }
                _ => None,
            };
            let parts = card.get("parts").and_then(Value::as_object).filter(|parts| !parts.is_empty());
            let adds = card.get(crate::talk::chat::REPEATS).is_none();
            let parts = parts.filter(|_| adds).map(|parts| Value::Object(parts.clone()));
            parts.map(|parts| crate::bus::cards::speech(title.unwrap_or_default(), &parts)).unwrap_or_default()
        }
        _ => return None,
    };
    let shown = shown.trim();
    if shown.is_empty() {
        return Some(String::new());
    }
    let stop = if shown.ends_with(['.', '!', '?', '…']) { "" } else { "." };
    Some(format!("{shown}{stop} {}", crate::tr!(works::panel_shows_this)))
}

#[derive(Debug, Deserialize)]
struct ToShow {
    id: String,
}

/// «Показать снимок»: what a tool gave and the answer did not show stands under it now.
#[allow(clippy::too_many_arguments)]
async fn show(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(stations): Uses<Arc<StationsService>>,
    Uses(skills): Uses<Arc<SkillsService>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Path(line): Path<i64>,
    Body(body): Body<ToShow>,
) -> ApiResult<LineView> {
    let principal = signed_in(&caller)?;
    let gone = || ApiError::not_found(crate::tr!(works::no_longer_kept));
    let line = threads::line(chat.db(), line).ok().flatten().ok_or_else(gone)?;
    let thread = chat.known(Some(&line.thread)).filter(|thread| chat.sees(&principal, thread)).ok_or_else(gone)?;
    let shown = tokio::task::spawn_blocking({
        let chat = chat.clone();
        move || chat.show_unshown(&line, &thread, &body.id)
    });
    let shown = shown.await.map_err(|error| ApiError::internal(error.to_string()))?.ok_or_else(gone)?;
    let client = Client::asked(&caller, &bus, &talk);
    let by = Drawer {
        chat: &chat,
        talk: &talk,
        workshop: &workshop,
        stations: &stations,
        timers: &skills.timers,
        principal: &principal,
        client: &client,
    };
    let found = [shown];
    let mut drawn = by.draw(&found);
    by.tasks_in(&found, &mut drawn);
    drawn.pop().map(ok).ok_or_else(gone)
}

/// What drawing a chat's lines, or a task's talk (client/tasks.rs), stands on.
pub(super) struct Drawer<'a> {
    pub chat: &'a Chat,
    pub talk: &'a TalkLayer,
    pub workshop: &'a Workshop,
    pub stations: &'a StationsService,
    pub timers: &'a TimersSkill,
    pub principal: &'a Principal,
    pub client: &'a Client,
}

impl Drawer<'_> {
    /// The lines as the panel draws them: a work's latest line whole, its earlier ones folded.
    pub fn draw(&self, found: &[Message]) -> Vec<LineView> {
        let Drawer { chat, talk, workshop, stations, timers, principal, client } = *self;
        talk.settle();
        let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
        let latest: HashMap<String, i64> = found
            .iter()
            .filter(|line| kind_of(line) == Some("work"))
            .filter_map(|line| work_of_line(line).map(|(work, _)| (work, line.id)))
            .collect();
        // A work's lines past this page count too: only its latest one is drawn whole, and what a run came to stands at
        // its last end.
        let of_works: HashMap<&str, Vec<Message>> = latest
            .keys()
            .map(|work| (work.as_str(), threads::work_lines(chat.db(), work).unwrap_or_default()))
            .collect();
        let later = |work: &str, id: i64| of_works.get(work).is_some_and(|lines| lines.iter().any(|line| line.id > id));
        let last_ends: HashSet<i64> =
            of_works.iter().filter_map(|(work, lines)| last_end(lines, talk.works().get(work).as_ref())).collect();
        let me = principal.name.clone();
        let titled = |app: &str| app_title(workshop.host(), app);
        let rooms = talk.settings().and_then(|settings| settings.get(&ROOMS, None)).unwrap_or_default();
        // What became of the person's words said into a work (docs/plans/continuous-talk-b9.md, step 5), by request.
        let requests: HashSet<String> =
            found.iter().filter(|line| line.who == Who::Person).filter_map(|line| line.request.clone()).collect();
        let went = talk.went_of(&requests);
        let answers: Vec<i64> = found.iter().filter(|line| line.who == Who::Character).map(|line| line.id).collect();
        let mut kept = talk.results().map(|results| results.of_lines(&answers)).unwrap_or_default();
        let about = |line: &Message| Views::new(talk, talk.results()?, &principal.id).about(line.about.as_ref()?);
        found
            .iter()
            .map(|line| {
                let card = match line.card.as_ref().and_then(|card| card.get("kind")).and_then(Value::as_str) {
                    Some("work") => work_of_line(line).map(|(id, started)| {
                        let work = talk.works().get(&id).filter(|work| started.is_none_or(|at| at == work.started_at));
                        let folded = work.is_none() || latest.get(&id) != Some(&line.id) || later(&id, line.id);
                        let then = line
                            .card
                            .as_ref()
                            .and_then(|card| card.get("state"))
                            .and_then(Value::as_str)
                            .unwrap_or("working")
                            .to_string();
                        let asked = asks(line);
                        let title = work.as_ref().map(|work| talk.works().name_of_task(work)).unwrap_or_default();
                        let drawn = work.as_ref().filter(|_| !folded).map(|work| {
                            let handed = talk.handover_of(&work.id).is_some();
                            card_handed(
                                work,
                                asking.contains(&work.id),
                                talk.work_notes(work),
                                client,
                                handed,
                                Beside::Sheet,
                            )
                        });
                        let draft = work.as_ref().filter(|_| !folded).and_then(|work| draft_of(workshop, work));
                        let placed = work.as_ref().filter(|_| !folded).and_then(|work| placed_of(workshop, work));
                        let sheet = !folded
                            && work
                                .as_ref()
                                .and_then(|work| work.question.as_ref())
                                .is_some_and(|question| question.sheet.is_some() && question.waits());
                        let path = crate::talk::path::on_line(talk, chat.db(), line, work.as_ref())
                            .map(|path| chat.framed(&principal.id, path));
                        LineCard::Work {
                            work: id,
                            title,
                            then,
                            folded,
                            card: drawn.map(Box::new),
                            draft: draft.map(Box::new),
                            placed,
                            sheet,
                            asked,
                            row: None,
                            results: Vec::new(),
                            path: path.map(Box::new),
                        }
                    }),
                    Some("day") => line
                        .card
                        .as_ref()
                        .and_then(|card| card.get("day"))
                        .and_then(Value::as_str)
                        .map(|day| LineCard::Day { day: day.to_string() }),
                    Some("key") => line
                        .card
                        .as_ref()
                        .and_then(|card| card.get("title"))
                        .and_then(Value::as_str)
                        .map(|title| LineCard::Key { title: title.to_string() }),
                    Some(crate::talk::offers::KIND) => offers_of(chat, line),
                    Some(crate::talk::chat::VIEW) => view_of_line(chat, line),
                    Some(crate::talk::chat::CORRECTION) => Some(LineCard::Correction),
                    Some(crate::talk::chat::PROMOTED) => line
                        .card
                        .as_ref()
                        .and_then(|card| card.get("thread"))
                        .and_then(Value::as_str)
                        .and_then(|id| chat.own_project(principal, id).ok())
                        .map(|project| LineCard::Promoted { project: project.id, title: project.title }),
                    Some(crate::talk::chat::TIMER) => timer_of_line(timers, line, client),
                    Some(crate::talk::sheet::KIND) => sheet_of_line(chat.db(), talk, line, client),
                    Some(crate::mcp::thinking_card::RESULT) => {
                        let on_desk = |app: &str| crate::talk::desks::app_on(chat.db(), &principal.id, app);
                        result_of(&titled, line, client, &on_desk)
                    }
                    Some("outbox") => outbox_of_line(line),
                    Some(crate::talk::attach::CARD) => line
                        .card
                        .as_ref()
                        .and_then(|card| card.get("files"))
                        .and_then(Value::as_array)
                        .map(|files| LineCard::Files { files: files.clone() }),
                    _ => None,
                };
                let place = (line.channel.as_deref() == Some("speaker"))
                    .then(|| {
                        line.device.as_deref().and_then(|device| stations.find(device)).map(|station| station.name)
                    })
                    .flatten();
                let by = line.said_by.clone().filter(|by| line.who == Who::Person && *by != me);
                let character = (line.who == Who::Character)
                    .then(|| rooms.get(line.device.as_deref()?)?.persona.as_ref()?.preset_id.clone())
                    .flatten();
                let (via, thought, voice) = meta_of(&titled, line);
                let (marks, general) =
                    crate::talk::marks::of_message(line).map(|set| (set.marks, set.words)).unwrap_or_default();
                let mut view = LineView {
                    id: line.id,
                    at: line.at,
                    who: line.who,
                    text: line.text.clone(),
                    channel: line.channel.clone(),
                    place,
                    character,
                    by,
                    card,
                    via,
                    thought,
                    voice,
                    went: line
                        .request
                        .as_ref()
                        .filter(|_| line.who == Who::Person)
                        .and_then(|request| went.get(request))
                        .map(|went| went.as_str()),
                    request: line.request.clone(),
                    task: line.task.clone(),
                    side: line.side,
                    about: about(line),
                    marks,
                    general,
                    marked: None,
                    kept: kept.remove(&line.id),
                    give: false,
                    results: self.shown_on(line),
                    unshown: self.unshown_on(line),
                    off: self.off_on(line),
                    last_end: last_ends.contains(&line.id),
                };
                view.marked = run_over(&view)
                    .and_then(|work| talk.works().get(work))
                    .and_then(|work| talk.marks()?.of_run(&work));
                view
            })
            .collect()
    }

    /// What an answer's line shows: each thing at the version that was shown, else as it is now. What is gone is left
    /// out.
    fn shown_on(&self, line: &Message) -> Vec<ResultView> {
        let named = line.meta.as_ref().and_then(|meta| meta.get(shown::RESULTS)).and_then(Value::as_array);
        let Some(named) = named.filter(|_| line.who == Who::Character) else { return Vec::new() };
        named.iter().filter_map(|thing| self.chat.thing_view(&self.principal.id, thing)).collect()
    }

    /// The button of what was not shown, while the thing is held.
    fn unshown_on(&self, line: &Message) -> Option<Unshown> {
        let id = line.meta.as_ref()?.get(shown::UNSHOWN)?.get("id")?.as_str()?;
        let piece = self.chat.given()?.get(id)?;
        Some(Unshown { id: piece.id.clone(), look: piece.look() })
    }

    /// The program the answer said is turned off, while it still is.
    fn off_on(&self, line: &Message) -> Option<OffProgram> {
        let id = line.meta.as_ref()?.get(shown::OFF)?.as_str()?;
        let off = self.talk.systems()?.off_of(id)?;
        Some(OffProgram { id: off.id, title: off.title })
    }

    /// The tasks among a chat's lines (docs/plans/task-threads.md, section 3): the row on the line that holds it, and
    /// at a run's last end what it made, as each thing is now.
    fn tasks_in(&self, found: &[Message], drawn: &mut [LineView]) {
        let Some(mut tasks) = Tasks::new(self.talk, self.principal) else { return };
        let mut made = tasks.made_by(&runs_over(drawn), true);
        for (line, view) in found.iter().zip(drawn) {
            let last_end = view.last_end;
            let Some(LineCard::Work { work, row, results, .. }) = view.card.as_mut() else { continue };
            if last_end {
                *results = made.remove(work.as_str()).unwrap_or_default();
            } else if let Some(task) = line.task.as_deref().filter(|_| !says_end(line) && !asks(line)) {
                let holds = threads::row_line(self.chat.db(), task).ok().flatten() == Some(line.id);
                *row = holds.then(|| tasks.of(task)).flatten().map(Box::new);
            }
        }
    }
}

/// The runs whose last ends are among these lines.
pub(super) fn runs_over(lines: &[LineView]) -> Vec<String> {
    lines.iter().filter_map(|line| run_over(line).map(str::to_string)).collect()
}

/// The run whose last end a line says.
fn run_over(line: &LineView) -> Option<&str> {
    match &line.card {
        Some(LineCard::Work { work, .. }) if line.last_end => Some(work),
        _ => None,
    }
}

/// The line of a run's last end, of all the run's lines in their order: one that asked, and went on with the answer, has
/// ended before that too. A stop of a run that had ended, and only waited for the person, is no end of its own: what it
/// came to stays at the end before it.
fn last_end(lines: &[Message], work: Option<&Work>) -> Option<i64> {
    let mut ends = lines.iter().rev().filter(|line| says_end(line)).map(|line| line.id);
    let last = ends.next();
    let before = ends.next().filter(|_| work.is_some_and(Work::let_go));
    before.or(last)
}

/// Whether a work's line says that its run ended: it is not its question, and the run did not go, wait or stand then.
fn says_end(line: &Message) -> bool {
    let state = line.card.as_ref().and_then(|card| card.get("state")).and_then(Value::as_str);
    let ended = |state: WorkState| !state.going() && !state.queued() && !state.paused();
    !asks(line) && state.and_then(WorkState::parse).is_some_and(ended)
}

/// Whether a work's line is its question to the person.
fn asks(line: &Message) -> bool {
    line.card.as_ref().and_then(|card| card.get("asks")).and_then(Value::as_bool) == Some(true)
}

/// An app's name for people, in the reader's language; none when it is not installed.
fn app_title(plugins: &PluginHost, app: &str) -> Option<String> {
    let languages: Vec<String> = crate::locale::text::language_now().into_iter().collect();
    plugins.installed(app).map(|package| package.manifest.title_in(&languages))
}

/// What a line keeps of how it came and who thought it (docs/plans/landing-chat-tasks.md, §1): a person's `via`, the
/// character's `thought`, an app's id turned into its title now and a skill's name into the reader's language, and what
/// the voice said of the answer. A line with none has none of them.
fn meta_of(titled: &dyn Fn(&str) -> Option<String>, line: &Message) -> (Option<String>, Option<Value>, Option<String>) {
    let Some(meta) = line.meta.as_ref() else { return (None, None, None) };
    let via = meta.get("via").and_then(Value::as_str).filter(|_| line.who == Who::Person).map(str::to_string);
    let character = line.who == Who::Character;
    let voice = meta.get("voice").and_then(Value::as_str).filter(|_| character).map(str::to_string);
    let mut thought = meta.get("by").filter(|_| character).map(|_| meta.clone());
    if let Some(fields) = thought.as_mut().and_then(Value::as_object_mut) {
        for other in ["voice", shown::RESULTS, shown::UNSHOWN] {
            fields.remove(other);
        }
        let text = |field: &str| fields.get(field).and_then(Value::as_str).unwrap_or_default().to_string();
        let name = text("name");
        match text("kind").as_str() {
            "app" => {
                fields.insert("name".into(), Value::String(titled(&name).unwrap_or(name)));
            }
            // An older line named the talk's own rule: nobody thought that answer.
            "skill" if names_a_rule(&name) => return (via, None, voice),
            "skill" => {
                fields.insert("name".into(), Value::String(crate::locale::text::translate_str(&name)));
            }
            _ => {}
        }
    }
    (via, thought, voice)
}

/// A card under an answer as this client draws it (docs/architecture/cards.md): its parts, an app's title and place
/// now. A card with no parts and no app shows nothing.
/// A timer's line: live while the timer is there, else how it ended (§4.4).
fn timer_of_line(timers: &TimersSkill, line: &Message, client: &Client) -> Option<LineCard> {
    let card = line.card.as_ref()?;
    let timer = card.get("timer").and_then(Value::as_str)?.to_string();
    let device = card.get("device").and_then(Value::as_str).unwrap_or(crate::talk::COMPUTER);
    let live = timers.views(device, None, now_ms()).into_iter().find(|view| view.id == timer);
    let drawn = live.as_ref().map(|view| super::timer_card(view, client));
    let name = card.get("name").and_then(Value::as_str);
    let seconds = card.get("seconds").and_then(Value::as_u64).unwrap_or(0);
    let title = drawn.as_ref().map(|drawn| drawn.title.clone()).unwrap_or_else(|| super::timer_title(name, seconds));
    let end = card.get("end").and_then(Value::as_str).map(str::to_string);
    Some(LineCard::Timer {
        timer,
        title,
        card: drawn.map(Box::new),
        end,
        end_at: card.get("endAt").and_then(Value::as_u64),
    })
}

fn result_of(
    titled: &dyn Fn(&str) -> Option<String>,
    line: &Message,
    client: &Client,
    on_desk: &dyn Fn(&str) -> bool,
) -> Option<LineCard> {
    let card = line.card.as_ref()?;
    let text = |key: &str| card.get(key).and_then(Value::as_str).map(str::to_string).filter(|text| !text.is_empty());
    let parts = card.get("parts").filter(|parts| parts.is_object()).cloned().unwrap_or_else(|| json!({}));
    let app = text("app");
    if app.is_none() && parts.as_object().is_none_or(|parts| parts.is_empty()) && text("title").is_none() {
        return None;
    }
    let app_title = app.as_deref().and_then(titled).or_else(|| text("appTitle"));
    let on_desk = app.as_deref().map(on_desk);
    Some(LineCard::Result {
        title: text("title"),
        parts: super::drawn_of(parts, client, app.as_deref()),
        text: text("text"),
        app,
        app_title,
        on_desk,
        from: text("from"),
    })
}

/// A card of things to do as the panel draws it: each item's chat as it is now.
fn offers_of(chat: &Chat, line: &Message) -> Option<LineCard> {
    let card = line.card.as_ref()?;
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    let items = card
        .get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    let thread = text(item, "thread").unwrap_or_default();
                    let found = threads::thread(chat.db(), &thread).ok().flatten();
                    let closed = match &found {
                        None => Some("gone"),
                        Some(found) if found.archived => Some("archived"),
                        Some(_) => None,
                    };
                    OfferItem {
                        title: text(item, "title").unwrap_or_default(),
                        why: text(item, "why"),
                        phrase: text(item, "phrase").unwrap_or_default(),
                        thread_title: found.filter(|found| found.kind == ThreadKind::Project).map(|found| found.title),
                        thread,
                        closed,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Some(LineCard::Offers {
        app: text(card, "app").unwrap_or_default(),
        title: text(card, "title").unwrap_or_default(),
        day: text(card, "day").unwrap_or_default(),
        items,
        note: text(card, "note"),
        ask: text(card, "ask"),
        answer: card.get("answer").filter(|answer| !answer.is_null()).cloned(),
    })
}

/// The person's answer to a card of things to do: written into the card once; the card comes back.
async fn offer_answer(
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Path(line): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let principal = signed_in(&caller)?;
    let line: i64 = line.parse().map_err(|_| ApiError::not_found(crate::tr!(works::no_such_card)))?;
    let answer = crate::talk::offers::Answer::of(&body)
        .ok_or_else(|| ApiError::bad_request(crate::tr!(works::card_s_answer)))?;
    Ok(ok(crate::talk::offers::answer(&chat, &principal, line, answer, now_ms())?))
}

/// A window's line as the panel draws it: its view, and whether the view is still open.
fn view_of_line(chat: &Chat, line: &Message) -> Option<LineCard> {
    let card = line.card.as_ref()?;
    let text = |key: &str| card.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let view = text("view");
    if view.is_empty() {
        return None;
    }
    Some(LineCard::View {
        alive: chat.view_alive(&view),
        view,
        server: text("server"),
        tool: text("tool"),
        text: text("text"),
    })
}

/// An outbox line as the panel draws it: its item, whether it was kept quiet, its card and the person's answer.
fn outbox_of_line(line: &Message) -> Option<LineCard> {
    let card = line.card.as_ref()?;
    let text = |key: &str| card.get(key).and_then(Value::as_str).map(str::to_string);
    Some(LineCard::Outbox {
        id: text("id")?,
        source: text("source").unwrap_or_default(),
        quiet: card.get("quiet").and_then(Value::as_bool).unwrap_or(false),
        card: card.get("card").filter(|inner| !inner.is_null()).cloned(),
        reaction: text("reaction"),
    })
}

/// The work a line carries, and when it began (a work's id can come again after a month).
fn kind_of(line: &Message) -> Option<&str> {
    line.card.as_ref().and_then(|card| card.get("kind")).and_then(Value::as_str)
}

/// A sheet's line (docs/plans/landing-chat-tasks.md §6, §7): as the hub wrote it, its state and outcome as they came.
/// A sheet still waiting whose work is no longer going had no answer. It folds when a later line of its work comes
/// (the work's own, or another sheet), or the work is gone; never while its question waits.
fn sheet_of_line(
    db: &crate::storage::Db,
    talk: &crate::talk::TalkLayer,
    line: &Message,
    client: &Client,
) -> Option<LineCard> {
    use crate::talk::sheet::{self, state, Word};
    let card = line.card.as_ref()?;
    let text = |key: &str| card.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let work = text("work");
    // A paused work's sheet (a gate put off, docs/plans/projects-board.md §4) still waits: it neither expires nor folds.
    let going = talk
        .works()
        .get(&work)
        .filter(|work| work.going() || work.state.paused() || crate::talk::TalkLayer::asks_publish(work));
    let ask = text("ask");
    // The work's question behind this sheet, still waiting.
    let asked = going.as_ref().and_then(|work| work.question.as_ref()).filter(|question| {
        question.waits()
            && question.sheet.as_ref().and_then(|sheet| sheet.get("ask")).and_then(Value::as_str) == Some(ask.as_str())
    });
    // The gate still waits and is not put off: the sheet offers «Не сейчас».
    let later_offered = going.as_ref().and_then(|work| work.question.as_ref()).is_some_and(|question| {
        question.waits()
            && question.gate.is_some()
            && question.later_at.is_none()
            && question.sheet.as_ref().and_then(|sheet| sheet.get("ask")).and_then(Value::as_str) == Some(ask.as_str())
    });
    let mut kept_state = card.get("state").and_then(Value::as_str).unwrap_or(state::WAITING).to_string();
    let mut outcome = card.get("outcome").filter(|outcome| outcome.is_object()).cloned();
    // A thing only opened waits past its work's end (§8); a question's sheet does not.
    let opens = sheet::opens(card);
    if kept_state == state::WAITING && going.is_none() && !opens {
        kept_state = state::EXPIRED.to_string();
        outcome = outcome.or_else(|| Some(sheet::outcome(Word::None, None)));
    }
    let later = |lines: rusqlite::Result<Vec<Message>>| {
        lines.map(|lines| lines.iter().any(|later| later.id > line.id)).unwrap_or(false)
    };
    let asks = asked.is_some() && kept_state == state::WAITING;
    let folded = !asks
        && ((going.is_none() && !opens)
            || later(crate::talk::threads::work_lines(db, &work))
            || later(crate::talk::threads::sheet_lines(db, &work)));
    let later = later_offered && kept_state == state::WAITING;
    Some(LineCard::Sheet {
        ask,
        work,
        state: kept_state,
        sheet: card.get("sheet").cloned().unwrap_or(Value::Null),
        outcome,
        folded,
        dangerous: card.get("dangerous").and_then(Value::as_bool).unwrap_or(false),
        always: card.get("always").and_then(Value::as_bool).unwrap_or(false),
        later,
        asks,
        q: asked.map(|question| question.id.clone()),
        gives: asked.map(|question| client.gives(question)),
    })
}

fn work_of_line(line: &Message) -> Option<(String, Option<u64>)> {
    let card = line.card.as_ref()?;
    let id = card.get("work").and_then(Value::as_str)?.to_string();
    Some((id, card.get("startedAt").and_then(Value::as_u64)))
}

/// The draft a work makes — the Workshop's own, or an agent's at the bench (stage 3 of
/// docs/plans/agent-first-decisions.md: shown by what it is, whoever made it).
fn thing_of(work: &Work) -> Option<&str> {
    match work.bench_draft() {
        Some(draft) => Some(draft.id.as_str()),
        None if work.executor == WORKSHOP => work.target.as_deref(),
        None => None,
    }
}

/// The workshop's draft a work makes, as the chat draws it.
pub(super) fn draft_of(workshop: &Workshop, work: &Work) -> Option<DraftCard> {
    let id = thing_of(work)?;
    let draft = workshop.draft(id).ok()?;
    let stage = serde_json::to_value(draft.meta.stage).ok().and_then(|stage| stage.as_str().map(str::to_string))?;
    let face = serde_json::to_value(draft.meta.kind).ok().and_then(|face| face.as_str().map(str::to_string))?;
    Some(DraftCard { id: id.to_string(), stage, face, nonce: draft.meta.updated, fields: fields_of(id, &draft.needs) })
}

/// The fields a thing waits for: only what is not filled in (the draft's view knows: one typed here, in the app's
/// settings or kept from before takes its field away — 07.12, «Ключ … нужен» stayed after the key was given), and a key
/// its service refused, with the service's words.
fn fields_of(id: &str, needs: &[crate::plugins::workshop::meta::Need]) -> Vec<FieldNeed> {
    let refused = crate::plugins::key_refusal::of(id);
    needs
        .iter()
        .filter(|need| need.required)
        .map(|need| FieldNeed {
            key: need.key.clone(),
            title: need.title.clone(),
            r#type: need.r#type,
            description: need.description.clone(),
            options: need.options.clone(),
            secret: need.secret,
            rights: need.rights.clone(),
            r#where: need.r#where.clone(),
            refused: refused.get(&need.key).cloned(),
            fields: need.fields.clone(),
            value: need.value.clone(),
        })
        .collect()
}

/// Where a workshop work's thing is now: on the desk, only a draft, or gone. None for another executor's work.
pub(super) fn placed_of(workshop: &Workshop, work: &Work) -> Option<&'static str> {
    let id = thing_of(work)?;
    let installed = workshop.host().installed(id);
    // An app put in that is off is not on the desk: the card says so (the hand check of 13.12).
    let off = installed
        .as_ref()
        .is_some_and(|package| package.manifest.kind == crate::plugins::manifest::PackageKind::Plugin)
        && workshop.host().package(id).is_none();
    Some(if off {
        "off"
    } else if installed.is_some() {
        "desk"
    } else if workshop.draft(id).is_ok() {
        "draft"
    } else {
        "gone"
    })
}

/// What a screen shows now: a project (`thread`), or a task (`task`) wherever it is open, or a regular task (`timer`) on
/// its page; none — nothing. A phone says it of its own screen, for the talk through it.
async fn focus(Uses(chat): Uses<Arc<Chat>>, caller: Caller, Body(body): Body<Value>) -> ApiResult<Value> {
    let principal = signed_in(&caller)?;
    let named = |key: &str| body.get(key).and_then(Value::as_str).filter(|id| !id.is_empty()).map(str::to_string);
    let shown = crate::talk::place::Place {
        thread: named("thread"),
        task: named("task"),
        about: body.get("about").and_then(|about| serde_json::from_value(about.clone()).ok()),
        timed: named("timer"),
        ..Default::default()
    };
    let device = caller.phone_device().unwrap_or_else(|| crate::talk::COMPUTER.to_string());
    chat.set_focus(&principal, &device, shown)?;
    Ok(ok(json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
struct KeyBody {
    draft: String,
    key: String,
    value: String,
}

#[derive(Debug, Deserialize)]
struct FillBody {
    draft: String,
    values: serde_json::Map<String, Value>,
}

/// One key: the form of one field.
async fn key(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(plugins): Uses<Arc<PluginHost>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let body: KeyBody = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    let values = serde_json::Map::from_iter([(body.key, Value::String(body.value))]);
    let filled = FillBody { draft: body.draft, values };
    save_fields(&chat, &workshop, &plugins, &talk, &caller, &id, filled).await
}

async fn fill(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(plugins): Uses<Arc<PluginHost>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let body: FillBody = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    save_fields(&chat, &workshop, &plugins, &talk, &caller, &id, body).await
}

/// What a thing waits for, saved from the chat's form: every value checked against its manifest before any is kept,
/// an empty one refused by its field. The chat keeps which were saved, never a value; the course has `app.filled`;
/// the work whose thing it is hears how many still wait (once none, its question asks to put it on the desk).
async fn save_fields(
    chat: &Arc<Chat>,
    workshop: &Arc<Workshop>,
    plugins: &Arc<PluginHost>,
    talk: &Arc<TalkLayer>,
    caller: &Caller,
    thread: &str,
    body: FillBody,
) -> ApiResult<Value> {
    let principal = caller.permitted(PLUGINS_MANAGE)?.clone();
    let thread = chat.thread_for(&principal, Some(thread))?;
    let draft = workshop.draft(&body.draft)?;
    let mut values = serde_json::Map::new();
    for (key, value) in body.values {
        let need = draft
            .needs
            .iter()
            .find(|need| need.key == key)
            .ok_or_else(|| ApiError::field(&key, crate::tr!(works::this_thing_needs)))?;
        let value = match value {
            Value::String(text) => Value::String(text.trim().to_string()),
            value => value,
        };
        let no_items =
            value.as_array().is_some_and(Vec::is_empty) && need.r#type == crate::plugins::manifest::SettingType::List;
        if value.is_null() || value.as_str() == Some("") || no_items {
            let empty = if need.r#type == crate::plugins::manifest::SettingType::List {
                crate::tr!(works::add_at_least)
            } else if need.secret {
                crate::tr!(works::paste_key)
            } else {
                crate::tr!(works::fill_in_value)
            };
            return Err(ApiError::field(&key, empty));
        }
        values.insert(key, value);
    }
    if values.is_empty() {
        return Err(ApiError::bad_request(crate::tr!(works::nothing_to_save)));
    }
    if plugins.installed(&draft.id).is_some() {
        plugins.set_settings(&draft.id, &values, None).await?;
    } else {
        let text = workshop.read(&draft.id, "manifest.json")?;
        let manifest =
            crate::plugins::manifest::parse(&text).map_err(|error| ApiError::bad_request(error.to_string()))?;
        let checked = crate::plugins::controller::check_settings(&manifest.settings, &values)?;
        plugins.keep_settings(&draft.id, &checked, None)?;
    }
    for key in values.keys() {
        crate::plugins::key_refusal::clear(&draft.id, key);
    }
    // The chat keeps what was saved, never a value.
    let saved: Vec<&crate::plugins::workshop::meta::Need> =
        draft.needs.iter().filter(|need| values.contains_key(&need.key)).collect();
    let titles: Vec<String> = saved.iter().map(|need| need.title.clone()).collect();
    let text = match saved.as_slice() {
        [one] if one.secret => crate::tr!(works::key_title_saved, title = one.title),
        _ => crate::tr!(works::saved_titles, titles = titles.join(", ")),
    };
    threads::append(
        chat.db(),
        NewMessage {
            thread: thread.id.clone(),
            at: now_ms(),
            who: Some(Who::System),
            text: text.clone(),
            card: Some(json!({ "kind": "key", "title": titles.join(", "), "said": text })),
            ..NewMessage::default()
        },
    )
    .map_err(ApiError::internal)?;
    chat.changed(&thread.id);
    // What still waits, as the draft's view now reads it.
    let waits: Vec<String> = workshop
        .draft(&draft.id)
        .map(|view| view.needs.into_iter().filter(|need| need.required).map(|need| need.title).collect())
        .unwrap_or_default();
    let work = talk.filled(&draft.id).await;
    let course = work
        .as_deref()
        .and_then(|work| crate::course::course_of(chat.db(), crate::course::Owner::Work, work))
        .unwrap_or_else(|| crate::course::NONE.to_string());
    let mut event = crate::course::Event::new(
        course,
        crate::course::kinds::APP_FILLED,
        crate::course::person(&principal.id),
        crate::course::How::Said,
    )
    .text(titles.join(", "))
    .data(json!({ "app": draft.id, "keys": values.keys().collect::<Vec<_>>(), "waits": waits.len() }));
    if let Some(work) = work {
        event = event.work(work);
    }
    chat.db().course().write(event);
    Ok(ok(json!({ "saved": true, "waits": waits.len() })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_projects_folder_is_never_one_that_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let folders = HomeProjects(dir.path().join("Projects"));
        let names = ["trip_a1b2c3".to_string(), "trip_a1b2c3d4e5f6".to_string()];
        assert!(folders.names().is_empty());
        assert_eq!(folders.make(&names).unwrap(), names[0]);
        assert_eq!(folders.make(&names).unwrap(), names[1]);
        assert!(folders.make(&names).is_err() && folders.rename(&names[0], &names[1]).is_err());
        folders.rename(&names[0], "trip").unwrap();
        assert_eq!(folders.names(), ["trip", names[1].as_str()]);
    }

    /// Stage 6 of docs/plans/agent-first-decisions.md: the sentence that took back a claim is marked for the panel.
    #[test]
    fn a_correction_is_drawn_marked() {
        assert_eq!(
            serde_json::to_value(LineCard::Correction).unwrap(),
            json!({ "kind": crate::talk::chat::CORRECTION })
        );
    }

    /// The hand check of 11.12, finding 32: a narrow window pinned a file's sheet («план-переезда.md») over the talk
    /// as if it asked. A sheet says whether a waiting question of its work stands behind it; a file's sheet never does.
    #[test]
    fn a_sheet_says_whether_a_question_stands_behind_it() {
        use crate::talk::works::{NewWork, Question, WorkState};
        let db = Arc::new(crate::storage::Db::memory());
        let talk = crate::talk::TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
        let work = talk.works().create(NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: "Переезд".into(),
            brief: "план переезда".into(),
            origin: crate::talk::Origin::computer(crate::talk::Activator::Text),
            again: false,
        });
        let sheet = json!({ "ask": "q-1", "head": "ДиВи хочет оплатить", "yes": "allow", "facts": [] });
        talk.works().update(&work.id, |work| {
            work.state = WorkState::Working;
            let mut question = Question::new("…".into(), u64::MAX, crate::talk::asked::Kind::Permission);
            question.sheet = Some(sheet.clone());
            work.question = Some(question);
        });
        let line = |id: i64, card: Value| Message { id, card: Some(card), ..line_with(Who::Character, None, None) };
        let panel = Client { name: "panel".into(), parts: None, lines: Vec::new(), pictures: None, allows: None };
        let asks = |line: &Message| match sheet_of_line(&db, &talk, line, &panel) {
            Some(LineCard::Sheet { asks, .. }) => asks,
            _ => panic!("a sheet"),
        };
        let question = json!({ "kind": "sheet", "work": work.id, "ask": "q-1", "sheet": sheet, "state": "waiting" });
        assert!(asks(&line(3, question)), "the work's question waits behind it");
        let file = json!({ "kind": "sheet", "work": work.id, "ask": "file-files/plan.md", "state": "waiting",
            "sheet": { "head": "план-переезда.md", "yes": "open", "facts": [] } });
        assert!(!asks(&line(4, file)), "a file's sheet asks nothing");
    }

    fn line_with(who: Who, card: Option<Value>, meta: Option<Value>) -> Message {
        Message {
            id: 3,
            thread: "t".into(),
            at: 1,
            who,
            text: "Курс вырос.".into(),
            card,
            channel: None,
            device: None,
            said_by: None,
            request: Some("r-1".into()),
            episode_id: None,
            meta,
            task: None,
            side: false,
            about: None,
            marks: None,
        }
    }

    /// docs/plans/landing-chat-tasks.md, stage 2: Thinking's `show_card` wrote a `result` line that no arm drew, so
    /// the card was kept and never shown. Its parts reach the panel; an app's card says whether it is on the desk.
    #[test]
    fn a_result_line_is_drawn_with_its_parts() {
        let plugins = |_: &str| -> Option<String> { None };
        let panel = Client { name: "panel".into(), parts: None, lines: Vec::new(), pictures: None, allows: None };
        let parts = json!({ "big": "92,40 ₽", "delta": { "text": "+2%", "tone": "up" } });
        let card = json!({ "kind": "result", "title": "Курс", "parts": parts, "text": "Курс вырос." });
        let line = line_with(Who::Character, Some(card), None);
        let drawn = serde_json::to_value(result_of(&plugins, &line, &panel, &|_| false)).unwrap();
        assert_eq!(drawn, json!({ "kind": "result", "title": "Курс", "parts": parts, "text": "Курс вырос." }));
        let app = json!({ "kind": "result", "parts": parts, "app": "currency", "appTitle": "Курсы" });
        let drawn = result_of(&plugins, &line_with(Who::Character, Some(app), None), &panel, &|app| app == "currency");
        let drawn = serde_json::to_value(drawn).unwrap();
        assert_eq!((drawn["appTitle"].as_str(), drawn["onDesk"].as_bool()), (Some("Курсы"), Some(true)));
        let empty = json!({ "kind": "result", "parts": {} });
        assert!(result_of(&plugins, &line_with(Who::Character, Some(empty), None), &panel, &|_| false).is_none());
        // Another client gets a part it does not draw as a caption.
        let parts_drawn = Some(vec!["cap".into(), "buttons".into()]);
        let phone = Client { name: "ios".into(), parts: parts_drawn, lines: Vec::new(), pictures: None, allows: None };
        let card = json!({ "kind": "result", "parts": parts });
        let drawn =
            serde_json::to_value(result_of(&plugins, &line_with(Who::Character, Some(card), None), &phone, &|_| false))
                .unwrap();
        assert!(drawn["parts"].get("big").is_none() && drawn["parts"].get("cap").is_some(), "{drawn}");
    }

    /// docs/plans/landing-chat-tasks.md §4.4: a timer's line is the card «Сейчас» draws while the timer is there, and
    /// how it ended once it is gone, its title kept.
    #[tokio::test]
    async fn a_timers_line_counts_while_it_is_there_and_keeps_its_end() {
        use crate::skills::capabilities::Intent;
        use crate::skills::skill::{ExecutionContext, OwnSkill};
        let db = Arc::new(crate::storage::Db::memory());
        let timers = TimersSkill::new(crate::storage::StateStore::open(db, "timers"));
        let mut intent = Intent::new(CapabilityName::Timers, "set");
        intent.params.insert("seconds".into(), json!(180));
        intent.params.insert("name".into(), json!("чай"));
        let context = ExecutionContext::new(crate::talk::COMPUTER, chrono::Utc::now());
        let card = timers.execute(&intent, &context).await.unwrap().card.unwrap();
        let panel = Client { name: "panel".into(), parts: None, lines: Vec::new(), pictures: None, allows: None };
        let drawn =
            serde_json::to_value(timer_of_line(&timers, &line_with(Who::Character, Some(card.clone()), None), &panel))
                .unwrap();
        assert_eq!(drawn["kind"], "timer");
        assert_eq!(drawn["card"]["state"], "going", "{drawn}");
        assert!(drawn["card"]["card"].get("rings").is_some());
        let title = drawn["title"].clone();
        let mut gone = card;
        gone["timer"] = json!("t-gone");
        gone["end"] = json!("cancelled");
        let drawn =
            serde_json::to_value(timer_of_line(&timers, &line_with(Who::Character, Some(gone), None), &panel)).unwrap();
        assert_eq!((drawn["end"].as_str(), drawn.get("card")), (Some("cancelled"), None));
        assert_eq!(drawn["title"], title);
    }

    /// docs/plans/landing-chat-tasks.md, §1: a person's line gives how it came in, the answer who thought it; an old
    /// line gives neither.
    #[test]
    fn a_line_gives_its_said_mark_and_who_thought_it() {
        let plugins = |_: &str| -> Option<String> { None };
        let said = line_with(Who::Person, None, Some(json!({ "via": "voice" })));
        assert_eq!(meta_of(&plugins, &said), (Some("voice".into()), None, None));
        let thought = json!({ "by": "cloud", "kind": "model", "name": "claude-haiku-5-5" });
        let answer = line_with(Who::Character, None, Some(thought.clone()));
        assert_eq!(meta_of(&plugins, &answer), (None, Some(thought.clone()), None));
        let app = json!({ "by": "own", "kind": "app", "name": "not-installed" });
        assert_eq!(meta_of(&plugins, &line_with(Who::Character, None, Some(app.clone()))).1, Some(app), "the id stays");
        assert_eq!(meta_of(&plugins, &line_with(Who::Character, None, None)), (None, None, None));
        // What the voice said of an answer (dialog/voice_part.rs) is a field of its own, out of `thought`.
        let mut voiced = thought.clone();
        voiced["voice"] = json!("Нашла три рейса. Подробности в чате.");
        let answer = line_with(Who::Character, None, Some(voiced));
        assert_eq!(
            meta_of(&plugins, &answer),
            (None, Some(thought), Some("Нашла три рейса. Подробности в чате.".into()))
        );
        let only = line_with(Who::Character, None, Some(json!({ "voice": "Готово." })));
        assert_eq!(meta_of(&plugins, &only), (None, None, Some("Готово.".into())));
    }

    /// docs/plans/mcp-apps.md, stage 2: a window's line opens its view while it is open; once it is gone (closed, an
    /// hour passed, the gateway started again), the line shows the tool's text.
    #[test]
    fn a_windows_line_shows_the_tools_text_once_its_view_is_gone() {
        let db = Arc::new(crate::storage::Db::memory());
        let events = crate::core::events::EventBus::new();
        let chat = Chat::new(db.clone(), events.clone(), TalkLayer::new(Some(db), events), None);
        let card = json!({ "kind": "view", "view": "v1", "server": "Charts", "tool": "Chart", "text": "chart done" });
        let mut gone = card.clone();
        gone["alive"] = json!(false);
        let line = Message {
            id: 1,
            thread: "t".into(),
            at: 1,
            who: Who::Character,
            text: String::new(),
            card: Some(card),
            channel: None,
            device: None,
            said_by: None,
            request: None,
            episode_id: None,
            meta: None,
            task: None,
            side: false,
            about: None,
            marks: None,
        };
        let drawn = |chat: &Chat| serde_json::to_value(view_of_line(chat, &line)).unwrap();
        assert_eq!(drawn(&chat), gone);
        chat.set_view_alive(Arc::new(|id: &str| id == "v1"));
        assert_eq!(drawn(&chat)["alive"], json!(true));
    }

    /// Hand check 05.12: the outbox's line «Это надолго. Поручить агенту?» came without its buttons, because the
    /// panel got no card of kind `outbox`. Its parts reach the panel as they are.
    #[test]
    fn an_outbox_line_keeps_its_card_for_the_buttons() {
        let line = |card: Value| Message {
            id: 2,
            thread: "t".into(),
            at: 1,
            who: Who::Character,
            text: "Агент может заняться этим в фоне и написать, когда закончит. Поручить?".into(),
            card: Some(card),
            channel: None,
            device: None,
            said_by: None,
            request: None,
            episode_id: None,
            meta: None,
            task: None,
            side: false,
            about: None,
            marks: None,
        };
        let asked = line(json!({ "kind": "outbox", "id": "o1", "source": "dispatch", "card": { "ask": "dispatch" } }));
        assert_eq!(
            serde_json::to_value(outbox_of_line(&asked)).unwrap(),
            json!({ "kind": "outbox", "id": "o1", "source": "dispatch", "quiet": false, "card": { "ask": "dispatch" } })
        );
        let quiet = line(
            json!({ "kind": "outbox", "id": "o2", "source": "agent-k1", "quiet": true, "card": null, "reaction": "should_have_said" }),
        );
        assert_eq!(
            serde_json::to_value(outbox_of_line(&quiet)).unwrap(),
            json!({ "kind": "outbox", "id": "o2", "source": "agent-k1", "quiet": true, "reaction": "should_have_said" })
        );
        assert!(outbox_of_line(&line(json!({ "kind": "outbox" }))).is_none(), "no id, no card");
    }
}
