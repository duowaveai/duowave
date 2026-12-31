//! The chat (docs/plans/own-agent/home-agent.md, stages 6 and 8): what lands in a person's «Чат» and in a project. The
//! lines are kept by threads.rs; this service writes them as things happen and answers the routes.
//!
//! It listens on the bus:
//! - a request of the journal that ended (`request.updated`, no longer active): the phrase and the answer, in the
//!   chat the phrase was said in — its origin's `thread`: the panel names the person's general chat or the open
//!   project; a station's phrase names none and lands in the home's shared chat. The work the phrase began or added to
//!   rides on the answer as its card;
//! - a work that asks or ends (`work.changed`): its line and its card, in the chat it was asked in (its origin's
//!   `thread`). A work begun with no phrase (the panel's «Поручить агенту») gets a line of its own after a short wait.
//!
//! Each line says `talk.changed` with its thread. While the memory is off or paused, the words are not kept: the cards
//! are, and the panel says so. Each night the general chats' words older than 7 days fold into one line a day (D2):
//! the memory's summary of that day, or the titles of the day's works. A project keeps its words until it is deleted.
//!
//! Where a phrase came from is the line's channel: a station is `speaker`, the panel `computer` (`phone` when the
//! panel on a phone said so with its phrase: the route notes the request), Telegram `telegram`.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};
use std::time::Duration;

use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use regex::Regex;
use serde_json::{json, Value};

use super::layer::TalkLayer;
use super::pack::{self, Pack};
use super::place::Place as Open;
use super::rules::Heard;
use super::threads::{self, Message, NewMessage, Thread, ThreadKind, Who, HOUSEHOLD, TITLE_MAX};
use super::works::{Work, WorkState};
use super::{Origin, COMPUTER};
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::core::requests::{Place, RequestKind, RequestPhase, RequestStatus, RequestView};
use crate::memory::MemoryService;
use crate::platform::http::ApiError;
use crate::storage::Db;
use crate::utils::time::now_ms;

/// Words of a general chat older than this fold into a line a day (D2).
pub const KEEP_WORDS_MS: u64 = 7 * 24 * 3600 * 1000;
/// A work begun with no phrase waits this long for a request to carry it before it gets a line of its own.
const ALONE_AFTER: Duration = Duration::from_secs(20);
/// How often the old days are folded.
const FOLD_EVERY: Duration = Duration::from_secs(6 * 3600);
/// A line's words at most.
const TEXT_MAX: usize = 4000;
/// What a panel on a phone says it is (`from` of `POST /api/v1/talk`).
pub const PHONE: &str = "phone";
/// How many requests said on a phone are remembered until they end.
const PHONES_KEPT: usize = 64;
/// How long an open project stays in focus for the ear of the device it is open on, without the device saying it again.
pub const FOCUS_MS: u64 = super::windows::PROJECT_FOCUS;
/// How many words a phrase may have before the words that put it into a project.
const INTO_WITHIN: usize = 6;
/// The projects' folder in DuoWave's home folder (bus address `files/project/<name>`).
pub const PROJECTS: &str = "Projects";

/// The key of a project's rules that keeps how things are made in it (docs/plans/agent-first.md, §11).
pub const WAY_RULE: &str = "make";
/// Its values: at the Workshop, on the desk; or a program of its own in the project's folder.
pub const WAYS: [&str; 2] = ["desk", "program"];

/// The way a project keeps, when it keeps one.
pub fn way_of(thread: &Thread) -> Option<&'static str> {
    let way = thread.rules.as_ref()?.get(WAY_RULE)?.as_str()?;
    WAYS.into_iter().find(|known| *known == way)
}

/// The projects' folders in DuoWave's home folder, `Projects`, held by the files' floor above
/// (src/bus/providers/files).
pub trait ProjectFolders: Send + Sync {
    /// Makes a new folder under the first of `names` that is free, and says which: never one that is there.
    fn make(&self, names: &[String]) -> Result<String, String>;
    /// The folders there now.
    fn names(&self) -> Vec<String>;
    /// Gives a folder another name; refused where something has it.
    fn rename(&self, from: &str, to: &str) -> Result<(), String>;
}

/// A pack's chat rules, compiled once.
struct ChatRules {
    create: Vec<Regex>,
    what: Vec<Regex>,
    now: Vec<Regex>,
    places: Vec<(&'static str, Regex)>,
    /// «открой стол кофейни»: a project's desk (`name`).
    desk: Vec<Regex>,
}

/// An app's name for people by its id (the apps' floor gives it, thinking/catalog.rs `AppTitles`).
pub type AppTitle<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Whether a panel listens now (the live channel has one).
pub type PanelsOpen = Arc<dyn Fn() -> bool + Send + Sync>;

/// Brings the app's window up: the desktop app sets it (desktop/src-tauri/src/main.rs); a gateway in a shell has none.
pub type WindowShower = Arc<dyn Fn() + Send + Sync>;

static WINDOW: OnceLock<WindowShower> = OnceLock::new();

/// Whether an MCP window's view is still open: the MCP service says (docs/plans/mcp-apps.md).
pub type ViewAlive = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// The kind of the line of an MCP tool's window (docs/plans/mcp-apps.md, stage 2).
pub const VIEW: &str = "view";

/// The kind of the line that takes back a claim of the answer above it (stage 6 of
/// docs/plans/agent-first-decisions.md).
pub const CORRECTION: &str = "correction";
/// A task of this chat became a project: the line it leaves here, with the project it went to.
pub const PROMOTED: &str = "promoted";

/// The kind of the line of a card of the kit's parts under an answer: a model's `show_card`, a built-in skill's
/// `Outcome.card` (docs/architecture/cards.md).
pub const RESULT: &str = "result";
/// In a card's JSON: it was made of its answer's own words, so an app that does not draw it loses nothing without it.
pub const REPEATS: &str = "repeats";
/// What the name of the folder of such a card's pictures begins with, among the works' (`files/work/chat-<hex>`,
/// agent_media.rs).
pub const CARD_PICTURES: &str = "chat-";

/// How a card's JSON names a picture of such a folder.
fn pictures_mark() -> String {
    format!("files/work/{CARD_PICTURES}")
}

/// The folders of pictures a card's JSON names.
fn folders_in(card: &str, folders: &mut std::collections::HashSet<String>) {
    let mark = pictures_mark();
    for (at, _) in card.match_indices(&mark) {
        let rest: String = card[at + mark.len()..].chars().take_while(char::is_ascii_hexdigit).collect();
        folders.insert(format!("{CARD_PICTURES}{rest}"));
    }
}

/// The kind of the line of a timer the gateway keeps on the computer, under the answer that set it: `{kind, timer,
/// device}`, and once it is gone `end` and `endAt` (docs/plans/landing-chat-tasks.md §4.4).
pub const TIMER: &str = "timer";

/// A window noted for the line under its request's answer: where and by whom it was called, when, its card.
struct NotedView {
    device: String,
    /// The chat it was called in, when known: another chat's request on the same device does not take it.
    thread: Option<String>,
    who: Option<String>,
    at: u64,
    card: Value,
    /// A built-in skill's card (`Outcome.card`): it knows the device, not the person; a model's own card of the same
    /// request takes its place.
    skill: bool,
}

/// Whether what a call left and a request are of one chat, as far as both name theirs.
pub(super) fn same_chat(left: Option<&str>, asked: Option<&str>) -> bool {
    left.zip(asked).is_none_or(|(left, asked)| left == asked)
}

/// The desktop app's window for a place asked for by the computer's own ear («открой проекты» on the talk key).
pub fn set_window_shower(show: WindowShower) {
    let _ = WINDOW.set(show);
}

fn rules_of(words: &'static pack::ChatWords) -> Arc<ChatRules> {
    static COMPILED: LazyLock<Mutex<HashMap<usize, Arc<ChatRules>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    let key = words as *const pack::ChatWords as usize;
    let compile = |patterns: &[&str]| -> Vec<Regex> {
        patterns.iter().map(|pattern| Regex::new(pattern).expect("a valid pattern of a pack")).collect()
    };
    locked(&COMPILED)
        .entry(key)
        .or_insert_with(|| {
            let places = words
                .places
                .iter()
                .map(|(place, pattern)| (*place, Regex::new(pattern).expect("a valid pattern of a pack")))
                .collect();
            Arc::new(ChatRules {
                create: compile(words.create),
                what: compile(words.what),
                now: compile(words.now),
                places,
                desk: compile(words.desk.unwrap_or(&[])),
            })
        })
        .clone()
}

/// Whether these words begin with a project's name, each word in any of its forms: «переезда в тбилиси» begins
/// with «Переезд».
fn names_start(words: &[&str], title: &str) -> bool {
    let name = crate::skills::text::normalize(title);
    let wanted: Vec<&str> = name.split_whitespace().collect();
    !wanted.is_empty()
        && wanted.len() <= words.len()
        && wanted.iter().zip(words).all(|(want, word)| crate::skills::text::alike(want, word))
}

/// A name as said, with its first letter up: «переезд» → «Переезд».
fn as_title(name: &str) -> String {
    let mut chars = name.trim().chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A request's phrase as its line keeps it: the words, the card of its files, and the set of its marks.
struct Phrase {
    text: String,
    files: Option<Value>,
    marks: Option<String>,
}

/// What a request's answer line carries besides the journal's words: the work's card, and the correction said after
/// the answer (it has a line of its own).
struct Answer<'a> {
    card: Option<Value>,
    correction: Option<&'a str>,
    /// Who thought it, for the line under it (`thought_of`).
    thought: Option<Value>,
    /// What it shows (shown.rs).
    shows: super::shown::Shows,
}

/// An answer without the correction said at its end: the audio side keeps everything it said as the answer.
fn without_correction(answer: &str, correction: Option<&str>) -> String {
    let Some(words) = correction.map(str::trim).filter(|words| !words.is_empty()) else { return answer.to_string() };
    match answer.trim_end().strip_suffix(words) {
        Some(before) => before.trim_end().to_string(),
        None => answer.to_string(),
    }
}

/// What a work's change writes into its chat: a question, or how it ended.
fn line_of_change(change: &str) -> bool {
    matches!(change, "asks" | "ready" | "done" | "failed" | "unfinished" | "stopped" | "interrupted")
}

pub struct Chat {
    me: Weak<Chat>,
    db: Arc<Db>,
    events: EventBus,
    talk: Arc<TalkLayer>,
    memory: Option<Arc<MemoryService>>,
    folders: OnceLock<Arc<dyn ProjectFolders>>,
    /// Whether a panel listens: a place asked for by voice is said open only then.
    panels: OnceLock<PanelsOpen>,
    /// Works begun that no line carries yet: their id and when.
    alone: Mutex<HashMap<String, u64>>,
    /// The projects' folders the works under way came to, by work, until their end tells what they made there. In
    /// memory: a work that began before a restart has none.
    looks: Mutex<HashMap<String, Vec<Look>>>,
    /// The files of one task at a time go to the project it became (talk/task_files.rs).
    pub(super) moving: Mutex<()>,
    /// Requests said on a phone's panel, until they end.
    phones: Mutex<Vec<String>>,
    /// The keys of the messages taken, so that one sent twice is taken once.
    pub(super) once: Arc<super::once::Once>,
    /// The files' card of a request's phrase, until it ends (docs/plans/chat-attach.md).
    cards: Mutex<Vec<(String, Value)>>,
    /// The files' floor: held files placed into a chat's folder and read (none on a station).
    files: OnceLock<Arc<dyn super::attach::TalkFiles>>,
    /// The project or the task open on a device's screen now, and until when: the device's own ear says its phrases there
    /// (the focus of docs/plans/audio-interface.md, «Задел на несколько дел», rule 2; talk/place.rs). By the device: this
    /// computer, a person's phone.
    focus: Mutex<HashMap<String, (Open, u64)>>,
    /// The windows of MCP tools' calls, until their request ends (docs/plans/mcp-apps.md).
    views: Mutex<Vec<NotedView>>,
    /// Whether a window's view is still open: the MCP service says.
    view_alive: OnceLock<ViewAlive>,
    /// The sentences that took back a claim of an answer, by its request, until it ends (stage 6 of
    /// docs/plans/agent-first-decisions.md).
    corrections: Mutex<Vec<(String, String)>>,
    /// What tools gave, held until it is shown (given.rs), and what the requests under way show (shown.rs).
    pub(super) given: OnceLock<Arc<super::given::Given>>,
    pub(super) shows: Mutex<Vec<super::shown::Noted>>,
    /// The last screenshots of the screen runs that have not ended yet, by the run (shown.rs).
    pub(super) frames: Mutex<Vec<(String, String)>>,
}

/// What a line points at, as it is kept (`talk_messages.about`).
fn about_of(origin: &Origin) -> Option<Value> {
    // Marks on one thing are words about it, for a screen that knows no marks.
    let mut things = origin.things();
    things.next().filter(|_| things.next().is_none()).map(|about| json!(about))
}

/// Where a line goes: the chat, the task it belongs to, and whether it was said inside the task, where only the task
/// shows it (docs/plans/task-threads.md, section 2).
#[derive(Clone, Copy)]
struct Where<'a> {
    thread: &'a Thread,
    task: Option<&'a str>,
    side: bool,
}

impl<'a> Where<'a> {
    /// A work's own lines, what it asks and how it ends: where the work was asked for. A separate task begun from
    /// inside another has its row in the chat.
    fn of(work: &'a Work, thread: &'a Thread) -> Where<'a> {
        Where { thread, task: Some(&work.task), side: work.origin.task.as_ref().is_some_and(|task| *task == work.task) }
    }

    fn line(&self) -> NewMessage {
        NewMessage {
            thread: self.thread.id.clone(),
            task: self.task.map(str::to_string),
            side: self.side,
            ..NewMessage::default()
        }
    }
}

/// A folder a work writes to, as the work found it when it came there.
struct Look {
    /// The project's thread; none — the folder is its task's own.
    project: Option<String>,
    place: super::attach::Place,
    /// Since when the work is there.
    since: u64,
    /// What the folder held (`TalkFiles::snapshot`). None: too big to see whole.
    held: Option<super::attach::Snapshot>,
}

/// Whether a work ran between two moments: from its start to its end, or on while it goes. One with no end that does
/// not go now — paused, or left so by a restart — ran until its last change, and one still queued has not run: a work
/// that never ended does not overlap every later one. One that ended as the other began did not run beside it: a
/// task's next run begins so.
fn ran_between(work: &Work, from: u64, to: u64) -> bool {
    let until = match work.ended_at {
        Some(at) => at,
        None if work.going() => u64::MAX,
        None if work.state.queued() => return false,
        None => work.updated_at,
    };
    work.started_at <= to && until > from
}

/// The card a line of a work carries: the run, and the task it is a part of, whose newest state its row shows.
pub fn work_card(work: &Work) -> Value {
    json!({
        "kind": "work",
        "work": work.id,
        "task": work.task,
        "startedAt": work.started_at,
        "state": work.state.as_str(),
    })
}

/// The card of an MCP tool's window, on a line under the answer (docs/plans/mcp-apps.md, stage 2): the view the panel
/// opens, its server and tool, and the tool's text, shown once the view is gone.
pub fn view_card(view: &crate::dialog::dialog_service::ToolView) -> Value {
    json!({ "kind": VIEW, "view": view.id, "server": view.server, "tool": view.tool, "text": cut(&view.text) })
}

/// The channel of a phrase: where it was said.
pub fn channel_of(origin: &Origin) -> &'static str {
    match origin.device.as_str() {
        COMPUTER if origin.phone => PHONE,
        COMPUTER => "computer",
        "telegram" => "telegram",
        // A phone's talk (docs/plans/phone-ear.md, stage 2): signed «Телефон», as a phrase typed on a phone.
        device if crate::core::origin::is_phone(device) => PHONE,
        _ => "speaker",
    }
}

/// A day on the home's clock: `YYYY-MM-DD`.
pub fn day_of(at: u64, zone: Tz) -> String {
    zone.timestamp_millis_opt(at as i64).single().map(|time| time.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// The home's time zone, as the dialog knows it.
pub fn home_zone() -> Tz {
    crate::dialog::llm::limits::home_timezone()
        .and_then(|zone| zone.parse().ok())
        .or_else(|| crate::skills::own::alarms_skill::DEFAULT_TIMEZONE.parse().ok())
        .unwrap_or(Tz::UTC)
}

/// A moment on the home's clock, as it is told to a person or a system.
pub fn at_home(at: u64) -> Option<chrono::DateTime<Tz>> {
    home_zone().timestamp_millis_opt(at as i64).single()
}

/// A request's start in ms: its ISO time, else now.
fn ms_of(iso: &str) -> u64 {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|at| at.with_timezone(&Utc).timestamp_millis().max(0) as u64)
        .unwrap_or_else(|_| now_ms())
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn cut(text: &str) -> String {
    text.trim().chars().take(TEXT_MAX).collect()
}

/// A project's name as people give it: trimmed, quotes and dots off its ends, one space between words.
pub fn clean_title(title: &str) -> String {
    let words: Vec<&str> = title.split_whitespace().collect();
    let joined = words.join(" ");
    joined
        .trim_matches(|c: char| matches!(c, '«' | '»' | '"' | '„' | '“' | '”' | '\'' | '.' | ',' | '!' | '?'))
        .trim()
        .chars()
        .take(TITLE_MAX)
        .collect()
}

impl Chat {
    pub fn new(db: Arc<Db>, events: EventBus, talk: Arc<TalkLayer>, memory: Option<Arc<MemoryService>>) -> Arc<Chat> {
        let chat = Arc::new_cyclic(|me| Chat {
            me: me.clone(),
            db,
            events,
            talk,
            memory,
            folders: OnceLock::new(),
            panels: OnceLock::new(),
            alone: Mutex::new(HashMap::new()),
            looks: Mutex::new(HashMap::new()),
            moving: Mutex::new(()),
            phones: Mutex::new(Vec::new()),
            once: Arc::default(),
            cards: Mutex::new(Vec::new()),
            files: OnceLock::new(),
            focus: Mutex::default(),
            views: Mutex::new(Vec::new()),
            view_alive: OnceLock::new(),
            corrections: Mutex::new(Vec::new()),
            given: OnceLock::new(),
            shows: Mutex::new(Vec::new()),
            frames: Mutex::new(Vec::new()),
        });
        chat.talk.set_chat(Arc::downgrade(&chat));
        chat
    }

    /// The files' floor gives the way to make a project's folder.
    pub fn set_folders(&self, folders: Arc<dyn ProjectFolders>) {
        let _ = self.folders.set(folders);
    }

    /// The files' floor gives the way to place and read the files attached at the line.
    pub fn set_files(&self, files: Arc<dyn super::attach::TalkFiles>) {
        let _ = self.files.set(files);
    }

    /// The files' floor, where files may be attached.
    pub fn files(&self) -> Option<Arc<dyn super::attach::TalkFiles>> {
        self.files.get().cloned()
    }

    /// Files dropped on the app's window: held, and the panels told (`talk.dropped`, the ids as its subject) — the chat
    /// that is open shows them as chips (docs/plans/chat-attach.md, 3.1). Folders keep their own offer. `no-room` among
    /// the ids: the disk had no room for some.
    pub fn dropped(&self, paths: &[std::path::PathBuf]) -> Vec<super::attach::Held> {
        let Some(files) = self.files() else { return Vec::new() };
        let super::attach::HeldPaths { held, no_room } = files.hold_paths(paths);
        let mut told: Vec<&str> = held.iter().map(|file| file.id.as_str()).collect();
        told.extend(no_room.then_some("no-room"));
        if !told.is_empty() {
            self.events.emit(GatewayEvent::TalkDropped { files: told.join(",") });
        }
        held
    }

    /// The live channel says whether a panel listens.
    pub fn set_panels(&self, open: PanelsOpen) {
        let _ = self.panels.set(open);
    }

    pub fn talk(&self) -> &Arc<TalkLayer> {
        &self.talk
    }

    pub fn db(&self) -> &Arc<Db> {
        &self.db
    }

    /// Listens on the bus and folds the old days now and then (inside a tokio runtime).
    pub fn start(self: &Arc<Self>) {
        self.all_files_follow();
        let me = Arc::downgrade(self);
        self.events.on("chat", move |event| {
            let Some(chat) = me.upgrade() else { return };
            match &*event {
                GatewayEvent::RequestUpdated { request } if request.status != RequestStatus::Active => {
                    chat.on_request(request);
                }
                GatewayEvent::WorkChanged { work, change, .. } => chat.on_work(work, change),
                _ => {}
            }
        });
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut every = tokio::time::interval(FOLD_EVERY);
            loop {
                every.tick().await;
                let Some(chat) = me.upgrade() else { return };
                chat.fold_old_days(now_ms(), home_zone());
                if let Some(results) = chat.talk.results() {
                    chat.runs_over(results);
                    results.sweep(now_ms());
                    results.keep_to_limit();
                }
                if let Some(given) = chat.given() {
                    given.sweep(now_ms());
                }
                if let Some(marks) = chat.talk.marks() {
                    marks.sweep(chat.files().and_then(|files| files.copies_folder()).as_deref());
                }
            }
        });
    }

    /// What was set aside for a run that ended while the hub was not there: the step it was is written now.
    fn runs_over(&self, results: &super::results::Results) {
        for key in results.history().set_aside() {
            match key.strip_prefix("work-").and_then(|work| self.talk.works().get(work)) {
                Some(work) if work.ended() => results.run_over(&work),
                Some(_) => {}
                None => results.history().drop_aside(&key),
            }
        }
    }

    /// A request of the panel began: said on a phone (signed «Телефон»), with files (its line carries their card).
    pub fn note_start(&self, request: &str, phone: bool, card: Option<Value>) {
        if phone {
            self.note_phone(request);
        }
        if let Some(card) = card {
            let mut cards = locked(&self.cards);
            cards.push((request.to_string(), card));
            let over = cards.len().saturating_sub(PHONES_KEPT);
            cards.drain(..over);
        }
    }

    fn took_card(&self, request: &str) -> Option<Value> {
        let mut cards = locked(&self.cards);
        let at = cards.iter().position(|(known, _)| known == request)?;
        Some(cards.remove(at).1)
    }

    /// The MCP service says whether a window's view is open.
    pub fn set_view_alive(&self, alive: ViewAlive) {
        let _ = self.view_alive.set(alive);
    }

    /// Whether a window's view is open; without the MCP service, no.
    pub fn view_alive(&self, id: &str) -> bool {
        self.view_alive.get().is_some_and(|alive| alive(id))
    }

    /// A tool's call made a window (docs/plans/mcp-apps.md): a line under the answer of the request it ran in carries
    /// it, in that request's chat.
    pub fn note_view(&self, origin: &Origin, card: Value) {
        let mut views = locked(&self.views);
        views.push(NotedView {
            device: origin.device.clone(),
            thread: origin.thread.clone(),
            who: origin.who.clone(),
            at: now_ms(),
            card,
            skill: false,
        });
        let over = views.len().saturating_sub(PHONES_KEPT);
        views.drain(..over);
    }

    /// A built-in skill's card for the request now on a device (docs/architecture/cards.md, «The sources and their
    /// doors»): a `result` line under its answer once the request ends. Our own skills build it, so it is the kit's.
    pub fn note_skill_card(&self, device: &str, thread: Option<&str>, parts: Value) {
        if !parts.as_object().is_some_and(|parts| !parts.is_empty()) {
            return;
        }
        // The computer's timer is a line of its own, drawn live from the timer (§4.4); anything else is the kit's parts.
        let card = if parts["kind"] == TIMER { parts } else { json!({ "kind": RESULT, "parts": parts }) };
        let mut views = locked(&self.views);
        let thread = thread.map(str::to_string);
        views.push(NotedView { device: device.to_string(), thread, who: None, at: now_ms(), card, skill: true });
        let over = views.len().saturating_sub(PHONES_KEPT);
        views.drain(..over);
    }

    /// An app's card under the answer of a request that app answered (docs/plans/landing-chat-tasks.md §4.3): its
    /// parts as they were then, with `app`. Once an answer, and never over a card already there (a model's own).
    pub fn app_card_line(&self, request: &str, card: Value) -> bool {
        let Ok(Some((answer, carded))) = threads::answer_of(&self.db, request) else { return false };
        if carded {
            return false;
        }
        let wrote = self.keep(NewMessage {
            thread: answer.thread.clone(),
            at: answer.at + 1,
            who: Some(Who::Character),
            text: String::new(),
            card: Some(card),
            channel: answer.channel.clone(),
            device: answer.device.clone(),
            ..NewMessage::default()
        });
        if wrote {
            self.changed(&answer.thread);
        }
        wrote
    }

    /// Whether a card stands under a request's answer; none: the answer is not in the chat yet.
    pub fn answer_carded(&self, request: &str) -> Option<bool> {
        threads::answer_of(&self.db, request).ok().flatten().map(|(_, carded)| carded)
    }

    /// The folders of the pictures a card in a chat or a kept result still shows (`CARD_PICTURES`), for the sweep at
    /// the start. None: they could not be read, so nothing may be taken for a leftover.
    pub fn card_folders(&self) -> Option<std::collections::HashSet<String>> {
        let mut folders = std::collections::HashSet::new();
        for card in threads::pictured_cards(&self.db, &pictures_mark()).ok()? {
            folders_in(&card, &mut folders);
        }
        if let Some(results) = self.talk.results() {
            results.each_card(|card| folders_in(card, &mut folders)).ok()?;
        }
        Some(folders)
    }

    /// Whether a request's answer stands in the chat yet.
    pub fn answer_kept(&self, request: &str) -> bool {
        threads::answer_of(&self.db, request).ok().flatten().is_some()
    }

    /// The windows made on this device, by this person, while a request ran: taken once.
    fn took_views(&self, view: &RequestView, started: u64, ended: u64) -> Vec<Value> {
        let who = view.origin.as_ref().and_then(|origin| origin.who.clone());
        let thread = view.origin.as_ref().and_then(|origin| origin.thread.as_deref());
        let mut views = locked(&self.views);
        let mut taken = Vec::new();
        views.retain(|noted| {
            let its = noted.device == view.device
                && same_chat(noted.thread.as_deref(), thread)
                && (noted.skill || noted.who == who)
                && noted.at + 1000 >= started
                && noted.at <= ended + 5000;
            if its {
                taken.push((noted.skill, noted.card.clone()));
            }
            !its
        });
        // One card an answer (docs/plans/landing-chat-tasks.md §4.3): a model's own `show_card` takes the place of a
        // skill's or a server's card; of those, the last one stands. Windows stand as they are.
        let own = |(skill, card): &(bool, Value)| !skill && card["kind"] == RESULT && card.get("from").is_none();
        let kept = taken.iter().rposition(own).or_else(|| taken.iter().rposition(|(_, card)| card["kind"] == RESULT));
        taken
            .into_iter()
            .enumerate()
            .filter(|(at, (_, card))| card["kind"] != RESULT || Some(*at) == kept)
            .map(|(_, (_, card))| card)
            .collect()
    }

    /// Whether a screen next to the computer's person shows the chat now: the app's window is there, or a panel
    /// listens (stage 4 of docs/plans/mcp-apps.md: the answer may say «Показал на экране»).
    pub fn screen_nearby(&self) -> bool {
        WINDOW.get().is_some() || self.panels.get().is_some_and(|open| open())
    }

    /// The face took back a claim of a request's answer (stage 6 of docs/plans/agent-first-decisions.md): its
    /// sentence stands under the answer, marked as a correction, once the request ends.
    pub fn note_correction(&self, request: &str, words: &str) {
        let mut corrections = locked(&self.corrections);
        corrections.push((request.to_string(), words.to_string()));
        let over = corrections.len().saturating_sub(PHONES_KEPT);
        corrections.drain(..over);
    }

    fn took_correction(&self, request: &str) -> Option<String> {
        let mut corrections = locked(&self.corrections);
        let at = corrections.iter().position(|(known, _)| known == request)?;
        Some(corrections.remove(at).1)
    }

    /// A request said on a phone's panel: its phrase is signed «Телефон».
    pub fn note_phone(&self, request: &str) {
        let mut phones = locked(&self.phones);
        phones.push(request.to_string());
        let over = phones.len().saturating_sub(PHONES_KEPT);
        phones.drain(..over);
    }

    fn took_phone(&self, request: &str) -> bool {
        let mut phones = locked(&self.phones);
        match phones.iter().position(|known| known == request) {
            Some(at) => {
                phones.remove(at);
                true
            }
            None => false,
        }
    }

    /// Whether words are kept now: the memory is on and not paused.
    pub fn words_kept(&self) -> bool {
        self.memory.as_ref().is_none_or(|memory| memory.writing().is_ok())
    }

    /// The home's shared general chat.
    pub fn household(&self) -> Result<Thread, ApiError> {
        threads::main_of(&self.db, HOUSEHOLD, now_ms()).map_err(store_error)
    }

    /// The general chat of whoever this is: a person's own, the home's shared one for the household's voice.
    pub fn main_of(&self, principal: &Principal) -> Result<Thread, ApiError> {
        threads::main_of(&self.db, &owner_of(principal), now_ms()).map_err(store_error)
    }

    /// The chat a person may say something into: their general chat when none is named, else a project of theirs or
    /// one of the general chats they see.
    pub fn thread_for(&self, principal: &Principal, wanted: Option<&str>) -> Result<Thread, ApiError> {
        let Some(wanted) = wanted.filter(|wanted| !wanted.is_empty() && *wanted != "main") else {
            return self.main_of(principal);
        };
        let thread = threads::thread(&self.db, wanted)
            .map_err(store_error)?
            .ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_chat)))?;
        if !self.sees(principal, &thread) {
            return Err(ApiError::not_found(crate::tr!(works::there_is_no_such_chat)));
        }
        Ok(thread)
    }

    /// Whether a person sees a thread: their own, or the home's (its shared general chat, a project made at a station).
    pub fn sees(&self, principal: &Principal, thread: &Thread) -> bool {
        thread.owner == owner_of(principal) || thread.owner == HOUSEHOLD
    }

    /// A chat by its id; none — no such chat.
    pub fn known(&self, id: Option<&str>) -> Option<Thread> {
        threads::thread(&self.db, id?).ok().flatten()
    }

    /// The general chat of an owner, once it is there.
    pub fn general_of(&self, owner: &str) -> Option<Thread> {
        threads::main_of(&self.db, owner, now_ms()).ok()
    }

    /// The threads a person sees: their general chat (made now if new), the home's shared one, their projects.
    pub fn threads_of(&self, principal: &Principal) -> Result<Vec<Thread>, ApiError> {
        self.main_of(principal)?;
        threads::threads_of(&self.db, &owner_of(principal)).map_err(store_error)
    }

    /// The threads a person's view of one chat is made of: a general chat is theirs and the home's shared one.
    pub fn view_of(&self, principal: &Principal, thread: &Thread) -> Result<Vec<String>, ApiError> {
        if thread.kind == ThreadKind::Project {
            return Ok(vec![thread.id.clone()]);
        }
        let mine = self.main_of(principal)?;
        let home = self.household()?;
        let mut ids = vec![mine.id];
        if home.id != ids[0] {
            ids.push(home.id);
        }
        Ok(ids)
    }

    pub fn lines(&self, threads: &[String], before: Option<i64>, limit: usize) -> Result<Vec<Message>, ApiError> {
        threads::messages(&self.db, threads, before, limit.clamp(1, 200)).map_err(store_error)
    }

    /// The lines of one work in the threads (`?work=`, docs/plans/projects-board.md, §12).
    pub fn lines_of_work(
        &self,
        threads: &[String],
        work: &str,
        before: Option<i64>,
        limit: usize,
    ) -> Result<Vec<Message>, ApiError> {
        threads::messages_of_work(&self.db, threads, work, before, limit.clamp(1, 200)).map_err(store_error)
    }

    /// The lines about one result in the threads (`?about=`, docs/plans/file-marks.md, section 2): the talk of one that no
    /// task made.
    pub fn lines_about(
        &self,
        threads: &[String],
        result: &str,
        before: Option<i64>,
        limit: usize,
    ) -> Result<Vec<Message>, ApiError> {
        threads::messages_about(&self.db, threads, result, before, limit.clamp(1, 200)).map_err(store_error)
    }

    /// The lines of a task's talk, in time order: those of the chat and those said inside it.
    pub fn lines_of_task(&self, task: &str, before: Option<i64>, limit: usize) -> Result<Vec<Message>, ApiError> {
        threads::messages_of_task(&self.db, task, before, limit.clamp(1, 400)).map_err(store_error)
    }

    /// A new project of a person: its chat and its folder `Projects/<name>` (`folder_names`).
    pub fn create_project(&self, principal: &Principal, title: &str) -> Result<Thread, ApiError> {
        let title = clean_title(title);
        if title.is_empty() {
            return Err(ApiError::field("title", crate::tr!(works::name_project)));
        }
        let owner = owner_of(principal);
        if threads::project_named(&self.db, &owner, &title).map_err(store_error)?.is_some() {
            return Err(ApiError::conflict(crate::tr!(works::there_is_project, title = title)));
        }
        let thread = threads::create_project(&self.db, &owner, &title, None, now_ms()).map_err(store_error)?;
        // The folder bears a piece of the project's id: it is made after the project.
        let made = self.folders.get().map(|folders| folders.make(&super::folder_names::of_project(&title, &thread.id)));
        let thread = match made {
            Some(Ok(name)) => {
                threads::update_project(&self.db, &thread.id, None, Some(&format!("{PROJECTS}/{name}")), None)
                    .map_err(store_error)?
                    .unwrap_or(thread)
            }
            Some(Err(error)) => {
                tracing::warn!(target: "chat", "a project's folder is not made: {error}");
                thread
            }
            None => thread,
        };
        // Who made it (docs/plans/projects-board.md, §11): a person; a station's or an agent's project has nobody.
        let thread = match principal.kind {
            PrincipalKind::User => {
                threads::set_field(&self.db, &thread.id, &threads::Field::MadeBy(Some(owner.clone())))
                    .map_err(store_error)?
                    .unwrap_or(thread)
            }
            _ => thread,
        };
        self.changed(&thread.id);
        Ok(thread)
    }

    /// A field of a project the person may change set (docs/plans/projects-board.md, §11): kept, told to the clients
    /// (`talk.changed`) and written to the event log (`project.change`). `how` is `said` for a person, `told` for an
    /// agent.
    pub fn set_field(
        &self,
        principal: &Principal,
        id: &str,
        field: threads::Field,
        how: crate::course::How,
    ) -> Result<Thread, ApiError> {
        let before = self.own_project(principal, id)?;
        let after = threads::set_field(&self.db, &before.id, &field)
            .map_err(store_error)?
            .ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_project)))?;
        self.field_event(principal, &before, &after, &field, how);
        // Shared with the home, or one's own again: what it made is seen by whoever sees it now.
        if let (threads::Field::Owner(_), Some(results)) = (&field, self.talk.results()) {
            results.owned_by(&after);
        }
        self.changed(&after.id);
        Ok(after)
    }

    /// The event `project.change`: the field, what it was and what it is.
    fn field_event(
        &self,
        principal: &Principal,
        before: &Thread,
        after: &Thread,
        field: &threads::Field,
        how: crate::course::How,
    ) {
        use crate::course::{self, kinds, Event};
        let value = |thread: &Thread| -> serde_json::Value {
            match field {
                threads::Field::Sub(_) => serde_json::json!(thread.sub),
                threads::Field::Leader(_) => serde_json::json!(thread.leader),
                threads::Field::Rules(_) => serde_json::json!(thread.rules),
                threads::Field::Paused(_) => serde_json::json!(thread.paused_at.is_some()),
                threads::Field::WorkFolder(_) => serde_json::json!(thread.work_folder),
                threads::Field::MadeBy(_) => serde_json::json!(thread.made_by),
                threads::Field::Owner(_) => serde_json::json!(thread.shared()),
            }
        };
        let event =
            Event::new(course::new_course(), kinds::PROJECT_CHANGE, who_did(principal), how).data(serde_json::json!({
                "thread": after.id,
                "field": field.name(),
                "from": value(before),
                "to": value(after),
            }));
        self.db.course().write(event);
    }

    /// «Сделать проектом» (docs/plans/projects-board.md, §12): a task becomes a project. A thread and a folder are made
    /// under the task's title (a number added when the name is taken), the work's `origin.thread` is set so its later
    /// lines go there, and the chat it was in gets «Задача стала проектом «…»».
    pub fn promote(&self, principal: &Principal, work: &str) -> Result<Thread, ApiError> {
        self.promote_titled(principal, work, None, None)
    }

    /// The same under a title of its own (words, the agent's `project_start`); none — the task's title. The task's
    /// files go along (talk/task_files.rs); `but`: the run whose agent asks for it, and is told where they are.
    fn promote_titled(
        &self,
        principal: &Principal,
        work: &str,
        title: Option<&str>,
        but: Option<&str>,
    ) -> Result<Thread, ApiError> {
        let work =
            self.talk.works().get(work).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
        if work
            .origin
            .thread
            .as_deref()
            .and_then(|id| threads::thread(&self.db, id).ok().flatten())
            .is_some_and(|thread| thread.kind == ThreadKind::Project)
        {
            return Err(ApiError::conflict(crate::tr!(works::this_task_is)));
        }
        let before = self.thread_of(&work.origin);
        let named = title.map(clean_title).filter(|title| !title.is_empty());
        let base = named.unwrap_or_else(|| clean_title(&self.talk.works().name_of_task(&work)));
        let base = if base.is_empty() { crate::tr!(own_agent::task) } else { base };
        let owner = owner_of(principal);
        let mut title = base.clone();
        for n in 2..100 {
            if threads::project_named(&self.db, &owner, &title).map_err(store_error)?.is_none() {
                break;
            }
            title = format!("{base} ({n})");
        }
        let project = self.create_project(principal, &title)?;
        // What the run that asks has made so far is its own before it goes and stands among the project's files.
        if let (Some(files), Some(run)) = (self.files(), but.and_then(|run| self.talk.works().get(run))) {
            let looks = locked(&self.looks).remove(&run.id).unwrap_or_default();
            let run = self.left_by(&*files, run, looks);
            if let Some(results) = self.talk.results() {
                results.run_over(&run);
            }
        }
        self.files_go(&work.task, &project, but);
        // The whole task goes: every run of it, its talk and its results (docs/plans/task-threads.md, section 2).
        self.talk.move_task(&work.task, &project, &who_did(principal));
        if let Some(thread) = before {
            let text = crate::tr!(works::task_became_project, title = project.title);
            if self.keep(NewMessage {
                thread: thread.id.clone(),
                at: now_ms(),
                who: Some(Who::Character),
                text,
                card: Some(json!({ "kind": PROMOTED, "work": work.id, "thread": project.id })),
                ..NewMessage::default()
            }) {
                self.changed(&thread.id);
            }
        }
        Ok(project)
    }

    /// The agent's `project_start` (docs/plans/agent-first.md, §11): the person asked it for a project. Made under the
    /// agent's title, and the work is put in it (as «Сделать проектом») with the files it has. The event `work.project`
    /// names the agent. A work already in a project keeps it: `false` says nothing was made.
    pub fn start_project_for_agent(&self, agent: &str, work: &str, title: &str) -> Result<(Thread, bool), ApiError> {
        let (project, made) = self.project_of_work(work, Some(title), Some(work))?;
        if made {
            use crate::course::{self, kinds, Event, How};
            let event = Event::new(course::new_course(), kinds::WORK_PROJECT, course::agent(agent), How::Told)
                .work(work.to_string())
                .data(json!({ "project": project.id, "title": project.title }));
            self.db.course().write(event);
        }
        Ok((project, made))
    }

    /// The project a work's task becomes when nobody pressed a button for it, by words or by its agent: of whoever the
    /// task is for — the owner of the chat it was asked in, else who asked, else the home. A task in a project keeps
    /// it: `false`.
    pub(super) fn project_of_work(
        &self,
        work: &str,
        title: Option<&str>,
        but: Option<&str>,
    ) -> Result<(Thread, bool), ApiError> {
        let found =
            self.talk.works().get(work).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
        if let Some(project) = self.talk.project_of(&found) {
            return Ok((project, false));
        }
        let owner = found
            .origin
            .thread
            .as_deref()
            .and_then(|id| threads::thread(&self.db, id).ok().flatten())
            .map(|thread| thread.owner)
            .or_else(|| found.origin.who.clone())
            .unwrap_or_else(|| HOUSEHOLD.to_string());
        use crate::core::identity::principal::{household_principal, user_principal};
        use crate::core::identity::Role;
        let principal = if owner == HOUSEHOLD {
            household_principal(Role::Member, None)
        } else {
            user_principal(&owner, &owner, Role::Member, None)
        };
        Ok((self.promote_titled(&principal, work, title, but)?, true))
    }

    /// The agent's `project_way` (docs/plans/agent-first.md, §11): how things are made in the project of its work —
    /// `desk` (at the Workshop, on the desk) or `program` (a program of its own in the project's folder). Kept as the
    /// rules' `make`; the board's switches keep it. Only a work in a project has one.
    pub fn set_way_for_agent(&self, agent: &Principal, work: &str, way: &str) -> Result<Thread, ApiError> {
        if !WAYS.contains(&way) {
            return Err(ApiError::field("way", "way: desk or program"));
        }
        let found =
            self.talk.works().get(work).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
        let before =
            self.talk.project_of(&found).ok_or_else(|| ApiError::conflict(crate::tr!(works::this_task_is_not)))?;
        let mut rules = before.rules.clone().filter(Value::is_object).unwrap_or_else(|| json!({}));
        rules[WAY_RULE] = json!(way);
        let field = threads::Field::Rules(Some(rules));
        let after = threads::set_field(&self.db, &before.id, &field)
            .map_err(store_error)?
            .ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_project)))?;
        self.field_event(agent, &before, &after, &field, crate::course::How::Told);
        self.changed(&after.id);
        Ok(after)
    }

    /// A project made shared, or back to one's own (docs/plans/projects-board.md, §10). Back to one's own only for an
    /// admin or the one who made it: the thread's owner then is the one who made it, else the admin.
    pub fn share(&self, principal: &Principal, id: &str, shared: bool, admin: bool) -> Result<Thread, ApiError> {
        let thread = self.own_project(principal, id)?;
        if thread.shared() == shared {
            return Ok(thread);
        }
        let owner = if shared {
            HOUSEHOLD.to_string()
        } else {
            let me = owner_of(principal);
            if !admin && thread.made_by.as_deref() != Some(me.as_str()) {
                return Err(ApiError::forbidden(crate::tr!(works::only_one_who_made)));
            }
            thread.made_by.clone().unwrap_or(me)
        };
        if owner == HOUSEHOLD && principal.kind != PrincipalKind::User {
            return Err(ApiError::forbidden(crate::tr!(works::only_person_can)));
        }
        self.set_field(principal, id, threads::Field::Owner(owner), crate::course::How::Said)
    }

    /// A project of this person renamed, archived or brought back. Its folder keeps its name: links to it stay.
    pub fn update_project(
        &self,
        principal: &Principal,
        id: &str,
        title: Option<&str>,
        archived: Option<bool>,
    ) -> Result<Thread, ApiError> {
        let thread = self.own_project(principal, id)?;
        let title = title.map(clean_title);
        if let Some(title) = &title {
            if title.is_empty() {
                return Err(ApiError::field("title", crate::tr!(works::name_project)));
            }
            if threads::project_named(&self.db, &thread.owner, title)
                .map_err(store_error)?
                .is_some_and(|other| other.id != thread.id)
            {
                return Err(ApiError::conflict(crate::tr!(works::there_is_project, title = title)));
            }
        }
        let thread = threads::update_project(&self.db, &thread.id, title.as_deref(), None, archived)
            .map_err(store_error)?
            .ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_project)))?;
        self.changed(&thread.id);
        Ok(thread)
    }

    /// A project of this person goes with its chat, its tasks and their results; its folder stays: the files are the
    /// person's. A task that does not stop keeps the project (`TalkLayer::delete_task`).
    pub async fn delete_project(&self, principal: &Principal, origin: &Origin, id: &str) -> Result<(), ApiError> {
        let thread = self.own_project(principal, id)?;
        let who = who_did(principal);
        for task in self.talk.works().tasks_of_thread(&thread.id) {
            self.talk.delete_task(origin, &task, &who).await.map_err(|refusal| {
                ApiError::conflict(refusal.for_person(super::pack::of(self.talk.lang(&origin.device))))
            })?;
        }
        if let Some(results) = self.talk.results() {
            results.forget_thread(&thread.id);
        }
        threads::delete_project(&self.db, &thread.id).map_err(store_error)?;
        self.changed(&thread.id);
        Ok(())
    }

    /// A project this person may change: their own, or the home's. Anyone else is told there is no such project.
    pub fn own_project(&self, principal: &Principal, id: &str) -> Result<Thread, ApiError> {
        threads::thread(&self.db, id)
            .map_err(store_error)?
            .filter(|thread| thread.kind == ThreadKind::Project && self.sees(principal, thread))
            .ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_project)))
    }

    /// A project by its name as people say it, in any of its forms («переезда» is «Переезд»): an owner's, or (none)
    /// any of the home's.
    pub fn project_said(&self, owner: Option<&str>, words: &str) -> Option<Thread> {
        let said = crate::skills::text::normalize(words);
        let heard: Vec<&str> = said.split_whitespace().collect();
        let projects = self.projects_of(owner);
        if let Some(found) = projects.iter().find(|thread| crate::skills::text::normalize(&thread.title) == said) {
            return Some(found.clone());
        }
        projects.into_iter().find(|thread| {
            let name = crate::skills::text::normalize(&thread.title);
            name.split_whitespace().count() == heard.len() && names_start(&heard, &thread.title)
        })
    }

    /// A project's command by voice: «заведи проект …», «что в проекте …».
    pub fn hear(&self, pack: &Pack, normalized: &str) -> Option<Heard> {
        let rules = rules_of(pack.chat);
        // «Открой проекты» on the talk key or to a station: the panel's own place, never a work named so.
        if let Some((place, _)) = rules.places.iter().find(|(_, rule)| rule.is_match(normalized)) {
            return Some(Heard::Place { place: place.to_string() });
        }
        // «Открой стол кофейни»: only a project there is; else the phrase goes on (docs/plans/widgets-apps.md, stage 2).
        if let Some(name) = rules.desk.iter().find_map(|rule| rule.captures(normalized)?.name("name")) {
            let name = name.as_str().trim();
            if !name.is_empty() && self.project_said(None, name).is_some() {
                return Some(Heard::ProjectDesk { name: name.to_string() });
            }
        }
        if rules.now.iter().any(|rule| rule.is_match(normalized)) {
            return Some(Heard::Now);
        }
        if let Some(found) = rules.create.iter().find_map(|rule| rule.captures(normalized)) {
            let name = found.name("name").map(|name| as_title(name.as_str())).filter(|name| !name.is_empty());
            return Some(Heard::ProjectNew { name });
        }
        let found = rules.what.iter().find_map(|rule| rule.captures(normalized))?;
        let name = found.name("name")?.as_str().trim().to_string();
        // Only a project there is: «что в проекте» of something else is the model's.
        self.project_said(None, &name)?;
        Some(Heard::ProjectWhat { name })
    }

    /// «Открой проекты»: the open panels go to the place (`talk.place`), and the app's window comes up when the
    /// computer's own ear heard it. Said: the place opened, or that no panel is open to show it.
    pub fn open_place(&self, device: &str, place: &str, pack: &Pack) -> String {
        let say = &pack.chat.say;
        if !self.show_place(device, place) {
            return say.no_panel.to_string();
        }
        let name = say.places.iter().find(|(id, _)| *id == place).map_or(place, |(_, name)| *name);
        pack::fill(say.opened, &[("place", name)])
    }

    /// The open panels go to `place` (`talk.place`): `chat`, `projects`, `desk`, `works`, `workshop`, `settings` or
    /// `settings:<page>`, `desk:<thread>`, `project:<thread>`. The app's window comes up when it was asked on the
    /// computer. Whether a panel or the window shows it.
    /// A desk was written outside its panel (an agent's `widget_place`): the panels showing it read it again. `desk` as
    /// the panel names it: `gateway`, `helper` or `project:<thread>`.
    pub fn desk_written(&self, desk: &str, at: &str) {
        self.events.emit(GatewayEvent::DeskChanged { desk: desk.to_string(), at: at.to_string() });
    }

    pub fn show_place(&self, device: &str, place: &str) -> bool {
        self.events.emit(GatewayEvent::TalkPlace { place: place.to_string(), device: device.to_string() });
        let window = if device == COMPUTER { WINDOW.get() } else { None };
        if let Some(show) = window {
            show();
        }
        window.is_some() || self.panels.get().is_some_and(|open| open())
    }

    /// «Открой стол кофейни»: the open panels go to the project's desk (`talk.place` `desk:<thread>`; each panel opens
    /// it only when its person sees it), the app's window comes up for the computer's own ear. Only a project the
    /// speaker sees is named: the chat's owner's, else the person who said it, else on the computer any (its panel
    /// opens only what its person sees), else the home's for a station.
    pub fn open_desk(&self, origin: &Origin, name: &str, pack: &Pack) -> String {
        let say = &pack.chat.say;
        let owner = origin
            .thread
            .as_deref()
            .and_then(|id| threads::thread(&self.db, id).ok().flatten())
            .map(|thread| thread.owner)
            .or_else(|| origin.who.clone())
            .or_else(|| (origin.device != COMPUTER).then(|| HOUSEHOLD.to_string()));
        let Some(project) = self.project_said(owner.as_deref(), name) else {
            return pack::fill(say.unknown, &[("title", &as_title(name))]);
        };
        let device = origin.device.as_str();
        self.events.emit(GatewayEvent::TalkPlace { place: format!("desk:{}", project.id), device: device.to_string() });
        let window = if device == COMPUTER { WINDOW.get() } else { None };
        if let Some(show) = window {
            show();
        }
        if window.is_none() && !self.panels.get().is_some_and(|open| open()) {
            return say.no_panel.to_string();
        }
        match say.desk_opened {
            Some(opened) => pack::fill(opened, &[("title", &project.title)]),
            None => pack::fill(say.opened, &[("place", &project.title)]),
        }
    }

    /// The apps a project's desk shows (docs/plans/widgets-apps.md, stage 2): none for a thread that is no project.
    pub fn desk_apps(&self, thread: &str) -> Vec<super::desks::DeskApp> {
        let project =
            threads::thread(&self.db, thread).ok().flatten().filter(|found| found.kind == ThreadKind::Project);
        if project.is_none() {
            return Vec::new();
        }
        match super::desks::kept(&self.db, &super::desks::project_row(thread)) {
            Ok(Some((layout, _))) if layout.is_object() => super::desks::apps_on(&layout),
            _ => Vec::new(),
        }
    }

    /// What a turn in a project's chat is told of its desk: the apps on it, by their names when `titles` gives them,
    /// and how to read a card. None: the thread is no project, or its desk shows no app.
    pub fn desk_note(&self, thread: &str, titles: Option<AppTitle<'_>>) -> Option<String> {
        let apps = self.desk_apps(thread);
        if apps.is_empty() {
            return None;
        }
        let project = threads::thread(&self.db, thread).ok().flatten()?;
        let listed: Vec<String> = apps
            .iter()
            .map(|app| {
                let kind = if app.card.is_some() { "card" } else { "window" };
                match titles.and_then(|titles| titles(&app.app)) {
                    Some(title) => format!("{title} [{}] ({kind})", app.app),
                    None => format!("[{}] ({kind})", app.app),
                }
            })
            .collect();
        let mut note =
            format!("This chat is the project «{}». Its desk shows these apps: {}.", project.title, listed.join(", "));
        if apps.iter().any(|app| app.card.is_some()) {
            note.push_str(
                " When asked what they show, read the card with the tool app_card (the id in brackets) and answer \
                 from it.",
            );
        }
        Some(note)
    }

    /// «Заведи проект „Переезд“»: whoever said it owns it — the person on their panel, the home for a station.
    pub fn create_by_voice(&self, origin: &Origin, name: Option<&str>, pack: &Pack) -> String {
        let say = &pack.chat.say;
        let Some(name) = name.map(clean_title).filter(|name| !name.is_empty()) else {
            return say.unnamed.to_string();
        };
        let owner = origin
            .thread
            .as_deref()
            .and_then(|id| threads::thread(&self.db, id).ok().flatten())
            .map(|thread| thread.owner)
            .unwrap_or_else(|| HOUSEHOLD.to_string());
        if let Some(found) = self.project_said(Some(&owner), &name) {
            return pack::fill(say.exists, &[("title", &found.title)]);
        }
        let principal = Principal {
            kind: if owner == HOUSEHOLD { PrincipalKind::Household } else { PrincipalKind::User },
            id: owner,
            name: String::new(),
            role: None,
            grants: Vec::new(),
            denies: Vec::new(),
        };
        match self.create_project(&principal, &name) {
            Ok(thread) => pack::fill(say.created, &[("title", &thread.title)]),
            Err(error) if error.status.as_u16() == 409 => pack::fill(say.exists, &[("title", &name)]),
            Err(_) => say.failed.to_string(),
        }
    }

    /// «Что в проекте „Переезд“?»: what waits for the person in it, what goes on.
    pub fn what_in(&self, name: &str, pack: &Pack) -> String {
        let say = &pack.chat.say;
        let Some(thread) = self.project_said(None, name) else {
            return pack::fill(say.unknown, &[("title", &as_title(name))]);
        };
        self.talk.settle();
        let asking: Vec<String> = self.talk.waiting().into_iter().map(|work| work.id).collect();
        let own: Vec<Work> = self
            .talk
            .works()
            .all(None, None)
            .into_iter()
            .filter(|work| work.origin.thread.as_deref() == Some(thread.id.as_str()))
            .collect();
        let waiting: Vec<String> =
            own.iter().filter(|work| asking.contains(&work.id)).map(|work| work.title.clone()).collect();
        let going: Vec<String> = own
            .iter()
            .filter(|work| !asking.contains(&work.id) && (work.going() || work.state.queued()))
            .map(|work| work.title.clone())
            .collect();
        let mut said = Vec::new();
        if !waiting.is_empty() {
            said.push(pack::fill(say.waiting, &[("title", &thread.title), ("list", &waiting.join(", "))]));
        }
        if !going.is_empty() {
            said.push(pack::fill(say.going, &[("title", &thread.title), ("list", &going.join(", "))]));
        }
        if said.is_empty() {
            return pack::fill(say.quiet, &[("title", &thread.title)]);
        }
        said.join(" ")
    }

    /// «Что там у меня?»: the top row of «Сейчас» — the work that waits for the person longest unanswered, its question
    /// opened on this device so that «да» or «нет» answers it; else what goes on.
    pub fn what_now(&self, device: &str, pack: &Pack) -> String {
        let say = &pack.chat.say;
        self.talk.settle();
        let mut waiting = self.talk.waiting();
        waiting.sort_by_key(|work| std::cmp::Reverse(work.updated_at));
        if let Some(work) = waiting.first() {
            let line = work
                .question
                .as_ref()
                .map(|question| question.text.clone())
                .or_else(|| work.result.as_ref().map(|result| result.line.clone()))
                .unwrap_or_default();
            self.talk.ask_aloud(work, device, false);
            return pack::fill(say.top, &[("title", &work.title), ("line", &line)]).trim().to_string();
        }
        let going: Vec<String> =
            self.talk.works().all(None, None).into_iter().filter(Work::going).map(|work| work.title).collect();
        if going.is_empty() {
            return say.nothing.to_string();
        }
        pack::fill(say.only_going, &[("list", &going.join(", "))])
    }

    /// The project a phrase puts itself into by its words: «в проекте переезд …», «для переезда …» — the words of
    /// the pack's `into`, then a project's name, within the phrase's first words.
    pub fn project_in_words(&self, pack: &Pack, text: &str) -> Option<Thread> {
        let normalized = crate::skills::text::normalize(text);
        let words: Vec<&str> = normalized.split_whitespace().collect();
        let projects: Vec<Thread> = self.projects_of(None);
        if projects.is_empty() {
            return None;
        }
        for lead in pack.chat.into {
            let lead: Vec<&str> = lead.split_whitespace().collect();
            for at in 0..words.len().min(INTO_WITHIN) {
                if words.len() < at + lead.len() || words[at..at + lead.len()] != lead[..] {
                    continue;
                }
                let rest = &words[at + lead.len()..];
                if let Some(found) = projects.iter().find(|project| names_start(rest, &project.title)) {
                    return Some(found.clone());
                }
            }
        }
        None
    }

    /// The projects of an owner (none — of the whole home), not archived.
    fn projects_of(&self, owner: Option<&str>) -> Vec<Thread> {
        let all = match owner {
            Some(owner) => threads::threads_of(&self.db, owner),
            None => threads::all_projects(&self.db),
        };
        all.unwrap_or_default()
            .into_iter()
            .filter(|thread| thread.kind == ThreadKind::Project && !thread.archived)
            .collect()
    }

    /// A device shows a project or a task now, and a result or a regular task maybe (none — it shows neither): its own
    /// ear says its phrases there, about what is open. A phone's screen is not the computer's.
    pub fn set_focus(&self, principal: &Principal, device: &str, shown: Open) -> Result<(), ApiError> {
        let about = shown.about.and_then(|about| self.talk.pointing(principal, about));
        let timed = shown.timed.and_then(|timer| self.talk.timed_of(&timer, principal));
        let place = match (shown.task, shown.thread) {
            (Some(task), _) => Some(
                self.in_task(principal, &task)
                    .ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_chat)))?,
            ),
            (None, None) if timed.is_none() => None,
            // A regular task of no chat is spoken of in the person's general one.
            (None, id) => {
                let thread = self.thread_for(principal, id.as_deref())?;
                // A general chat is where such a phrase goes anyway: only what is open there makes it a place.
                let place = Open { thread: Some(thread.id), timed: timed.clone(), ..Open::default() };
                (thread.kind == ThreadKind::Project || about.is_some() || timed.is_some()).then_some(place)
            }
        };
        let now = now_ms();
        let mut focus = locked(&self.focus);
        focus.retain(|_, (_, until)| *until >= now);
        match place {
            Some(place) => focus.insert(device.to_string(), (Open { about, ..place }, now + FOCUS_MS)),
            None => focus.remove(device),
        };
        Ok(())
    }

    /// The project or the task open on this device, while it is; the result open there as it is now.
    pub fn open_now(&self, device: &str) -> Option<Open> {
        let (place, until) = locked(&self.focus).get(device).cloned()?;
        let about = place.about.map(|about| self.talk.pointed(about));
        (until >= now_ms() && self.known(place.thread.as_deref()).is_some()).then_some(Open { about, ..place })
    }

    /// An outbox item in its chat (docs/plans/always-on.md, section 5), with no sound: the thread its key names (a
    /// work's: the chat it began in), else the person's general chat, else the home's. Its card carries the item's id,
    /// so the line shows «Промолчал» and «Это надо было сказать» for a quiet one. Whether it was written.
    pub fn outbox_line(&self, item: &crate::outbox::Item, quiet: bool) -> bool {
        let now = now_ms();
        let named = item.thread().and_then(|id| threads::thread(&self.db, id).ok().flatten());
        let of_work = || {
            let work = item.key.strip_prefix("work-").and_then(|id| self.talk.works().get(id))?;
            self.thread_of(&work.origin)
        };
        let of_person = || {
            let person = item.person.as_deref()?;
            threads::main_of(&self.db, person, now).ok()
        };
        let Some(thread) = named.or_else(of_work).or_else(of_person).or_else(|| self.household().ok()) else {
            return false;
        };
        let text = if self.words_kept() { item.text.clone() } else { String::new() };
        // An agent's own timer's work said: its card, as any work's end (its line is written only here).
        let own_work = item
            .key
            .strip_prefix("work-")
            .and_then(|id| self.talk.works().get(id))
            .filter(|work| !quiet && super::ready::agent_source(work).is_some());
        let card = match &own_work {
            Some(work) => work_card(work),
            None => json!({
                "kind": "outbox",
                "id": item.id,
                "source": item.source,
                "quiet": quiet,
                "card": item.card.clone().filter(|card| card.get("telegram").is_none()),
            }),
        };
        let task = own_work.as_ref().map(|work| work.task.as_str());
        let written = self.keep(NewMessage {
            at: now,
            who: Some(Who::Character),
            text,
            card: Some(card),
            ..Where { thread: &thread, task, side: false }.line()
        });
        if written {
            self.changed(&thread.id);
        }
        written
    }

    /// The person reacted to an outbox item: its lines keep the reaction (`card.reaction`), and the panel offers
    /// «Это надо было сказать» or «Да» no more. False: no line of it.
    pub fn outbox_reacted(&self, item: &str, reaction: &str) -> bool {
        let mut kept = false;
        for line in threads::outbox_lines(&self.db, item).unwrap_or_default() {
            let Some(mut card) = line.card else { continue };
            card["reaction"] = json!(reaction);
            if threads::set_card(&self.db, line.id, &card).unwrap_or(false) {
                self.changed(&line.thread);
                kept = true;
            }
        }
        kept
    }

    /// Whether two origins are of one chat as a person sees it: a general chat is theirs with the home's shared one.
    pub(super) fn one_chat(&self, one: &Origin, other: &Origin) -> bool {
        let (Some(one), Some(other)) = (self.thread_of(one), self.thread_of(other)) else { return false };
        let shared = |thread: &Thread| thread.owner == HOUSEHOLD;
        let general = one.kind != ThreadKind::Project && other.kind != ThreadKind::Project;
        one.id == other.id || (general && (shared(&one) || shared(&other)))
    }

    /// The thread a line of this origin goes to: the one it names, else the home's shared general chat.
    fn thread_of(&self, origin: &Origin) -> Option<Thread> {
        if let Some(id) = &origin.thread {
            if let Ok(Some(thread)) = threads::thread(&self.db, id) {
                return Some(thread);
            }
        }
        self.household().ok()
    }

    /// The person whose chat a work reports in; the household's for a work of the home's own chat.
    pub fn owner_of_work(&self, work: &Work) -> String {
        self.thread_of(&work.origin).map_or_else(|| HOUSEHOLD.to_string(), |thread| thread.owner)
    }

    /// A request ended: its phrase and its answer, once.
    fn on_request(&self, view: &RequestView) {
        // The marks it carries (talk/marks.rs): the line keeps them, and says them in words.
        let marked = view.origin.as_ref().and_then(|origin| Some(origin.marks.as_ref()?.set.as_str()));
        let marked = marked.zip(self.talk.marks());
        let taken =
            view.origin.as_ref().and_then(|origin| self.talk.touched_by_request(origin, ms_of(&view.started_at)));
        let stays = worth_a_line(view);
        // Stopped before a word was said and before anybody took it: it goes back to the person, and may come again.
        if !stays && taken.is_none() {
            if let Some((set, marks)) = marked {
                marks.drop_set(set);
            }
            self.once.ended(&view.id, None);
            return;
        }
        let answer = view.answer.clone().unwrap_or_default();
        let (said, written) = match &view.voice {
            Some(voice) => (voice.clone(), Some(answer)),
            None => (answer, None),
        };
        self.once.ended(&view.id, Some(super::once::Ended { said, written, work: taken }));
        if !stays {
            return;
        }
        // The files of the phrase ride on its line (docs/plans/chat-attach.md, 3.3).
        let files = self.took_card(&view.id);
        let Some(text) = view.text.as_deref().map(cut).filter(|text| !text.is_empty() || files.is_some()) else {
            return;
        };
        // A message of files without words: the journal keeps their names, the line only its thumbnails.
        let names = files.as_ref().map(|card| super::attach::names_of(card).join(", "));
        let text = if names.as_deref() == Some(text.as_str()) { String::new() } else { text };
        let text = match marked.and_then(|(set, marks)| marks.get(set)) {
            Some(set) => set.text(TEXT_MAX),
            None => text,
        };
        let origin = view.origin.clone().unwrap_or_else(|| Origin::station(&view.device, true));
        let started = ms_of(&view.started_at);
        let channel = if self.took_phone(&view.id) { "phone" } else { channel_of(&origin) }.to_string();
        // The work this phrase began or added to: its card rides on the answer when it is this chat's.
        let work = self.talk.touched_by_request(&origin, started).and_then(|id| self.talk.works().get(&id));
        // Begun by this phrase, not only added to: a moment before its request was opened, when it was decided at once.
        let began =
            |work: &Work| work.started_at >= started || (origin.turn.is_some() && work.origin.turn == origin.turn);
        // Where it was said is settled where a phrase comes in (talk/place.rs): its line stands there, and so does the
        // work it began. A request that came through no door of the talk has no place: the chat of the work it began,
        // else the project its words name, else the home's chat.
        let begun = || self.known(work.as_ref()?.origin.thread.as_deref());
        let named = || self.project_in_words(super::pack::of(self.talk.lang(&view.device)), &text);
        let placed = self.known(origin.thread.as_deref()).or_else(begun).or_else(named);
        let Some(thread) = placed.or_else(|| self.household().ok()) else { return };
        // The task the lines belong to: the one they were said in, else the one the phrase began or added to.
        let task = origin.task.clone().or_else(|| work.as_ref().map(|work| work.task.clone()));
        // One of another task than the phrase was said in keeps its own row in the chat (`alone_for_a_while`).
        if let Some(work) = work.as_ref().filter(|work| origin.task.as_ref().is_none_or(|task| *task == work.task)) {
            self.claimed(&work.id);
        }
        let card = work
            .as_ref()
            .filter(|work| self.thread_of(&work.origin).is_some_and(|its| its.id == thread.id))
            .map(work_card);
        let at = Where { thread: &thread, task: task.as_deref(), side: origin.task.is_some() };
        let correction = self.took_correction(&view.id);
        // The agent that took the work this phrase began thought the answer that handed it over (§1).
        let agent = work
            .as_ref()
            .filter(|work| began(work))
            .and_then(|work| work.system.as_deref())
            .and_then(|system| self.talk.agent_at_home(system));
        let thought = thought_of(view, agent.as_ref().map(|agent| (agent.title.as_str(), agent.kind)));
        // A separate task asked for from inside another one stands in the chat as any task does: the words that began it,
        // and its row under our answer.
        let apart =
            work.as_ref().filter(|work| began(work) && origin.task.as_ref().is_some_and(|inside| *inside != work.task));
        if let Some(work) = apart {
            let said = view.answer.as_deref().unwrap_or_default();
            self.task_given(&origin.clone().in_task(None), work, &text, files.clone(), said);
        }
        let who = origin.who.as_deref();
        let ended = started + view.ms.unwrap_or(0).max(1);
        let called_in = view.origin.as_ref().and_then(|origin| origin.thread.as_deref());
        let shows = self.took_shows(&view.id, (&view.device, called_in), who, started, ended);
        let shows_things = !shows.things.is_empty();
        let answer = Answer { card, correction: correction.as_deref(), thought, shows };
        let phrase = Phrase { text, files, marks: marked.map(|(set, _)| set.to_string()) };
        let wrote = self.request_lines(view, at, phrase, channel.clone(), answer);
        // Nobody took its marks: the answer is all that comes of them.
        if let Some((set, marks)) = marked.filter(|_| work.is_none()) {
            marks.answered_here(set, view.answer.as_deref().unwrap_or_default());
        }
        let corrected = correction.is_some_and(|words| self.correction_line(view, at, &channel, &words));
        let shown = self.view_lines(view, at, &channel, u64::from(corrected));
        if wrote || corrected || shown {
            self.changed(&thread.id);
            self.task_heard(at);
        }
        // An answer with a window or a picture: the pill gives it «Открыть», to the place its line stands in.
        if shown || shows_things {
            let place = if thread.kind == ThreadKind::Project { thread.id.clone() } else { "chat".to_string() };
            self.events.emit(GatewayEvent::TalkView { request: view.id.clone(), place });
        }
    }

    /// The face's sentence that took back a claim of the answer (stage 6 of docs/plans/agent-first-decisions.md): a
    /// line right under the answer, marked as a correction. While the words are not kept, none.
    fn correction_line(&self, view: &RequestView, at: Where<'_>, channel: &str, words: &str) -> bool {
        let words = cut(words);
        if !self.words_kept() || words.is_empty() {
            return false;
        }
        let ended = ms_of(&view.started_at) + view.ms.unwrap_or(0).max(1);
        self.keep(NewMessage {
            at: ended + 1,
            who: Some(Who::Character),
            text: words,
            card: Some(json!({ "kind": CORRECTION })),
            channel: Some(channel.to_string()),
            device: Some(view.device.clone()),
            ..at.line()
        })
    }

    /// The windows of a request's calls (docs/plans/mcp-apps.md, stage 2): a line each under its answer, in order,
    /// after `before` lines that stand there first. While the words are not kept, a line keeps the window without the
    /// tool's text.
    fn view_lines(&self, view: &RequestView, place: Where<'_>, channel: &str, before: u64) -> bool {
        let started = ms_of(&view.started_at);
        let ended = started + view.ms.unwrap_or(0).max(1);
        let kept = self.words_kept();
        let mut wrote = false;
        for (at, mut card) in self.took_views(view, started, ended).into_iter().enumerate() {
            if !kept {
                card["text"] = json!("");
            }
            wrote |= self.keep(NewMessage {
                at: ended + 1 + before + at as u64,
                who: Some(Who::Character),
                text: String::new(),
                card: Some(card),
                channel: Some(channel.to_string()),
                device: Some(view.device.clone()),
                ..place.line()
            });
        }
        wrote
    }

    /// A request's phrase and answer in a thread, once; whether a line is new. While the words are not kept, only
    /// the card stays.
    fn request_lines(
        &self,
        view: &RequestView,
        place: Where<'_>,
        phrase: Phrase,
        channel: String,
        answer: Answer<'_>,
    ) -> bool {
        let Phrase { text, files, marks } = phrase;
        let Answer { card, correction, thought, shows } = answer;
        // While the words are not kept, a line of files keeps its card: the files are the person's, in their folder.
        let with_files = files.is_some();
        let kept = self.words_kept();
        let started = ms_of(&view.started_at);
        let ended = started + view.ms.unwrap_or(0).max(1);
        let said_by = view.origin.as_ref().and_then(|origin| origin.who.clone());
        // «Ответить быстро» sent the phrase again: its line stands in the chat already (agent-first, decision 9).
        let again = !with_files && self.talk.said_again(&text, &view.id);
        // Marks are words: they stand with the line while the words are kept, and are held in memory else.
        let marks = marks.filter(|_| kept).and_then(|set| Some((self.talk.marks()?.for_line(&set)?, set)));
        let wrote_phrase = (kept || with_files)
            && !again
            && self.keep(NewMessage {
                at: started + heard_ms(view),
                who: Some(Who::Person),
                text: if kept { text } else { String::new() },
                card: files,
                channel: Some(channel.clone()),
                device: Some(view.device.clone()),
                said_by,
                request: Some(view.id.clone()),
                meta: said_meta(view),
                about: view.origin.as_ref().and_then(about_of),
                marks: marks.as_ref().map(|(marks, _)| marks.clone()),
                ..place.line()
            });
        if let Some((written, set)) = marks.filter(|_| wrote_phrase) {
            if let Some(marks) = self.talk.marks() {
                marks.placed(&set, &written);
            }
        }
        // A correction said after the answer has its own line under it.
        let answer = view
            .answer
            .as_deref()
            .map(|answer| cut(&without_correction(answer, correction)))
            .filter(|answer| !answer.is_empty() && kept)
            .unwrap_or_default();
        let answer = if cut_off(view) && !answer.is_empty() {
            cut(&crate::tr!(works::answer_cut_off, answer = answer))
        } else {
            answer
        };
        // What the voice said of it, apart from the text the chat shows (dialog/voice_part.rs): in the line's meta, so
        // the chat's view gives it as `voice` beside `text`.
        let voice =
            view.voice.as_deref().map(str::trim).filter(|voice| !voice.is_empty() && kept && !answer.is_empty());
        let meta = match (thought, voice) {
            (Some(Value::Object(mut meta)), Some(voice)) => {
                meta.insert("voice".into(), json!(voice));
                Some(Value::Object(meta))
            }
            (None, Some(voice)) => Some(json!({ "voice": voice })),
            (thought, _) => thought,
        };
        let things = self.kept_shown(place.thread, place.task, &shows.things);
        // A button for what was not shown needs its answer above it.
        let unshown = shows.unshown.filter(|_| !answer.is_empty());
        let has_things = !things.is_empty();
        let off = shows.off.filter(|_| !answer.is_empty());
        let meta = super::shown::with_off(super::shown::with_shown(meta, things, unshown), off);
        let wrote_answer = (!answer.is_empty() || card.is_some() || has_things)
            && self.keep(NewMessage {
                at: ended,
                who: Some(Who::Character),
                text: answer,
                card,
                channel: Some(channel),
                device: Some(view.device.clone()),
                request: Some(view.id.clone()),
                meta,
                ..place.line()
            });
        wrote_phrase || wrote_answer
    }

    /// The last week of the journal, once, when the chat is new: the talk does not start empty after the update. A
    /// station's phrase goes to the home's shared chat. The panel's goes to its person's general chat when the home
    /// has one person; with several, the journal does not say whose it was, and it stays out. Words only while the
    /// memory keeps them; no cards: the works of then are not known by the phrase.
    pub fn import_journal(&self, views: &[RequestView], now: u64) -> usize {
        let empty = self
            .db
            .with(|c| c.query_row("SELECT count(*) FROM talk_messages", [], |row| row.get::<_, i64>(0)))
            .map(|count| count == 0)
            .unwrap_or(false);
        if !empty || !self.words_kept() {
            return 0;
        }
        let only = self
            .db
            .with(|c| {
                use rusqlite::OptionalExtension;
                let people: i64 = c.query_row("SELECT count(*) FROM users", [], |row| row.get(0))?;
                if people != 1 {
                    return Ok(None);
                }
                c.query_row("SELECT id FROM users LIMIT 1", [], |row| row.get::<_, String>(0)).optional()
            })
            .ok()
            .flatten();
        let since = now.saturating_sub(KEEP_WORDS_MS);
        let mut written = 0;
        let mut threads_written: Vec<String> = Vec::new();
        let mut views: Vec<&RequestView> = views.iter().filter(|view| ms_of(&view.started_at) >= since).collect();
        views.sort_by_key(|view| ms_of(&view.started_at));
        for view in views {
            if !worth_a_line(view) || view.status == RequestStatus::Active {
                continue;
            }
            let Some(text) = view.text.as_deref().map(cut).filter(|text| !text.is_empty()) else { continue };
            let origin = view.origin.clone().unwrap_or_else(|| Origin::station(&view.device, true));
            let thread = if view.device == COMPUTER {
                match &only {
                    Some(person) => threads::main_of(&self.db, person, now).ok(),
                    None => None,
                }
            } else {
                self.household().ok()
            };
            let Some(thread) = thread else { continue };
            let shows = super::shown::Shows::default();
            let answer = Answer { card: None, correction: None, thought: thought_of(view, None), shows };
            let place = Where { thread: &thread, task: None, side: false };
            if self.request_lines(
                view,
                place,
                Phrase { text, files: None, marks: None },
                channel_of(&origin).to_string(),
                answer,
            ) {
                written += 1;
                if !threads_written.contains(&thread.id) {
                    threads_written.push(thread.id.clone());
                }
            }
        }
        for thread in threads_written {
            self.changed(&thread);
        }
        written
    }

    /// A work changed: a question it asks or its end goes into its chat as a line with its card. Its end is what the
    /// files of a task that became a project meanwhile waited for.
    fn on_work(&self, id: &str, change: &str) {
        // Before its end's line: that line draws the chat again, and the path stands ended there.
        if let Some(work) = self.talk.works().get(id).filter(|work| work.ended() && self.words_kept()) {
            super::path::keep(&self.talk, &self.db, &work, |line| self.frame_for(&work.id, line));
        }
        self.line_of_work(id, change);
        if line_of_change(change) {
            if let Some(work) = self.talk.works().get(id).filter(Work::ended) {
                if let Some(results) = self.talk.results() {
                    results.run_over(&work);
                }
                self.talk.marks_over(&work);
                self.talk.left_by(&work);
                self.files_follow(&work.task, None);
            }
        }
    }

    fn line_of_work(&self, id: &str, change: &str) {
        if change == "started" {
            if let Some(work) = self.talk.works().get(id) {
                self.comes_to_folder(&work, work.started_at);
            }
            self.alone_for_a_while(id);
            return;
        }
        // The marks of the person's words said into it follow its plan (docs/plans/continuous-talk-b9.md, step 5):
        // their threads are drawn anew.
        if change == "plan" {
            self.marks_changed(id);
            return;
        }
        if !line_of_change(change) {
            return;
        }
        let Some(work) = self.talk.works().get(id) else { return };
        // The folders as it found them, taken at any end, so a work that ends no matter how keeps nothing here.
        let looks = work.ended().then(|| locked(&self.looks).remove(id)).flatten().unwrap_or_default();
        self.claimed(id);
        // Given back by «Ответить быстро»: no stop line — the face's answer follows, and the work's card above says it
        // was a quick answer (the hand check of 11.12, finding 15).
        if work.result.as_ref().is_some_and(|result| result.end == Some(super::works::End::Handback)) {
            return;
        }
        // A work begun outside DuoWave, in its system by hand, is quiet unless watched (work-systems D1). An agent's own
        // timer's work is its news: only the outbox writes its line, when the agent may speak (hand check 05.12).
        if work.quiet() || super::ready::agent_source(&work).is_some() {
            return;
        }
        let Some(thread) = self.thread_of(&work.origin) else { return };
        let place = Where::of(&work, &thread);
        let of_marks = || self.talk.marks_line(&work).filter(|_| work.state == WorkState::Done);
        // Its question stands right above, in a line of its own: the line of its end does not ask it again.
        let asked = || change != "asks" && work.ended_asking() && self.unanswered_line(id, &thread.id).is_some();
        let text = match self.words_kept() {
            true => of_marks().unwrap_or_else(|| line_of(&work, change, asked())),
            false => String::new(),
        };
        // A question with a sheet before the action (docs/plans/landing-chat-tasks.md §6): the work's row says «Ждёт
        // вас» with no buttons of its own, and the sheet stands under it as a line of its own.
        let sheet = (change == "asks")
            .then(|| work.question.as_ref().and_then(|question| super::sheet::line_card(&work, question)))
            .flatten();
        let mut card = work_card(&work);
        if let Some(sheet) = &sheet {
            // Of two questions asked at once the record holds the later one already when the first is told of: its lines
            // are written once, or a copy of its sheet would wait for good.
            let written = sheet["ask"].as_str().and_then(|ask| self.sheet_line(id, ask)).and_then(|line| line.card);
            if written.is_some_and(|card| card["state"] == super::sheet::state::WAITING) {
                return;
            }
            card["sheet"] = json!(true);
        }
        let at = now_ms();
        // A question's line is marked as one: asked again in other words before anybody answered, the new words take
        // its place instead of a line more (the hand check of 11.12, finding 24).
        let asks = change == "asks";
        if asks {
            card["asks"] = json!(true);
        }
        let unanswered = if asks { self.unanswered_line(&work.id, &thread.id) } else { None };
        let mut wrote = match unanswered {
            Some(line) => threads::set_line(&self.db, line, &text, &card, at).unwrap_or(false),
            None => self.keep(NewMessage { at, who: Some(Who::Character), text, card: Some(card), ..place.line() }),
        };
        // At the work's end, the files it made each get a sheet «Открыть» (§8).
        let files =
            if matches!(change, "ready" | "done" | "unfinished") { self.file_sheets(&work, looks) } else { Vec::new() };
        for (n, sheet) in sheet.into_iter().chain(files).enumerate() {
            wrote |= self.keep(NewMessage {
                at: at + 1 + n as u64,
                who: Some(Who::Character),
                text: String::new(),
                card: Some(sheet),
                ..place.line()
            });
        }
        if wrote {
            self.changed(&thread.id);
        }
    }

    /// The line of a work's question in this chat that nobody answered yet: the work's newest line is its question's,
    /// and the record has no answer of the work since (`work.answer` on the course: a reply, a tap, words added). None —
    /// the question was answered, or another line of the work came after it.
    fn unanswered_line(&self, work: &str, thread: &str) -> Option<i64> {
        let lines = threads::work_lines(&self.db, work).ok()?;
        let last = lines.into_iter().rev().find(|line| line.thread == thread)?;
        let asks = last.card.as_ref().and_then(|card| card.get("asks")).and_then(Value::as_bool) == Some(true);
        if !asks {
            return None;
        }
        let filter = crate::course::Filter {
            work: Some(work.to_string()),
            kinds: vec![crate::course::kinds::WORK_ANSWER.to_string()],
            since: Some(last.at),
            limit: 1,
            ..crate::course::Filter::default()
        };
        let answered = crate::course::read(&self.db, &filter).map(|events| !events.is_empty()).unwrap_or(true);
        (!answered).then_some(last.id)
    }

    /// The newest line of this question's sheet.
    fn sheet_line(&self, work: &str, ask: &str) -> Option<threads::Message> {
        let lines = threads::sheet_lines(&self.db, work).unwrap_or_default();
        lines.into_iter().rev().find(|line| line.card.as_ref().is_some_and(|card| card["ask"] == ask))
    }

    /// A sheet's question ended (docs/plans/landing-chat-tasks.md §7): its line takes the state and the outcome's first
    /// word, the hub's. Whether a line changed.
    pub fn sheet_ended(&self, work: &str, ask: &str, word: super::sheet::Word, error: Option<&str>) -> bool {
        let Some(line) = self.sheet_line(work, ask) else { return false };
        let Some(mut card) = line.card else { return false };
        card["state"] = json!(word.state());
        card["outcome"] = super::sheet::outcome(word, error);
        let changed = threads::set_card(&self.db, line.id, &card).unwrap_or(false);
        if changed {
            self.changed(&line.thread);
        }
        changed
    }

    /// A work is at its project's folder from now on, or at its task's own in `Agent`: it began there, or was put into the
    /// project on its way
    /// (`TalkLayer::move_task`: the agent's `project_start`, «Сделать проектом», «Перенести»), before its agent is told
    /// where to write. What the folder holds is kept, to tell at the work's end what it made there (decision 10 of
    /// docs/plans/projects-board.md). The first time counts: one going on after a pause keeps it.
    pub(super) fn comes_to_folder(&self, work: &Work, since: u64) {
        let Some(files) = self.files() else { return };
        let Some((project, place)) = self.writes_to(work) else { return };
        let looked = |looks: &[Look]| looks.iter().any(|look| look.place == place);
        if locked(&self.looks).get(&work.id).is_some_and(|looks| looked(looks)) {
            return;
        }
        if let Some(results) = self.talk.results() {
            results.run_comes(work, &place);
        }
        let held = files.snapshot(&place);
        let mut all = locked(&self.looks);
        let looks = all.entry(work.id.clone()).or_default();
        if !looked(looks) {
            looks.push(Look { project, place, since, held });
        }
    }

    /// The folder a work writes to, and the project it is of: its project's, else its task's own, which only an agent we
    /// gave it to is told of.
    fn writes_to(&self, work: &Work) -> Option<(Option<String>, super::attach::Place)> {
        use super::attach::Place;
        if let Some(project) = self.project_of(work) {
            return Some((Some(project.id.clone()), Place::Project(project.folder_name()?)));
        }
        let told = work.kind == super::works::SYSTEM && !work.outside;
        told.then(|| self.talk.own_folder_of(work)).flatten().map(|own| (None, Place::Task(own)))
    }

    /// Files came to a folder that no run at it made: each finds them as if they had been there when it came.
    pub(super) fn found_there(&self, place: &super::attach::Place, files: &[(String, super::attach::Stamp)]) {
        for look in locked(&self.looks).values_mut().flatten().filter(|look| look.place == *place) {
            if let Some(held) = &mut look.held {
                held.files.extend(files.iter().cloned());
            }
        }
    }

    /// The project a work is in: the project's thread it began from.
    fn project_of(&self, work: &Work) -> Option<Thread> {
        let thread = work.origin.thread.as_deref()?;
        threads::thread(&self.db, thread).ok().flatten().filter(|thread| thread.kind == ThreadKind::Project)
    }

    /// The files a work left, by address and name: what is new in its own folder, where DuoWave keeps what it gave
    /// before it had a project, and in each folder it came to, its task's own or a project's, what is new or changed
    /// since (decision 10 of docs/plans/projects-board.md). The runs of a task go one at a time, so in its own folder
    /// that is this run's. While another work of a project ran beside it nobody can say whose a file there
    /// is: then only what its agent named in its card.
    fn files_left(
        &self,
        files: &dyn super::attach::TalkFiles,
        work: &Work,
        mut looks: Vec<Look>,
    ) -> Vec<(String, String)> {
        // Under way since before a restart: how it found its folder is not known. A task that became a project wrote to
        // its own until now.
        let own = self.files_wait_in(&work.task).map(|own| (None, super::attach::Place::Task(own)));
        for (project, place) in self.writes_to(work).into_iter().chain(own) {
            if looks.iter().all(|look| look.place != place) {
                looks.push(Look { project, place, since: work.started_at, held: None });
            }
        }
        let to = work.ended_at.unwrap_or_else(now_ms);
        let others = self.talk.works().all(None, None);
        let alone = |look: &Look| {
            let Some(project) = look.project.as_deref() else { return true };
            !others.iter().any(|other| {
                other.id != work.id
                    && other.origin.thread.as_deref() == Some(project)
                    && ran_between(other, look.since, to)
            })
        };
        let mut left = files.made_in(&work.id, None);
        for look in looks.into_iter().filter(alone) {
            let output = super::attach::Output { place: look.place, from: look.since, to, before: look.held };
            left.extend(files.made_in(&work.id, Some(&output)));
        }
        left
    }

    /// The sheets of the files a work made, not shown yet (docs/plans/landing-chat-tasks.md §8): the files it left,
    /// which become its things too, and the files it named without showing them. A file the work's card or a result at
    /// its end shows stands there, with the same «Открыть» and «Сохранить в Документы»: one file, one place in the chat
    /// (the hand check of 11.12, finding 23). What only served a result, and the agent did not name, stays in the folder
    /// (the hand check of 24.12). At most three, the newest.
    fn file_sheets(&self, work: &Work, looks: Vec<Look>) -> Vec<Value> {
        use super::works::{made, Made};
        let Some(files) = self.files() else { return Vec::new() };
        let named: Vec<String> = work.made.iter().map(|thing| thing.id.clone()).collect();
        let work = self.left_by(&*files, work.clone(), looks);
        let mut shown: Vec<String> = threads::sheet_lines(&self.db, &work.id)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|line| line.card?.pointer("/sheet/file/path")?.as_str().map(str::to_string))
            .collect();
        shown.extend(work.card.as_ref().map(super::works::WorkCard::files).unwrap_or_default());
        if let Some(results) = self.talk.results() {
            results.ended(&work);
            shown.extend(results.files_shown(&work));
            let left = work.made.iter().map(|thing| &thing.id).filter(|id| !named.contains(id));
            shown.extend(left.filter(|id| results.only_served(&work, id)).cloned());
        }
        let mut things: Vec<&Made> =
            work.made.iter().filter(|thing| thing.kind == made::FILE && !shown.contains(&thing.id)).collect();
        things.sort_by_key(|thing| std::cmp::Reverse(thing.at));
        things
            .into_iter()
            .take(3)
            .filter_map(|thing| files.glance(&thing.id).map(|glance| super::sheet::file_line(&work, thing, &glance)))
            .collect()
    }

    /// The files a work left become its things. The work with them.
    fn left_by(&self, files: &dyn super::attach::TalkFiles, mut work: Work, looks: Vec<Look>) -> Work {
        use super::works::{made, Made};
        for (address, name) in self.files_left(files, &work, looks) {
            if work.made.iter().any(|thing| thing.id == address) {
                continue;
            }
            let thing = Made { kind: made::FILE.into(), id: address, title: name, at: now_ms() };
            if let Some(changed) = self.talk.made(&work.id, thing) {
                work = changed;
            }
        }
        work
    }

    /// «Открыть» on a work's file sheet (§8): its newest waiting one says «Открыто». Whether one was there.
    pub fn opened(&self, work: &str) -> bool {
        let lines = threads::sheet_lines(&self.db, work).unwrap_or_default();
        let waiting = lines.iter().rev().find_map(|line| {
            let card = line.card.as_ref()?;
            let waits = card.get("state").and_then(Value::as_str) == Some(super::sheet::state::WAITING);
            (super::sheet::opens(card) && waits).then(|| card.get("ask")?.as_str().map(str::to_string)).flatten()
        });
        let Some(ask) = waiting else { return false };
        self.talk.sheet_ended(work, &ask, super::sheet::Word::Opened, None);
        true
    }

    /// «Сохранить в Документы» (§8): only a file one of the work's sheets names. The place the copy got.
    pub fn keep_file(&self, principal: &Principal, work: &str, file: &str, remote: bool) -> Result<String, ApiError> {
        let lines = threads::sheet_lines(&self.db, work).unwrap_or_default();
        let ask = lines.iter().rev().find_map(|line| {
            let card = line.card.as_ref()?;
            (card.pointer("/sheet/file/path").and_then(Value::as_str) == Some(file))
                .then(|| card.get("ask")?.as_str().map(str::to_string))
                .flatten()
        });
        let ask = ask.ok_or_else(|| ApiError::not_found(crate::tr!(works::work_has_no)))?;
        let files = self.files().ok_or_else(|| ApiError::conflict(crate::tr!(plugins::home_folder_is)))?;
        let saved = files.keep(principal, file, remote)?;
        self.talk.sheet_ended(work, &ask, super::sheet::Word::Saved, None);
        // The sheet says what a card's file says: «Сохранено в «Документы» как «…»», by the copy's own name.
        let name = saved.rsplit('/').next().unwrap_or(&saved);
        self.sheet_outcome_text(work, &ask, &super::sheet::saved_as(name));
        Ok(saved)
    }

    /// A sheet's outcome said in its own words (a file saved under its copy's name). Whether a line changed.
    fn sheet_outcome_text(&self, work: &str, ask: &str, text: &str) -> bool {
        let lines = threads::sheet_lines(&self.db, work).unwrap_or_default();
        let found = lines
            .iter()
            .rev()
            .find(|line| line.card.as_ref().and_then(|card| card.get("ask")).and_then(Value::as_str) == Some(ask));
        let Some(line) = found else { return false };
        let Some(mut card) = line.card.clone().filter(|card| card.get("outcome").is_some_and(Value::is_object)) else {
            return false;
        };
        card["outcome"]["text"] = Value::String(text.to_string());
        let changed = threads::set_card(&self.db, line.id, &card).unwrap_or(false);
        if changed {
            self.changed(&line.thread);
        }
        changed
    }

    /// The agent's tail of an outcome («ряд 7, места 8 и 9», §7): on the work's last answered sheet.
    pub fn sheet_tail(&self, work: &str, tail: &str) -> bool {
        let tail: String = tail.trim().chars().take(super::sheet::TAIL_MAX).collect();
        if tail.is_empty() {
            return false;
        }
        let lines = threads::sheet_lines(&self.db, work).unwrap_or_default();
        let Some(line) = lines
            .iter()
            .rev()
            .find(|line| line.card.as_ref().is_some_and(|card| card.get("outcome").is_some_and(Value::is_object)))
        else {
            return false;
        };
        let Some(mut card) = line.card.clone() else { return false };
        card["outcome"]["tail"] = Value::String(tail);
        let changed = threads::set_card(&self.db, line.id, &card).unwrap_or(false);
        if changed {
            self.changed(&line.thread);
        }
        changed
    }

    /// A person's reply from an agent's card (docs/plans/own-agent/result-cards.md, «Taps and replies»), as a request
    /// is written: their line with the tapped words («Сеансы · «Тихий берег»») in the card's chat, and the answer's
    /// line, which carries the card of the work the reply began (`next`): the new work stands at the bottom at once.
    pub fn card_reply(&self, origin: &Origin, work: &Work, text: &str, answer: &str, next: Option<&Work>) {
        let Some(thread) = self.thread_of(&work.origin) else { return };
        let at = now_ms();
        // Answered inside the task, the words stay there; at its card in the chat they stand in both.
        let place = Where { thread: &thread, task: Some(&work.task), side: origin.task.is_some() };
        let said = self.said_line(origin, place, at, text, None);
        let answered = self.answer_line(origin, place, at + 1, answer, next);
        if said || answered {
            self.changed(&thread.id);
            self.task_heard(place);
        }
    }

    /// An answer pressed on a question a work asks: the person's own words in the task's talk, as if they had typed them.
    /// The chat keeps the task's row alone, wherever the button stood (docs/plans/task-threads.md, section 3).
    pub(super) fn pressed_line(&self, origin: &Origin, work: &Work, words: &str) {
        let Some(thread) = self.thread_of(&work.origin) else { return };
        let place = Where { thread: &thread, task: Some(&work.task), side: true };
        if self.said_line(origin, place, now_ms(), words, None) {
            self.changed(&thread.id);
            self.talk.reread(&work.task);
        }
    }

    /// A task given where no request carries it to its chat, on the page «Задачи» or from inside another task: its words
    /// stand in its chat as said there, with the card of their files, and under them our answer with the task's row.
    pub(super) fn task_given(&self, origin: &Origin, work: &Work, text: &str, files: Option<Value>, answer: &str) {
        let Some(thread) = self.thread_of(&work.origin) else { return };
        let at = now_ms();
        let place = Where { thread: &thread, task: Some(&work.task), side: false };
        let said = self.said_line(origin, place, at, text, files);
        let answered = self.answer_line(origin, place, at + 1, answer, Some(work));
        if said || answered {
            self.changed(&thread.id);
        }
    }

    /// A person's words that no request carries: a tap, a phrase typed on a task's page or in the list of tasks. While
    /// the words are not kept, a line of files keeps its card.
    fn said_line(&self, origin: &Origin, place: Where<'_>, at: u64, text: &str, files: Option<Value>) -> bool {
        let kept = self.words_kept();
        (kept || files.is_some())
            && self.keep(NewMessage {
                at,
                who: Some(Who::Person),
                text: if kept { cut(text) } else { String::new() },
                card: files,
                channel: Some(channel_of(origin).to_string()),
                device: Some(origin.device.clone()),
                // The household's voice is anyone in the room, not a name: the line shows only where it was said.
                said_by: origin.who.clone().filter(|_| !origin.household),
                about: about_of(origin),
                ..place.line()
            })
    }

    /// The answer to words that stand in the talk already and went to an agent («Передать агенту» under a quick answer,
    /// «Сделать задачей»): a line of its own, with the card of the run they began.
    pub fn given_line(&self, origin: &Origin, work: &Work, answer: &str, next: Option<&Work>) {
        let Some(thread) = self.thread_of(&work.origin) else { return };
        let place = Where { thread: &thread, task: Some(&work.task), side: origin.task.is_some() };
        if self.answer_line(origin, place, now_ms(), answer, next) {
            self.changed(&thread.id);
        }
    }

    /// Our line in answer to a tap, with the card of the run it began; whether it was written.
    fn answer_line(&self, origin: &Origin, place: Where<'_>, at: u64, answer: &str, next: Option<&Work>) -> bool {
        if let Some(next) = next {
            self.claimed(&next.id);
        }
        let card = next.map(work_card);
        let answer = if self.words_kept() { cut(answer) } else { String::new() };
        (!answer.is_empty() || card.is_some())
            && self.keep(NewMessage {
                at,
                who: Some(Who::Character),
                text: answer,
                card,
                channel: Some(channel_of(origin).to_string()),
                device: Some(origin.device.clone()),
                ..place.line()
            })
    }

    /// The person's phrase of a line of a task's talk: the line itself, else the one it answers. None: no such line
    /// there, or its words were not kept.
    pub fn phrase_of(&self, task: &str, line: i64) -> Option<Message> {
        let named = threads::line(&self.db, line).ok()?.filter(|named| named.task.as_deref() == Some(task))?;
        let asked = match named.who {
            Who::Person => named,
            // The phrase and its answer share a request; a line with none answers the last phrase before it.
            _ => threads::messages_of_task(&self.db, task, Some(line), 40)
                .ok()?
                .into_iter()
                .filter(|one| one.who == Who::Person)
                .max_by_key(|one| (one.request.is_some() && one.request == named.request, one.at, one.id))?,
        };
        Some(asked).filter(|asked| !asked.text.trim().is_empty())
    }

    /// The person's phrase behind a line of any chat they see: the line itself, else the one whose answer it is (they
    /// share a request). None: no such line, one that answers nobody, or its words were not kept.
    pub fn phrase_behind(&self, principal: &Principal, line: i64) -> Option<Message> {
        let named = threads::line(&self.db, line).ok()??;
        self.known(Some(&named.thread)).filter(|thread| self.sees(principal, thread))?;
        let asked = match named.who {
            Who::Person => named,
            _ => threads::asked_by(&self.db, named.request.as_deref()?).ok()??,
        };
        Some(asked).filter(|asked| !asked.text.trim().is_empty())
    }

    /// A phrase said before begins a task: it and the quick answer it got are the task's first lines. One that is another
    /// task's already stays there.
    pub(super) fn begins(&self, asked: &Message, work: &Work) {
        let given = match asked.request.as_deref() {
            Some(request) => threads::give_to_task(&self.db, request, &work.task),
            None => threads::give_line_to_task(&self.db, asked.id, &work.task),
        };
        if let Err(error) = given {
            tracing::warn!(target: "chat", "the phrase of task {} is not marked: {error}", work.task);
        }
    }

    /// Words said in the chat went to a task: its short memory reads its lines again before it answers.
    fn task_heard(&self, place: Where<'_>) {
        if let (Some(task), false) = (place.task, place.side) {
            self.talk.reread(task);
        }
    }

    /// A work begun: if no request carries it in a while (begun from a button, by a regular task), it gets a line.
    fn alone_for_a_while(&self, id: &str) {
        locked(&self.alone).insert(id.to_string(), now_ms());
        let (me, id) = (self.me.clone(), id.to_string());
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        tokio::spawn(async move {
            tokio::time::sleep(ALONE_AFTER).await;
            let Some(chat) = me.upgrade() else { return };
            if locked(&chat.alone).remove(&id).is_none() {
                return;
            }
            let Some(work) = chat.talk.works().get(&id) else { return };
            if work.quiet() || super::ready::agent_source(&work).is_some() {
                return;
            }
            if threads::work_lines(&chat.db, &id).map(|lines| !lines.is_empty()).unwrap_or(true) {
                return;
            }
            let Some(thread) = chat.thread_of(&work.origin) else { return };
            let text = if chat.words_kept() { work.title.clone() } else { String::new() };
            if chat.keep(NewMessage {
                at: work.started_at,
                who: Some(Who::Character),
                text,
                card: Some(work_card(&work)),
                ..Where::of(&work, &thread).line()
            }) {
                chat.changed(&thread.id);
            }
        });
    }

    fn claimed(&self, id: &str) {
        locked(&self.alone).remove(id);
    }

    /// Keeps a line; whether it is new.
    pub(super) fn keep(&self, line: NewMessage) -> bool {
        match threads::append(&self.db, line) {
            Ok(added) => added.is_some(),
            Err(error) => {
                tracing::warn!(target: "chat", "a line of the chat is not kept: {error}");
                false
            }
        }
    }

    /// Says on the bus that a chat changed: the panel reads it again.
    pub fn changed(&self, thread: &str) {
        self.events.emit(GatewayEvent::TalkChanged { thread: thread.to_string() });
    }

    /// This person looked at a task: its end is no news for them (docs/plans/task-threads.md, section 11).
    pub fn task_seen(&self, task: &str, who: &str) {
        match threads::see_task(&self.db, task, who, now_ms()) {
            Ok(_) => {
                if let Some(thread) = self.thread_of_task(task) {
                    self.changed(&thread.id);
                }
            }
            Err(error) => tracing::warn!(target: "chat", "a task looked at is not marked: {error}"),
        }
    }

    /// The threads where the person's words said into a work stand, told to draw their marks anew.
    pub(super) fn marks_changed(&self, work: &str) {
        let Some(work) = self.talk.works().get(work) else { return };
        let mut told: Vec<String> = Vec::new();
        for note in work.notes.iter().filter(|note| note.request.is_some()) {
            let Some(thread) = self.thread_of(&note.origin) else { continue };
            if !told.contains(&thread.id) {
                self.changed(&thread.id);
                told.push(thread.id);
            }
        }
    }

    /// The general chats' days older than 7 days fold into a line a day: the memory's summary of the day, or the
    /// titles of its works.
    pub fn fold_old_days(&self, now: u64, zone: Tz) {
        let before = now.saturating_sub(KEEP_WORDS_MS);
        let days = match threads::old_main_days(&self.db, before, |at| day_of(at, zone)) {
            Ok(days) => days,
            Err(error) => {
                tracing::warn!(target: "chat", "old days of the chat are not read: {error}");
                return;
            }
        };
        for (thread, day, lines) in days {
            let summary = self.day_summary(&day).unwrap_or_else(|| works_of_day(&lines, &self.talk));
            let at = lines.first().map(|line| line.at).unwrap_or(before);
            let ids: Vec<i64> = lines.iter().map(|line| line.id).collect();
            let line = NewMessage {
                thread: thread.clone(),
                at,
                who: Some(Who::System),
                text: summary,
                card: Some(json!({ "kind": "day", "day": day })),
                ..NewMessage::default()
            };
            if let Err(error) = threads::fold_day(&self.db, &thread, &ids, line) {
                tracing::warn!(target: "chat", "a day of the chat is not folded: {error}");
                continue;
            }
            self.changed(&thread);
        }
    }

    /// The memory's summary of the household's day, when the night wrote one.
    fn day_summary(&self, day: &str) -> Option<String> {
        self.db
            .with(|c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT text FROM memory_notes WHERE kind = 'day' AND character_id IS NULL AND day = ?1
                     ORDER BY updated_at DESC LIMIT 1",
                    [day],
                    |row| row.get::<_, String>(0),
                )
                .optional()
            })
            .ok()
            .flatten()
            .map(|text| cut(&text))
            .filter(|text| !text.is_empty())
    }
}

/// The titles of the works a day's lines carried: «Виджет «Погода у моря». Подарок маме.»
fn works_of_day(lines: &[Message], talk: &TalkLayer) -> String {
    let mut titles: Vec<String> = Vec::new();
    for line in lines {
        let Some(id) = line.card.as_ref().and_then(|card| card.get("work")).and_then(Value::as_str) else { continue };
        if let Some(work) = talk.works().get(id) {
            if !titles.contains(&work.title) {
                titles.push(work.title.clone());
            }
        }
    }
    if titles.is_empty() {
        return crate::tr!(works::talk_with_no);
    }
    titles.into_iter().map(|title| format!("{title}.")).collect::<Vec<_>>().join(" ")
}

/// How long a spoken phrase was listened to: its line stands where it was finished, not where the microphone opened. A
/// long silence before the words put it above lines typed meanwhile (the hand check of 25.12).
fn heard_ms(view: &RequestView) -> u64 {
    let listened = view.steps.iter().find(|step| step.phase == RequestPhase::Listen);
    let end = listened.map(|step| step.at + step.ms.unwrap_or(0)).unwrap_or(0);
    end.min(view.ms.unwrap_or(u64::MAX))
}

/// Whether a request of the journal is the character's talk: said or typed (not our own speech), not cancelled, not
/// Alice's answer, and not a Турбо's phrase thought on its hub (the hub writes it).
/// How a person's phrase came in (docs/plans/landing-chat-tasks.md, §1): `{via}`, `voice` or `text`, from the
/// request's origin. None when the journal does not say.
fn said_meta(view: &RequestView) -> Option<Value> {
    let via = view.origin.as_ref()?.via;
    Some(json!({ "via": via }))
}

/// Whether a skill's name is the id of a rule of the talk's own, as the journal has it (`talk::journal`): an act on a
/// work («pause»), «какую?», a taken offer. Nobody thought such an answer, and the id is no word for people.
pub fn names_a_rule(name: &str) -> bool {
    name.starts_with("talk:") || matches!(name, "offer" | "which") || crate::sense::Act::parse(name).is_some()
}

/// Who thought an answer, for the line under it (docs/plans/landing-chat-tasks.md, §1, decision 3B): `{by, kind,
/// name, place?}`. The agent that took the work the answer handed over, when there is one (`agent`: its name and where
/// it stands: `box`, `turbo`, `simple`, `linked`). Else the request's own steps: a model that spent tokens (its id), an
/// app that answered (its id, named when the line is drawn), the home's own skill (its name), Yandex. None: the
/// journal does not say, or a rule of the talk answered, and the line shows its time alone. The hub's words, never a
/// source's.
pub fn thought_of(view: &RequestView, agent: Option<(&str, &str)>) -> Option<Value> {
    if let Some((name, place)) = agent {
        return Some(json!({ "by": "agent", "kind": "agent", "name": name, "place": place }));
    }
    let thinking: Vec<_> = view.steps.iter().filter(|step| step.phase == RequestPhase::Think).collect();
    let model = view.tokens.as_ref().map(|tokens| tokens.model.trim().to_string()).filter(|model| !model.is_empty());
    let named = |by: Place, kind: &str, name: String| Some(json!({ "by": by, "kind": kind, "name": name }));
    if let Some(model) = model {
        // The step of that model says where it thought; a model with no step of its own is the cloud's.
        let by = thinking
            .iter()
            .rev()
            .find(|step| step.what.as_deref() == Some(model.as_str()))
            .or_else(|| thinking.iter().rev().find(|step| step.app.is_none()))
            .and_then(|step| step.by)
            .unwrap_or(Place::Cloud);
        return match by {
            Place::Yandex => named(by, "model", "yandex".into()),
            Place::Agent => named(by, "agent", model),
            _ => named(by, "model", model),
        };
    }
    let last = thinking.iter().rev().find(|step| step.by.is_some())?;
    let by = last.by?;
    if let Some(app) = view.steps.iter().rev().find_map(|step| step.app.clone()) {
        return named(Place::Own, "app", app);
    }
    let what = last.what.clone().map(|what| what.trim().to_string()).filter(|what| !what.is_empty());
    match by {
        Place::Yandex => named(by, "model", "yandex".into()),
        Place::Own => named(by, "skill", what.filter(|what| !names_a_rule(what))?),
        Place::Cloud => named(by, "model", what?),
        Place::Agent => named(by, "agent", what?),
    }
}

fn worth_a_line(view: &RequestView) -> bool {
    view.kind != RequestKind::Say
        && (view.status != RequestStatus::Cancelled || cut_off(view))
        && view.thought_in.is_none()
        && view.executor.as_deref() != Some("yandex")
}

/// A request cut on the way (the next phrase came, the answer was stopped) once its answer had begun: its phrase and
/// the answer so far are the talk's too, the answer marked as cut (the hand check of 09.12, finding 14: the smart
/// answer to «подумай…» cut by «Угу» was lost from the chat). Cut before any answer, it leaves no line.
fn cut_off(view: &RequestView) -> bool {
    view.status == RequestStatus::Cancelled && view.answer.as_deref().is_some_and(|answer| !answer.trim().is_empty())
}

/// The words of a work's change: its question, or its end. A finished work says its summary: the line of its end is
/// made to be said aloud («…: готово. {summary} Подробности в чате. Рассказать подробнее?»), and in the chat its card
/// is right under it (hand check 46). `asked`: its question stands in a line of its own right above, and is not said
/// again.
fn line_of(work: &Work, change: &str, asked: bool) -> String {
    if change == "asks" {
        if let Some(question) = &work.question {
            return cut(&question.text);
        }
    }
    // The title as a piece of the line: one full stop, not two (finding 53 of docs/plans/continuous-talk-b9-fixes.md).
    let titled = |line: String| super::pack::fill(&line, &[("title", &work.title)]);
    // An agent's answer with no card of its own is its words: the chat shows them whole, as any answer in a chat. The
    // summary is made to be said aloud — the first sentences — and the rest was only behind «Открыть работу» (the
    // re-check of 11.12, N41: the person read «Карточка уже не показывается…» and not the answer under it). A card
    // stands under the line with the content, so the line stays its summary. A connection's window is not one: it shows
    // what its server drew, not what the agent answered (docs/plans/chat-flow.md, section 3). The same of a run that
    // ended asking: with the person's answer it goes on and ends once more, and these words stay in the line it said
    // them in.
    let told = work.card.as_ref().is_some_and(|card| card.view.is_none());
    let whole = work.result.as_ref().and_then(|result| result.data.as_deref()).map(str::trim);
    let over = work.state == WorkState::Done || work.ended_asking();
    if let Some(whole) =
        whole.filter(|whole| change != "asks" && over && work.system.is_some() && !told && !whole.is_empty())
    {
        return cut(whole);
    }
    let summary = work.result.as_ref().and_then(|result| result.summary.as_deref()).map(str::trim);
    let summary = summary.filter(|summary| !summary.is_empty());
    match &work.result {
        _ if asked => cut(summary.unwrap_or(&crate::tr!(works::waiting_for_you))),
        _ if work.state == WorkState::Done => match summary {
            Some(summary) => cut(summary),
            None => titled(crate::tr!(works::done_title, title = "{title}")),
        },
        Some(result) if !result.line.trim().is_empty() && !work.let_go() => cut(&result.line),
        _ => match work.state {
            WorkState::Failed | WorkState::Interrupted => titled(crate::tr!(works::did_not_work, title = "{title}")),
            WorkState::Stopped => titled(crate::tr!(works::stopped_title, title = "{title}")),
            _ => titled(crate::tr!(works::done_title, title = "{title}")),
        },
    }
}

/// Who did it, as the event log names them.
pub fn who_did(principal: &Principal) -> String {
    use crate::course;
    match principal.kind {
        PrincipalKind::User => course::person(&principal.id),
        PrincipalKind::ApiKey => course::agent(&principal.id),
        _ => course::system(&principal.id),
    }
}

/// Whose general chat a principal's is: a person's own; the household's voice and anyone else — the home's shared.
pub fn owner_of(principal: &Principal) -> String {
    match principal.kind {
        PrincipalKind::User => principal.id.clone(),
        _ => HOUSEHOLD.to_string(),
    }
}

fn store_error(error: rusqlite::Error) -> ApiError {
    tracing::warn!(target: "chat", "the chat's store: {error}");
    ApiError::internal(crate::tr!(works::chat_did_not))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::user_principal;
    use crate::core::identity::Role;
    use crate::core::requests::RequestKind;
    use crate::talk::works::NewWork;
    use crate::talk::Activator;

    fn chat() -> Arc<Chat> {
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let talk = TalkLayer::new(Some(db.clone()), events.clone());
        Chat::new(db, events, talk, None)
    }

    fn person(id: &str) -> Principal {
        user_principal(id, "Аня", Role::Admin, None)
    }

    fn request(id: &str, device: &str, origin: Origin, text: &str, answer: &str) -> RequestView {
        RequestView {
            id: id.into(),
            device: device.into(),
            session: None,
            kind: RequestKind::Text,
            mode: "own".into(),
            status: RequestStatus::Answered,
            phase: None,
            started_at: "2026-11-29T08:12:00Z".into(),
            ms: Some(1500),
            text: Some(text.into()),
            partial: None,
            answer: Some(answer.into()),
            voice: None,
            private: false,
            capability: None,
            executor: Some("model".into()),
            steps: Vec::new(),
            error: None,
            parent: None,
            tokens: None,
            origin: Some(origin),
            thinking: None,
            thought_in: None,
            course: None,
        }
    }

    /// docs/plans/always-on.md, stage 8: a line the judge kept quiet is in the chat marked quiet, and keeps what the
    /// person answered on it, so that «Это надо было сказать» is not offered again.
    #[test]
    fn an_outbox_line_keeps_the_persons_reaction() {
        let chat = chat();
        let item = crate::outbox::Item::for_tests("o-1", "Цена 3190");
        assert!(chat.outbox_line(&item, true));
        assert!(chat.outbox_reacted("o-1", "should_have_said"));
        assert!(!chat.outbox_reacted("o-2", "heard"), "no line of it");
        let line = threads::outbox_lines(&chat.db, "o-1").unwrap().remove(0);
        let card = line.card.unwrap();
        assert_eq!((card["quiet"].as_bool(), card["reaction"].as_str()), (Some(true), Some("should_have_said")));
        assert_eq!(line.text, "Цена 3190");
    }

    /// docs/plans/chat-flow.md, section 2: a card made after a quick answer stands under it, once; its pictures' folder
    /// is known for as long as the card is in the chat.
    #[test]
    fn a_card_made_later_stands_once_under_its_answer() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let typed = Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone()));
        let mut asked = request("r-1", COMPUTER, typed, "Что в кино?", "1. Тихий берег\n2. Последний рейс");
        asked.started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        assert_eq!(chat.answer_carded("r-1"), None, "no answer yet");
        chat.on_request(&asked);
        assert_eq!(chat.answer_carded("r-1"), Some(false));
        let card = |folder: &str| {
            json!({ "kind": RESULT, "parts": { "items": [{ "title": "Тихий берег",
                "picture": { "address": format!("files/work/{folder}/a.jpg") } }] } })
        };
        assert!(chat.app_card_line("r-1", card("chat-0123456789ab")));
        assert_eq!(chat.answer_carded("r-1"), Some(true));
        assert!(!chat.app_card_line("r-1", card("chat-ffffffffffff")), "one card an answer");
        let folders: Vec<String> = chat.card_folders().unwrap().into_iter().collect();
        assert_eq!(folders, ["chat-0123456789ab"]);
        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        assert_eq!(lines.len(), 3, "the phrase, the answer, the card");
    }

    /// docs/plans/mcp-apps.md, stage 2: the window a call made while a request ran is a line of its own under the
    /// answer, in the same chat, with the tool's text for when the window is gone.
    #[test]
    fn a_calls_window_is_a_line_under_its_answer_with_the_tools_text() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let typed = Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone()));
        let mut asked = request("r-1", COMPUTER, typed.clone(), "Покажи график", "Вот график.");
        asked.started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let view = crate::dialog::dialog_service::ToolView {
            id: "v1".into(),
            server: "Charts".into(),
            tool: "Chart".into(),
            text: "chart done".into(),
        };
        let mut heard = chat.events.subscribe();
        chat.note_view(&typed, view_card(&view));
        chat.on_request(&asked);
        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        let said: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(said, ["Покажи график", "Вот график.", ""]);
        let mut viewed = Vec::new();
        while let Ok(event) = heard.try_recv() {
            if let GatewayEvent::TalkView { request, place } = event.as_ref() {
                viewed.push((request.clone(), place.clone()));
            }
        }
        assert_eq!(viewed, [("r-1".to_string(), "chat".to_string())], "the pill gives that answer «Открыть»");
        let card = lines[2].card.clone().unwrap();
        let wanted = json!({ "kind": "view", "view": "v1", "server": "Charts", "tool": "Chart", "text": "chart done" });
        assert_eq!(card, wanted);
        assert!(!chat.view_alive("v1"), "without the MCP service every view is gone: the line shows the text");
        chat.on_request(&asked);
        assert_eq!(chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap().len(), 3, "taken once");
    }

    fn thinking_step(by: Place, what: &str, app: Option<&str>) -> crate::core::requests::RequestStep {
        crate::core::requests::RequestStep {
            device: None,
            phase: RequestPhase::Think,
            at: 10,
            ms: Some(900),
            by: Some(by),
            what: Some(what.into()),
            app: app.map(str::to_string),
        }
    }

    fn spent(model: &str) -> crate::core::requests::RequestTokens {
        serde_json::from_value(json!({ "input": 10, "output": 5, "rounds": 1, "model": model })).unwrap()
    }

    /// docs/plans/landing-chat-tasks.md, §1: the line under an answer says who thought it, from the request's own steps
    /// and the work's agent, never from the source; a person's phrase keeps how it came in.
    #[test]
    fn a_line_keeps_how_a_phrase_came_and_who_thought_the_answer() {
        let mut asked = request("r-1", COMPUTER, Origin::computer(Activator::Text), "Что с биткоином?", "Вырос.");
        assert_eq!(thought_of(&asked, None), None, "the journal does not say: the time alone");
        asked.steps = vec![thinking_step(Place::Cloud, "claude-haiku-5-5", None)];
        asked.tokens = Some(spent("claude-haiku-5-5"));
        assert_eq!(
            thought_of(&asked, None),
            Some(json!({ "by": "cloud", "kind": "model", "name": "claude-haiku-5-5" }))
        );
        // A model that called an app's tool thought the answer, not the app.
        asked.steps.push(thinking_step(Place::Own, "Плагины", Some("currency")));
        assert_eq!(thought_of(&asked, None).unwrap()["kind"], "model");
        asked.steps = vec![thinking_step(Place::Own, "qwen3:8b", None)];
        asked.tokens = Some(spent("qwen3:8b"));
        assert_eq!(thought_of(&asked, None).unwrap()["by"], "own");
        // No model: the home's skill, or the app that answered.
        asked.tokens = None;
        asked.steps = vec![thinking_step(Place::Own, "Таймер", None)];
        assert_eq!(thought_of(&asked, None), Some(json!({ "by": "own", "kind": "skill", "name": "Таймер" })));
        asked.steps = vec![thinking_step(Place::Own, "Плагины", Some("currency"))];
        assert_eq!(thought_of(&asked, None), Some(json!({ "by": "own", "kind": "app", "name": "currency" })));
        // An act on a work, a question which one, a taken offer: a rule of the talk answered, and nobody thought.
        for rule in ["pause", "resume", "cancel", "status", "which", "offer", "talk:works"] {
            asked.steps = vec![thinking_step(Place::Own, rule, None)];
            assert_eq!(thought_of(&asked, None), None, "{rule}");
        }
        // The agent that took the work wins over the face's own model.
        assert_eq!(
            thought_of(&asked, Some(("Простой агент", "simple"))),
            Some(json!({ "by": "agent", "kind": "agent", "name": "Простой агент", "place": "simple" }))
        );

        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let spoken = Origin::computer(Activator::Button).of(&anna).in_thread(Some(mine.id.clone()));
        let mut said = request("r-2", COMPUTER, spoken, "Поставь таймер на чай", "Поставила.");
        said.started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        said.steps = vec![thinking_step(Place::Own, "Таймер", None)];
        chat.on_request(&said);
        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        assert_eq!(lines[0].meta, Some(json!({ "via": "voice" })));
        assert_eq!(lines[1].meta, Some(json!({ "by": "own", "kind": "skill", "name": "Таймер" })));
        assert_eq!(lines[1].request.as_deref(), Some("r-2"));
    }

    /// docs/plans/landing-chat-tasks.md §4.3: a skill's card stands under its answer as a `result` line; one card an
    /// answer, and a model's own `show_card` takes the place of a skill's or a server's.
    #[test]
    fn a_skills_card_stands_under_its_answer_and_a_models_own_card_wins() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let typed = Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone()));
        let mut asked = request("r-1", COMPUTER, typed.clone(), "Погода", "Плюс семь.");
        asked.started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        chat.note_skill_card(COMPUTER, None, json!({}));
        chat.note_skill_card(COMPUTER, None, json!({ "big": "+7°" }));
        chat.on_request(&asked);
        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        assert_eq!(lines.len(), 3, "an empty card is no line");
        assert_eq!(lines[2].card, Some(json!({ "kind": RESULT, "parts": { "big": "+7°" } })));

        let mut again = request("r-2", COMPUTER, typed.clone(), "Курс", "Вырос.");
        again.started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        chat.note_skill_card(COMPUTER, None, json!({ "big": "1" }));
        chat.note_view(&typed, json!({ "kind": RESULT, "parts": { "big": "2" }, "from": "Курсы" }));
        chat.note_view(&typed, json!({ "kind": RESULT, "parts": { "big": "3" } }));
        chat.on_request(&again);
        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        let mut shown: Vec<&str> =
            lines.iter().filter_map(|line| line.card.as_ref()?["parts"]["big"].as_str()).collect();
        shown.sort_unstable();
        assert_eq!(shown, ["+7°", "3"], "the second answer keeps the model's own card alone");
    }

    /// 26.12: a reminder's card of one project's chat stood under the answer another chat got at the same moment.
    #[test]
    fn a_card_stays_in_the_chat_it_was_called_in() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let typed = Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone()));
        let mut asked = request("r-1", COMPUTER, typed, "Номер заказа?", "4817.");
        asked.started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        chat.note_skill_card(COMPUTER, Some("t-other"), json!({ "big": "23:30" }));
        chat.on_request(&asked);
        assert_eq!(chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap().len(), 2);
    }

    /// Stage 6 of docs/plans/agent-first-decisions.md: the sentence that took back a claim of the answer is a line of
    /// its own right under it, marked as a correction, before the call's window; the answer's line keeps the answer.
    #[test]
    fn a_correction_is_a_marked_line_under_its_answer() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let typed = Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone()));
        let claimed = "Запускаю: агент подберёт три фильма.";
        let taken_back = "Нет, я ничего не запустила — скажите, и запущу.";
        let mut asked = request("r-1", COMPUTER, typed.clone(), "Подбери фильмы", &format!("{claimed} {taken_back}"));
        asked.started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let view = crate::dialog::dialog_service::ToolView {
            id: "v1".into(),
            server: "Films".into(),
            tool: "List".into(),
            text: "three films".into(),
        };
        chat.note_view(&typed, view_card(&view));
        chat.note_correction("r-1", taken_back);
        chat.on_request(&asked);
        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        let said: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(said, ["Подбери фильмы", claimed, taken_back, ""]);
        assert_eq!((lines[2].who, lines[2].card.clone()), (Who::Character, Some(json!({ "kind": CORRECTION }))));
        assert_eq!(lines[2].request, None, "the answer's line is the request's");
        assert_eq!(lines[3].card.as_ref().and_then(|card| card["kind"].as_str()), Some(VIEW));
        chat.on_request(&asked);
        assert_eq!(chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap().len(), 4, "taken once");
        // Words that are not the answer's end leave it as it is.
        assert_eq!(without_correction("Готово. Ещё что-то?", Some("Готово.")), "Готово. Ещё что-то?");
        assert_eq!(without_correction("Готово.", None), "Готово.");
    }

    #[test]
    fn a_phrase_and_its_answer_land_in_the_chat_it_was_said_in() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let typed = Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone()));
        chat.on_request(&request("r-1", COMPUTER, typed, "Разбери почту за выходные", "Разбираю."));
        chat.on_request(&request("r-1", COMPUTER, Origin::computer(Activator::Text), "дубль", "дубль"));
        let station = Origin::station("kitchen", true);
        chat.on_request(&request("r-2", "kitchen", station, "Ди, найди подарок маме", "Займусь."));

        let view = chat.view_of(&anna, &mine).unwrap();
        let lines = chat.lines(&view, None, 50).unwrap();
        let said: Vec<(&str, Option<&str>)> =
            lines.iter().map(|line| (line.text.as_str(), line.channel.as_deref())).collect();
        assert_eq!(
            said,
            [
                ("Разбери почту за выходные", Some("computer")),
                ("Ди, найди подарок маме", Some("speaker")),
                ("Разбираю.", Some("computer")),
                ("Займусь.", Some("speaker")),
            ],
            "one request writes once; the room's talk is in the person's chat too"
        );
        let home = chat.household().unwrap();
        assert!(lines.iter().any(|line| line.thread == home.id), "a station's phrase is the home's shared chat's");
    }

    /// The trial of 25.12: a task handed over a moment before its phrase's request was opened lost its row, and the
    /// phrase stood in the chat as one with no task. The phrase is known by its turn; another phrase's work is not its.
    #[test]
    fn a_task_handed_over_before_its_request_is_opened_is_still_its_phrases() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let said = |turn: &str| Origin {
            turn: Some(turn.into()),
            ..Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone()))
        };
        let work = chat.talk.works().create(NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: "Расходы на год".into(),
            brief: "посчитай расходы на год".into(),
            origin: said("t-1"),
            again: false,
        });
        chat.talk.touch(&said("t-1"), &work.id);
        let later = |id: &str, turn: &str, text: &str| {
            let mut asked = request(id, COMPUTER, said(turn), text, "Считаю расходы на год.");
            let opened = chrono::Utc::now() + chrono::Duration::milliseconds(50);
            asked.started_at = opened.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
            asked
        };
        chat.on_request(&later("r-1", "t-1", "Посчитай расходы на год"));
        chat.on_request(&later("r-2", "t-2", "Который час?"));
        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        let tasks: Vec<_> = lines.iter().map(|line| (line.card.is_some(), line.task.as_deref())).collect();
        let its = Some(work.task.as_str());
        assert_eq!(tasks, [(false, its), (false, None), (true, its), (false, None)], "{lines:?}");
    }

    /// The sheet before an action (docs/plans/landing-chat-tasks.md §6, §7): a question with a sheet writes the work's
    /// row, marked, and the sheet's own line under it; the work's rows do not count it. The hub's word, then the agent's
    /// tail, land on that line.
    /// The hand check of 11.12, finding 24: an agent's question asked again in other words for the same work wrote a
    /// line more each time. Unanswered, the new words take its line's place; once answered, the next question is a new
    /// line. In the chat and inside a task alike.
    #[test]
    fn a_question_asked_again_before_its_answer_takes_its_lines_place() {
        use crate::course::{self, kinds, Event, How};
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        for inside in [false, true] {
            let work = chat.talk.works().create(NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
                target: None,
                title: "Подбери ноутбук".into(),
                brief: "подбери ноутбук".into(),
                origin: Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone())),
                again: false,
            });
            let ask = |text: &str| {
                chat.talk.works().update(&work.id, |work| {
                    work.origin.task = inside.then(|| work.task.clone());
                    let kind = crate::talk::asked::Kind::Question;
                    work.question = Some(crate::talk::works::Question::new(text.into(), u64::MAX, kind));
                });
                chat.on_work(&work.id, "asks");
            };
            let texts = || -> Vec<(String, bool)> {
                let lines = threads::work_lines(&chat.db, &work.id).unwrap();
                lines.into_iter().map(|line| (line.text, line.side)).collect()
            };
            let (budget, system) = ("Сколько вы готовы потратить?", "Mac или Windows?");
            ask("Какой бюджет?");
            ask(budget);
            assert_eq!(texts(), [(budget.to_string(), inside)], "one question, one line");
            chat.db.course().write(
                Event::new(course::NONE, kinds::WORK_ANSWER, course::HOUSEHOLD, How::Said)
                    .work(work.id.clone())
                    .text("до 100"),
            );
            ask(system);
            let both = [(budget.to_string(), inside), (system.to_string(), inside)];
            assert_eq!(texts(), both, "answered: the next is a new line");
        }
    }

    #[test]
    fn a_sheet_stands_under_its_works_row_and_takes_the_hubs_word_and_the_agents_tail() {
        use super::super::sheet::Word;
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let work = chat.talk.works().create(NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: "Купи два билета".into(),
            brief: "купи два билета".into(),
            origin: Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone())),
            again: false,
        });
        let sheet = json!({ "ask": "q-1", "head": "ДиВи хочет оплатить два места", "yes": "allow", "facts": [],
            "total": { "label": "Два места", "sum": "24 $" } });
        let asked = chat
            .talk
            .works()
            .update(&work.id, |work| {
                let mut question =
                    crate::talk::works::Question::new("…".into(), u64::MAX, crate::talk::asked::Kind::Permission);
                question.dangerous = true;
                question.sheet = Some(sheet.clone());
                work.question = Some(question);
            })
            .unwrap();
        // Told of twice, as when another question came right before it.
        chat.on_work(&asked.id, "asks");
        chat.on_work(&asked.id, "asks");
        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        let cards: Vec<Value> = lines.iter().filter_map(|line| line.card.clone()).collect();
        assert_eq!(cards.len(), 2, "one question is two lines, however often it is told of: {cards:?}");
        assert_eq!((cards[0]["kind"].as_str(), cards[0]["sheet"].as_bool()), (Some("work"), Some(true)));
        assert_eq!(cards[1]["kind"], "sheet");
        assert_eq!((cards[1]["state"].as_str(), cards[1]["dangerous"].as_bool()), (Some("waiting"), Some(true)));
        assert_eq!(cards[1]["sheet"]["total"]["sum"], "24 $");
        assert_eq!(threads::work_lines(&chat.db, &work.id).unwrap().len(), 1, "the sheet is not the work's row");
        let last = threads::last_line(&chat.db, &mine.id).unwrap().map(|line| line.id);
        assert_eq!(last, Some(lines[0].id), "the chat's last words are not the sheet's, it has none");

        assert!(!chat.sheet_tail(&work.id, "ряд 7"), "no answered sheet yet");
        chat.talk.sheet_ended(&work.id, "q-1", Word::Done, None);
        chat.talk.sheet_tail(&work.id, "  ряд 7, места 8 и 9  ");
        let line = threads::sheet_lines(&chat.db, &work.id).unwrap().pop().unwrap();
        let card = line.card.unwrap();
        assert_eq!(card["state"], "yes");
        assert_eq!(card["outcome"], json!({ "word": "done", "text": "Сделано", "tail": "ряд 7, места 8 и 9" }));
        assert!(!chat.sheet_ended(&work.id, "q-9", Word::Declined, None), "another question's word goes nowhere");
        // Both in the one journal (rule 4): the hub's word as DuoWave's, the tail as the system's.
        crate::course::flush(&chat.db);
        let filter = crate::course::Filter { kinds: vec!["work.outcome".into()], ..Default::default() };
        let told: Vec<(String, Value)> = crate::course::read(&chat.db, &filter)
            .unwrap()
            .into_iter()
            .map(|stored| (stored.event.who, stored.event.data.unwrap_or_default()))
            .collect();
        assert_eq!(told.len(), 2, "{told:?}");
        assert_eq!(told[0].1, json!({ "ask": "q-1", "word": "done" }));
        assert_eq!(told[1].1, json!({ "tail": "ряд 7, места 8 и 9" }));
    }

    /// A home folder for the file sheets: one text file a work made, kept by name.
    struct Folder;

    impl super::super::attach::TalkFiles for Folder {
        fn hold(&self, _: &Principal, _: &str, _: &std::path::Path) -> Result<super::super::attach::Held, ApiError> {
            unimplemented!()
        }
        fn hold_paths(&self, _: &[std::path::PathBuf]) -> crate::talk::attach::HeldPaths {
            Default::default()
        }
        fn held(&self, _: &Principal, _: &[String]) -> Vec<super::super::attach::Held> {
            Vec::new()
        }
        fn forget(&self, _: &Principal, _: &str) -> Result<(), ApiError> {
            Ok(())
        }
        fn preview(&self, _: &Principal, _: &str) -> Result<Vec<u8>, ApiError> {
            unimplemented!()
        }
        fn take(
            &self,
            _: &Principal,
            _: &Thread,
            _: &[String],
            _: &[String],
        ) -> Result<Vec<super::super::attach::AttachedFile>, ApiError> {
            Ok(Vec::new())
        }
        fn glance(&self, address: &str) -> Option<super::super::attach::Glance> {
            let name = address.rsplit('/').next()?.to_string();
            Some(super::super::attach::Glance {
                name,
                folder: "Works/w".into(),
                lines: vec!["Созвон 10 декабря".into()],
            })
        }
        fn made_in(&self, work: &str, _: Option<&super::super::attach::Output>) -> Vec<(String, String)> {
            vec![(format!("files/work/{work}/итог.csv"), "итог.csv".into())]
        }
        fn keep(&self, _: &Principal, address: &str, _: bool) -> Result<String, ApiError> {
            Ok(format!("Документы/{}", address.rsplit('/').next().unwrap_or_default()))
        }
    }

    /// The hand check of 11.12, N34, again: what a project's work made comes from its project's folder as the work found
    /// it, taken when it began (once, though «started» is told again) and handed over at its end; and another work of
    /// the project runs beside it only for its own run — one paused before it began does not keep it from its files,
    /// one going beside it does. The hand check of 23.12: a work put into a project on its way is told that folder as it
    /// was when it came there, and one put from a project into another is told both.
    #[test]
    fn a_work_is_told_each_folder_as_it_came_there_and_only_a_work_that_ran_beside_it_overlaps() {
        use super::super::attach::{Glance, Held, Output, Place, Snapshot, Stamp, TalkFiles};
        use std::sync::atomic::{AtomicUsize, Ordering};

        /// Projects' folders: «план.md» there when a work comes, and a new «черновики/смета.csv» only for a work told
        /// how it found the folder.
        #[derive(Default)]
        struct Project {
            snapshots: AtomicUsize,
        }
        impl TalkFiles for Project {
            fn hold(&self, _: &Principal, _: &str, _: &std::path::Path) -> Result<Held, ApiError> {
                unimplemented!()
            }
            fn hold_paths(&self, _: &[std::path::PathBuf]) -> crate::talk::attach::HeldPaths {
                Default::default()
            }
            fn held(&self, _: &Principal, _: &[String]) -> Vec<Held> {
                Vec::new()
            }
            fn forget(&self, _: &Principal, _: &str) -> Result<(), ApiError> {
                Ok(())
            }
            fn preview(&self, _: &Principal, _: &str) -> Result<Vec<u8>, ApiError> {
                unimplemented!()
            }
            fn take(
                &self,
                _: &Principal,
                _: &Thread,
                _: &[String],
                _: &[String],
            ) -> Result<Vec<super::super::attach::AttachedFile>, ApiError> {
                Ok(Vec::new())
            }
            fn glance(&self, address: &str) -> Option<Glance> {
                let name = address.rsplit('/').next()?.to_string();
                Some(Glance { name, folder: "Projects/Ремонт/черновики".into(), lines: Vec::new() })
            }
            fn snapshot(&self, _: &Place) -> Option<Snapshot> {
                self.snapshots.fetch_add(1, Ordering::Relaxed);
                let plan = Stamp { size: 4, written: None };
                Some(Snapshot { files: [("план.md".to_string(), plan)].into() })
            }
            fn made_in(&self, _: &str, output: Option<&Output>) -> Vec<(String, String)> {
                let Some(output) = output.filter(|output| output.before.as_ref().is_some_and(|b| b.files.len() == 1))
                else {
                    return Vec::new();
                };
                let Place::Project(project) = &output.place else { return Vec::new() };
                let address = format!("files/project/{project}/черновики/смета.csv");
                vec![(address, "смета.csv".into())]
            }
        }

        let chat = chat();
        let files = Arc::new(Project::default());
        chat.set_files(files.clone());
        let anna = person("u-1");
        let new_project = |title: &str| {
            let folder = format!("{PROJECTS}/{title}");
            threads::create_project(&chat.db, &owner_of(&anna), title, Some(&folder), now_ms()).unwrap()
        };
        let project = new_project("Ремонт");
        let begin_in = |thread: &Thread, title: &str| {
            chat.talk.works().create(NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
                target: None,
                title: title.into(),
                brief: title.into(),
                origin: Origin::computer(Activator::Text).of(&anna).in_thread(Some(thread.id.clone())),
                again: false,
            })
        };
        let begin = |title: &str| begin_in(&project, title);
        let end = |work: &Work| {
            chat.talk.works().update(&work.id, |work| work.state = WorkState::Done);
            chat.on_work(&work.id, "done");
            chat.talk.works().get(&work.id).unwrap().made.into_iter().map(|thing| thing.id).collect::<Vec<_>>()
        };
        let estimate = |project: &str| format!("files/project/{project}/черновики/смета.csv");

        // Paused before this work began, and never ended: it ran until its pause.
        let paused = begin("Обои");
        chat.talk.works().update(&paused.id, |work| work.state = WorkState::Paused);
        std::thread::sleep(std::time::Duration::from_millis(5));
        let work = begin("Смета");
        chat.on_work(&work.id, "started");
        chat.on_work(&work.id, "started");
        assert_eq!(files.snapshots.load(Ordering::Relaxed), 1, "its first start counts");
        assert_eq!(end(&work), [estimate("Ремонт")], "its folder at its start went with its end");
        assert!(locked(&chat.looks).is_empty(), "nothing kept past its end");

        // One going beside it: only what its agent names in its card.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let beside = begin("Плитка");
        let next = begin("Смета ещё раз");
        chat.on_work(&next.id, "started");
        assert!(end(&next).is_empty(), "{beside:?} ran beside it");

        // Asked in the general chat, put into a project on its way, then into another: it may have written in both.
        let main = chat.main_of(&anna).unwrap();
        let (trip, winter) = (new_project("Поездка"), new_project("Зима"));
        let moved = begin_in(&main, "План на четыре дня");
        chat.on_work(&moved.id, "started");
        let looked = files.snapshots.load(Ordering::Relaxed);
        for to in [&trip, &winter, &trip] {
            assert!(chat.talk.move_task(&moved.task, to, "person-u-1"));
        }
        assert_eq!(files.snapshots.load(Ordering::Relaxed), looked + 2, "each folder once, as it came there");
        assert_eq!(end(&moved), [estimate("Поездка"), estimate("Зима")]);

        // One that waits for its turn has begun nothing: its folder is looked at when it begins.
        let waits = begin_in(&main, "Список вещей");
        chat.talk.works().update(&waits.id, |work| work.state = WorkState::Queued);
        assert!(chat.talk.move_task(&waits.task, &trip, "person-u-1"));
        assert_eq!(files.snapshots.load(Ordering::Relaxed), looked + 2);
        chat.talk.works().update(&waits.id, |work| work.state = WorkState::Working);
        chat.on_work(&waits.id, "started");
        assert_eq!(files.snapshots.load(Ordering::Relaxed), looked + 3);
        chat.talk.works().update(&waits.id, |work| work.state = WorkState::Stopped);
        chat.on_work(&waits.id, "stopped");
        assert!(locked(&chat.looks).is_empty(), "nothing kept past any end");
    }

    /// A thing a work made that is only opened (docs/plans/landing-chat-tasks.md §8): at the work's end each of its
    /// files — its card's, and the new ones in its folder — gets a sheet «Открыть» that outlives the work; «Открыть»
    /// says «Открыто», «Сохранить в Документы» only for a file a sheet names.
    #[test]
    fn a_works_files_get_a_sheet_to_open_at_its_end() {
        use super::super::works::{made, Made};
        let chat = chat();
        chat.set_files(Arc::new(Folder));
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let work = chat.talk.works().create(NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: "Запиши созвон".into(),
            brief: "запиши созвон".into(),
            origin: Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone())),
            again: false,
        });
        let notes = "files/work/w/созвон.md";
        let thing =
            Made { kind: made::FILE.into(), id: notes.into(), title: "Заметки · созвон".into(), at: 1 };
        chat.talk.made(&work.id, thing).unwrap();
        chat.on_work(&work.id, "done");
        let sheets = threads::sheet_lines(&chat.db, &work.id).unwrap();
        let heads: Vec<(String, String)> = sheets
            .iter()
            .filter_map(|line| line.card.clone())
            .map(|card| {
                (card["sheet"]["head"].as_str().unwrap().into(), card["sheet"]["file"]["path"].as_str().unwrap().into())
            })
            .collect();
        let found = format!("files/work/{}/итог.csv", work.id);
        assert_eq!(
            heads,
            [("итог.csv".to_string(), found.clone()), ("Заметки · созвон".to_string(), notes.to_string())]
        );
        let card = sheets[1].card.clone().unwrap();
        assert_eq!((card["sheet"]["yes"].as_str(), card["state"].as_str()), (Some("open"), Some("waiting")));
        assert_eq!(card["sheet"]["file"]["lines"], json!(["Созвон 10 декабря"]));
        assert!(chat.talk.works().get(&work.id).unwrap().made.iter().any(|thing| thing.id == found), "found is made");
        chat.on_work(&work.id, "done");
        assert_eq!(threads::sheet_lines(&chat.db, &work.id).unwrap().len(), 2, "a file gets one sheet");

        assert_eq!(chat.keep_file(&anna, &work.id, notes, false).unwrap(), "Документы/созвон.md");
        let other = chat.keep_file(&anna, &work.id, "files/home/Documents/чужой.md", false);
        assert!(other.is_err(), "only a sheet's file");
        assert!(chat.opened(&work.id), "the newest waiting sheet");
        let states: Vec<(String, String)> = threads::sheet_lines(&chat.db, &work.id)
            .unwrap()
            .into_iter()
            .filter_map(|line| line.card)
            .map(|card| (card["state"].as_str().unwrap().into(), card["outcome"]["word"].as_str().unwrap_or("").into()))
            .collect();
        assert_eq!(states, [("yes".to_string(), "opened".to_string()), ("yes".to_string(), "saved".to_string())]);
        assert!(!chat.opened(&work.id), "none waits now");
    }

    /// The hand check of 11.12, finding 23: a picture the agent's card showed got a file sheet too, so one file stood
    /// twice with two «Открыть». A file the work's card shows gets no sheet; the files the work left without showing
    /// them do. Saving from a sheet says what a card's file says: «Сохранено в «Документы» как «…»».
    #[test]
    fn a_file_the_works_card_shows_gets_no_sheet_of_its_own() {
        use super::super::works::{made, Made, WorkCard};
        let chat = chat();
        chat.set_files(Arc::new(Folder));
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let work = chat.talk.works().create(NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: "Нарисуй солнце".into(),
            brief: "нарисуй солнце".into(),
            origin: Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone())),
            again: false,
        });
        let sun = format!("files/work/{}/sun.png", work.id);
        let thing = Made { kind: made::FILE.into(), id: sun.clone(), title: "sun.png".into(), at: 1 };
        chat.talk.made(&work.id, thing).unwrap();
        let parts = json!({ "file": { "address": sun, "title": "Солнце" }, "items": [{ "title": "Эскиз",
            "picture": { "address": "files/work/w/эскиз.png" } }] });
        chat.talk.show_card(&work.id, WorkCard { parts, ..WorkCard::default() });
        assert_eq!(
            chat.talk.works().get(&work.id).unwrap().card.unwrap().files(),
            [sun.clone(), "files/work/w/эскиз.png".to_string()]
        );
        chat.on_work(&work.id, "done");
        let paths: Vec<String> = threads::sheet_lines(&chat.db, &work.id)
            .unwrap()
            .into_iter()
            .filter_map(|line| line.card?.pointer("/sheet/file/path")?.as_str().map(str::to_string))
            .collect();
        let left = format!("files/work/{}/итог.csv", work.id);
        assert_eq!(paths, std::slice::from_ref(&left), "only the file the card does not show");
        chat.keep_file(&anna, &work.id, &left, false).unwrap();
        let card = threads::sheet_lines(&chat.db, &work.id).unwrap().pop().unwrap().card.unwrap();
        assert_eq!(card["outcome"]["text"], "Сохранено в «Документы» как «итог.csv»");
    }

    /// Finding 12 of the hand check of 09.12: a task said by voice on the computer comes with no chat, and «Чутьё» gave
    /// its work the person's own general chat while the phrase stood in the home's — the card stood nowhere. The work
    /// follows its phrase: its card is under the answer «Передаю агенту.», and its later lines come there.
    #[test]
    fn a_voice_tasks_card_stands_under_its_phrase() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let voice = Origin::computer(Activator::Button).of(&anna);
        let mut asked = request("r-1", COMPUTER, voice.clone(), "найди три фильма на вечер", "Передаю агенту.");
        asked.kind = RequestKind::Voice;
        let started = chrono::Utc::now() - chrono::Duration::seconds(1);
        asked.started_at = started.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let work = chat.talk.works().create(NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: "Найди три фильма на вечер".into(),
            brief: "найди три фильма на вечер".into(),
            origin: voice.in_thread(Some(mine.id.clone())),
            again: false,
        });
        chat.talk.told(&work, "started");
        chat.on_request(&asked);
        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        let answer = lines.iter().find(|line| line.text == "Передаю агенту.").expect("the answer's line");
        let card = answer.card.as_ref().and_then(|card| card.get("work")).and_then(Value::as_str);
        assert_eq!(card, Some(work.id.as_str()), "the card under «Передаю агенту.»");
        assert_eq!(answer.thread, mine.id, "a phrase with no place stands where the work it began does");
        assert_eq!((answer.task.as_deref(), answer.side), (Some(work.id.as_str()), false), "both lines are the task's");
        let phrase = lines.iter().find(|line| line.who == Who::Person).unwrap();
        assert_eq!(phrase.task.as_deref(), Some(work.id.as_str()));
        let kept = chat.talk.works().get(&work.id).unwrap();
        assert_eq!(kept.origin.thread.as_deref(), Some(mine.id.as_str()), "the work stays where it was asked for");
    }

    /// docs/plans/task-threads.md, section 3: said inside a task, a phrase, its answer and the end of what it began
    /// stand in the task only; the chat keeps the task's row and its first end.
    #[test]
    fn words_said_inside_a_task_stay_inside_it() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let typed = Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone()));
        let new = |text: &str, origin: Origin| NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: text.into(),
            brief: text.into(),
            origin,
            again: false,
        };
        let works = chat.talk.works();
        let first = works.create(new("Страница про чай", typed.clone()));
        let end = |id: &str, line: &str| {
            works.update(id, |work| {
                work.state = WorkState::Done;
                work.result = Some(crate::talk::works::WorkResult { line: line.into(), ..Default::default() });
            });
            chat.on_work(id, "done");
        };
        end(&first.id, "Готово: страница про чай.");
        // Inside the task: a question answered at once, then a change the agent makes.
        let inside = typed.clone().in_task(Some(first.id.clone()));
        chat.on_request(&request("r-1", COMPUTER, inside.clone(), "Сколько там сортов?", "Пять."));
        let more = works.create(new("Крупнее заголовок", inside.clone()));
        let more = works.link(&more.id, None, Some(first.id.clone()), false).unwrap();
        assert_eq!(more.task, first.id, "one task goes on");
        end(&more.id, "Готово: заголовок крупнее.");
        let shown = |lines: Vec<Message>| lines.into_iter().map(|line| line.text).collect::<Vec<_>>();
        let column = shown(chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap());
        assert_eq!(column, ["Готово: Страница про чай."]);
        let mut talk = shown(chat.lines_of_task(&first.id, None, 50).unwrap());
        talk.sort();
        assert_eq!(talk, ["Готово: Крупнее заголовок.", "Готово: Страница про чай.", "Пять.", "Сколько там сортов?"]);
        // A separate task asked for from inside stands in the chat as any other does: the words that began it, its row
        // under our answer, its end. The task it was asked in keeps its own two lines of it.
        let mut asked =
            request("r-2", COMPUTER, inside.clone(), "Отдельно сделай страницу про кофе", "Передаю агенту.");
        asked.started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let other = works.create(new("Страница про кофе", inside));
        chat.talk.told(&other, "started");
        chat.on_request(&asked);
        end(&other.id, "Готово: страница про кофе.");
        let words = ["Отдельно сделай страницу про кофе", "Передаю агенту."];
        let column = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        let of_other: Vec<_> = column.iter().filter(|line| line.task.as_deref() == Some(&other.id)).collect();
        assert_eq!(of_other[..2].iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), words, "{column:?}");
        assert_eq!(of_other[1].card.as_ref().unwrap()["work"], other.id.as_str());
        assert_eq!(of_other.last().unwrap().text, "Готово: Страница про кофе.");
        assert!(of_other.iter().all(|line| !line.side) && column.len() == 4, "{column:?}");
        let there = shown(chat.lines_of_task(&other.id, None, 50).unwrap());
        assert_eq!(there[..2], words, "{there:?}");
        let here = shown(chat.lines_of_task(&first.id, None, 50).unwrap());
        assert!(words.iter().all(|word| here.iter().filter(|line| line == word).count() == 1), "{here:?}");
    }

    /// Finding 14 of the hand check of 09.12: the smart answer to «подумай…» cut by the next phrase was lost from the
    /// chat. A request cut once its answer began keeps its phrase and the answer so far, marked as cut; one cut before
    /// any answer leaves no line.
    #[test]
    fn an_answer_cut_by_the_next_phrase_stays_in_the_chat_marked_cut() {
        let chat = chat();
        let station = Origin::station("kitchen", true);
        let mut cut = request("r-1", "kitchen", station.clone(), "подумай, как спланировать переезд", "Начни с вещей");
        cut.status = RequestStatus::Cancelled;
        chat.on_request(&cut);
        let mut early = request("r-2", "kitchen", station, "угу", "");
        early.status = RequestStatus::Cancelled;
        early.answer = None;
        chat.on_request(&early);
        let home = chat.household().unwrap();
        let said: Vec<String> =
            chat.lines(std::slice::from_ref(&home.id), None, 50).unwrap().into_iter().map(|line| line.text).collect();
        assert_eq!(said, ["подумай, как спланировать переезд", "Начни с вещей … (прервано)"]);
    }

    /// docs/plans/chat-attach.md, 3.3: the person's line keeps the files in its card; a message of files without
    /// words keeps no words, and the search finds it by the files' names.
    #[test]
    fn a_line_with_files_keeps_their_card_and_files_alone_keep_no_words() {
        let chat = chat();
        let anna = person("u-1");
        let mine = chat.main_of(&anna).unwrap();
        let typed = || Origin::computer(Activator::Text).of(&anna).in_thread(Some(mine.id.clone()));
        let card = |name: &str| json!({ "kind": "files", "files": [{ "name": name, "address": format!("files/home/Chat/{name}"), "size": 10, "kind": "document" }] });
        chat.note_start("r-1", false, Some(card("смета.csv")));
        chat.on_request(&request("r-1", COMPUTER, typed(), "Что тут главное?", "Плитка."));
        chat.note_start("r-2", false, Some(card("Договор.docx")));
        chat.on_request(&request("r-2", COMPUTER, typed(), "Договор.docx", "Это договор."));

        let lines = chat.lines(&chat.view_of(&anna, &mine).unwrap(), None, 50).unwrap();
        let person: Vec<(&str, Option<&str>)> = lines
            .iter()
            .filter(|line| line.who == Who::Person)
            .map(|line| {
                let name = line.card.as_ref().and_then(|card| card["files"][0]["name"].as_str());
                (line.text.as_str(), name)
            })
            .collect();
        assert_eq!(person, [("Что тут главное?", Some("смета.csv")), ("", Some("Договор.docx"))]);
        let found = chat
            .db()
            .with(|c| {
                c.query_row(
                    "SELECT COUNT(*) FROM search_rows WHERE kind = 'chat' AND body = 'Договор.docx'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
            })
            .unwrap_or(-1);
        assert_eq!(found, 1, "the line of files alone is found by their names");
    }

    #[test]
    fn a_work_s_question_and_end_come_into_its_chat_with_its_card() {
        let chat = chat();
        let anna = person("u-1");
        let project = chat.create_project(&anna, "«Переезд»").unwrap();
        assert_eq!(project.title, "Переезд");
        let origin = Origin::computer(Activator::Text).of(&anna).in_thread(Some(project.id.clone()));
        let work = chat.talk.works().create(NewWork {
            kind: crate::talk::works::APP,
            face: None,
            executor: "workshop".into(),
            target: None,
            title: "Новые квартиры".into(),
            brief: "Найди квартиры".into(),
            origin,
            again: false,
        });
        chat.talk.works().update(&work.id, |work| {
            work.state = WorkState::Ready;
            work.result = Some(crate::talk::works::WorkResult {
                line: "Нашлось три квартиры.".into(),
                ..Default::default()
            });
        });
        chat.on_work(&work.id, "note");
        chat.on_work(&work.id, "ready");
        let lines = chat.lines(std::slice::from_ref(&project.id), None, 50).unwrap();
        assert_eq!(lines.len(), 1, "a note writes nothing; the end writes its line");
        assert_eq!(lines[0].text, "Нашлось три квартиры.");
        assert_eq!(
            lines[0].card.as_ref().and_then(|card| card.get("work")).and_then(Value::as_str),
            Some(work.id.as_str())
        );
    }

    /// The re-check of 11.12, N41: an agent's answer with no card is its words, whole, in the chat — not the summary
    /// made to be said aloud, which was a sentence about a card. With a card under it, the line is the summary. With a
    /// connection's window under it, the words are whole again: the window does not say them.
    #[test]
    fn an_agents_answer_with_no_card_is_its_whole_words_in_the_chat() {
        let chat = chat();
        let anna = person("u-1");
        let project = chat.create_project(&anna, "Подарки").unwrap();
        let origin = Origin::computer(Activator::Text).of(&anna).in_thread(Some(project.id.clone()));
        let whole = "Карточка уже не показывается, расскажу текстом.\n\nПро набор аромасвечей:\n- Что входит: свечи и диффузор.";
        let ended = |card: Option<crate::talk::works::WorkCard>| {
            let work = chat.talk.works().create(NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: "system".into(),
                target: None,
                title: "Расскажи больше о втором".into(),
                brief: "расскажи больше о втором".into(),
                origin: origin.clone(),
                again: true,
            });
            chat.talk.works().update(&work.id, |work| {
                work.system = Some("agent-1".into());
                work.state = WorkState::Done;
                work.card = card.clone();
                work.result = Some(crate::talk::works::WorkResult {
                    line: "Расскажи больше о втором: готово. Карточка уже не показывается, расскажу текстом.".into(),
                    summary: Some("Карточка уже не показывается, расскажу текстом.".into()),
                    data: Some(whole.into()),
                    ..Default::default()
                });
            });
            chat.on_work(&work.id, "done");
        };
        ended(None);
        let card = crate::talk::works::WorkCard { parts: json!({ "items": [] }), ..Default::default() };
        ended(Some(card));
        let window = crate::talk::works::WorkCard { view: Some("v-1".into()), ..Default::default() };
        ended(Some(window));
        let lines = chat.lines(std::slice::from_ref(&project.id), None, 50).unwrap();
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, [whole, "Карточка уже не показывается, расскажу текстом.", whole]);
    }

    /// The phones' check of 30.12: an agent left its turn while the home's question waited, and the line of its end asked
    /// that question once more under it; nothing hid it there after the answer. The line has the agent's own words. What
    /// the agent asks itself, in its last words, is asked nowhere else: they are said whole.
    #[test]
    fn a_run_that_ended_asking_asks_once() {
        use crate::talk::works::{Question, WorkResult};
        let chat = chat();
        let anna = person("u-1");
        let project = chat.create_project(&anna, "Рецепты").unwrap();
        let begun = || {
            let work = chat.talk.works().create(NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: "system".into(),
                target: None,
                title: "Рецепт борща".into(),
                brief: "добавь рецепт борща".into(),
                origin: Origin::computer(Activator::Text).of(&anna).in_thread(Some(project.id.clone())),
                again: true,
            });
            let given = |work: &mut Work| (work.system, work.state) = (Some("agent-1".into()), WorkState::Working);
            chat.talk.works().update(&work.id, given).unwrap()
        };
        let asks = |work: &Work, ask: &str| {
            let question = Question::new(ask.into(), u64::MAX, crate::talk::asked::Kind::Question);
            chat.talk.works().update(&work.id, |work| work.question = Some(question)).unwrap();
        };
        let ends = |work: &Work, state: WorkState, line: &str, whole: Option<&str>| {
            let result = WorkResult { line: line.into(), data: whole.map(str::to_string), ..WorkResult::default() };
            chat.talk.works().update(&work.id, |work| (work.state, work.result) = (state, Some(result))).unwrap();
            chat.on_work(&work.id, "ready");
        };
        let said = |work: &Work| -> Vec<String> {
            threads::work_lines(&chat.db, &work.id).unwrap().into_iter().map(|line| line.text).collect()
        };

        // The home asks on the agent's call, and the agent leaves its turn.
        let ask = "Папку «recipes» я нашла сама. Работать в ней?";
        let work = begun();
        asks(&work, ask);
        chat.on_work(&work.id, "asks");
        ends(&work, WorkState::Ready, &format!("Жду вашего ответа. {ask}"), Some("Жду вашего ответа."));
        assert_eq!(said(&work), [ask, "Жду вашего ответа."]);
        // Answered, the run goes on and ends once more. The line before keeps what it said.
        chat.db.course().write(
            crate::course::Event::new(
                crate::course::NONE,
                crate::course::kinds::WORK_ANSWER,
                crate::course::HOUSEHOLD,
                crate::course::How::Said,
            )
            .work(work.id.clone()),
        );
        chat.talk.works().update(&work.id, |work| work.question = None).unwrap();
        ends(&work, WorkState::Done, "Рецепт борща: готово.", Some("Рецепт лежит в папке."));
        assert_eq!(said(&work), [ask, "Жду вашего ответа.", "Рецепт лежит в папке."]);

        // An agent that left without a word: the line says how its task stands.
        let silent = begun();
        asks(&silent, ask);
        chat.on_work(&silent.id, "asks");
        ends(&silent, WorkState::Ready, ask, None);
        assert_eq!(said(&silent), [ask, "Ждёт вас"]);

        // Its own question, in its last words.
        let own = begun();
        asks(&own, "В какую папку положить?");
        let whole = "Нашла две папки: «Кухня» и «Рецепты».\n\nВ какую папку положить?";
        ends(&own, WorkState::Ready, "Нашла две папки. В какую папку положить?", Some(whole));
        assert_eq!(said(&own), [whole]);
    }

    /// The phones' check of 30.12: a task stopped while its question waited said the agent's words once more, now as the
    /// reason of the stop. They were said at its end; the stop says what is stopped. A stop that has a reason of its own
    /// (the agent's computer is another one) says it, and a held work forgets what its doer said as it was held.
    #[test]
    fn a_stop_does_not_say_what_was_said_before_it() {
        use crate::talk::works::{Question, WorkResult};
        let chat = chat();
        let anna = person("u-1");
        let project = chat.create_project(&anna, "Рецепты").unwrap();
        let begun = |state: WorkState, result: WorkResult| {
            let work = chat.talk.works().create(NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: "system".into(),
                target: None,
                title: "Рецепт борща".into(),
                brief: "добавь рецепт борща".into(),
                origin: Origin::computer(Activator::Text).of(&anna).in_thread(Some(project.id.clone())),
                again: true,
            });
            let stands = |work: &mut Work| {
                (work.system, work.state, work.result) = (Some("agent-1".into()), state, Some(result));
            };
            chat.talk.works().update(&work.id, stands).unwrap()
        };
        let line = |line: &str| WorkResult { line: line.into(), ..WorkResult::default() };
        let stopped = |work: &Work| {
            chat.on_work(&work.id, "stopped");
            let now = chat.talk.works().get(&work.id).unwrap();
            assert_eq!(now.state, WorkState::Stopped);
            (threads::work_lines(&chat.db, &work.id).unwrap().pop().unwrap().text, chat.talk.came_to(&now))
        };
        let said = "Остановлено: Рецепт борща.".to_string();

        let waits = begun(WorkState::Ready, line("Жду вашего ответа. Работать в ней?"));
        let question = Question::new("Работать в ней?".into(), u64::MAX, crate::talk::asked::Kind::Question);
        let waits = chat.talk.works().update(&waits.id, |work| work.question = Some(question)).unwrap();
        chat.talk.let_question_go(&waits, "person-u-1");
        assert_eq!(stopped(&waits), (said.clone(), None));
        let kept = chat.talk.works().get(&waits.id).unwrap();
        assert_eq!(kept.result.map(|result| result.line).as_deref(), Some("Жду вашего ответа. Работать в ней?"));

        let held = begun(WorkState::Paused, line("Мышь у вас, жду."));
        chat.talk.end_held(&held, "person-u-1");
        assert_eq!(stopped(&held), (said, None));

        let why = "Машину агента сменили во время задачи.";
        let cut = begun(WorkState::Stopped, line(why));
        assert_eq!(stopped(&cut), (why.to_string(), Some(why.to_string())));
    }

    /// Hand check 05.12: an agent's own timer's work showed its card in the chat though the agent was to speak only
    /// when asked. Its line is the outbox's: none from the work's end, the work's card once the outbox says it.
    #[test]
    fn an_agents_own_timer_work_gets_its_line_only_from_the_outbox() {
        let chat = chat();
        let anna = person("p1");
        let project = chat.create_project(&anna, "Курс").unwrap();
        let mut origin = Origin::computer(Activator::Text).of(&anna).in_thread(Some(project.id.clone()));
        origin.name = Some(super::super::agent_events::TIMER.to_string());
        let work = chat.talk.works().create(NewWork {
            kind: crate::talk::works::APP,
            face: None,
            executor: "folder".into(),
            target: None,
            title: "Курс биткоина".into(),
            brief: "Проверь курс".into(),
            origin,
            again: false,
        });
        chat.talk.works().update(&work.id, |work| {
            work.state = WorkState::Done;
            work.system = Some("agent-k1".into());
        });
        chat.on_work(&work.id, "done");
        assert!(chat.lines(std::slice::from_ref(&project.id), None, 50).unwrap().is_empty());
        let item = |quiet: bool| crate::outbox::Item {
            key: format!("work-{}", work.id),
            source: "agent-k1".into(),
            ..crate::outbox::Item::for_tests(&format!("o-{quiet}"), "Биткоин стоит 48 тысяч.")
        };
        assert!(chat.outbox_line(&item(true), true));
        assert!(chat.outbox_line(&item(false), false));
        let lines = chat.lines(std::slice::from_ref(&project.id), None, 50).unwrap();
        let kinds: Vec<&str> = lines.iter().filter_map(|line| line.card.as_ref()?.get("kind")?.as_str()).collect();
        assert_eq!(kinds, ["outbox", "work"], "kept quiet: the outbox's line; said: the work's card");
    }

    #[tokio::test]
    async fn projects_are_named_said_and_kept_apart() {
        let chat = chat();
        let anna = person("u-1");
        let moving = chat.create_project(&anna, "Переезд").unwrap();
        assert!(chat.create_project(&anna, "переезд").is_err(), "one name once");
        assert!(chat.create_project(&anna, "  ").is_err());
        chat.create_project(&anna, "Ремонт кухни").unwrap();
        assert_eq!(chat.project_said(Some("u-1"), "переезда").map(|thread| thread.id), Some(moving.id.clone()));
        assert_eq!(
            chat.project_said(Some("u-1"), "ремонта кухни").map(|thread| thread.title),
            Some("Ремонт кухни".into())
        );
        assert_eq!(chat.project_said(Some("u-1"), "отпуск"), None);
        let other = person("u-2");
        assert!(chat.thread_for(&other, Some(&moving.id)).is_err(), "another person's project is not theirs");
        assert!(chat.update_project(&other, &moving.id, None, Some(true)).is_err());
        let archived = chat.update_project(&anna, &moving.id, None, Some(true)).unwrap();
        assert!(archived.archived);
        assert_eq!(chat.project_said(Some("u-1"), "переезд"), None, "an archived project is not said into");
        chat.delete_project(&anna, &Origin::computer(Activator::Text), &moving.id).await.unwrap();
        assert!(chat.thread_for(&anna, Some(&moving.id)).is_err());
    }

    #[test]
    fn with_the_memory_paused_only_the_cards_are_kept() {
        // The service without a memory keeps words: the pause is the memory's (its tests cover `writing`).
        let chat = chat();
        assert!(chat.words_kept());
        assert_eq!(channel_of(&Origin::computer(Activator::Text)), "computer");
        assert_eq!(channel_of(&Origin::computer(Activator::Text).on_phone(true)), "phone", "typed on a phone");
        assert_eq!(channel_of(&Origin::station("kitchen", true)), "speaker");
        assert_eq!(channel_of(&Origin::station("phone:dial-1a2b", true)), "phone", "a phone's talk");
        chat.note_phone("r-9");
        assert!(chat.took_phone("r-9") && !chat.took_phone("r-9"), "a phone's request is taken once");
    }

    #[test]
    fn old_days_fold_into_their_summary_or_their_works() {
        let chat = chat();
        let home = chat.household().unwrap();
        let day = 1_700_000_000_000u64;
        for (at, text) in [(day, "утро"), (day + 1000, "день")] {
            threads::append(
                &chat.db,
                NewMessage {
                    thread: home.id.clone(),
                    at,
                    who: Some(Who::Person),
                    text: text.into(),
                    ..NewMessage::default()
                },
            )
            .unwrap();
        }
        chat.fold_old_days(day + KEEP_WORDS_MS + 10_000, Tz::UTC);
        let lines = chat.lines(std::slice::from_ref(&home.id), None, 50).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].who, Who::System);
        assert_eq!(lines[0].text, "Разговор без дел.");
        assert_eq!(lines[0].card.as_ref().and_then(|card| card.get("kind")).and_then(Value::as_str), Some("day"));
    }

    #[test]
    fn a_place_of_the_panel_is_heard_and_asked_of_the_open_panels() {
        let chat = chat();
        let pack = crate::talk::pack::of(crate::memory::text::Lang::Ru);
        let heard = |text: &str| chat.hear(pack, &crate::skills::text::normalize(text));
        let place = |place: &str| Some(Heard::Place { place: place.into() });
        assert_eq!(heard("Открой проекты"), place("projects"));
        assert_eq!(heard("покажи стол"), place("desk"));
        assert_eq!(heard("Чат"), place("chat"));
        assert_eq!(heard("вернись в общий чат"), place("chat"));
        assert_eq!(heard("на стол"), None, "the works' «на стол» stays theirs");
        assert_eq!(heard("открой новый проект Ремонт"), Some(Heard::ProjectNew { name: Some("Ремонт".into()) }));
        let en = crate::talk::pack::of(crate::memory::text::Lang::En);
        assert_eq!(chat.hear(en, "open my projects"), place("projects"));
        assert_eq!(chat.hear(en, "on the desk"), None);

        let mut events = chat.events.subscribe();
        assert_eq!(chat.open_place("kitchen", "projects", pack), "Пульт сейчас не открыт.", "no panel listens");
        chat.set_panels(Arc::new(|| true));
        assert_eq!(chat.open_place("kitchen", "desk", pack), "Открыла стол.");
        let asked: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
            .filter_map(|event| match &*event {
                GatewayEvent::TalkPlace { place, device } => Some(format!("{device}:{place}")),
                _ => None,
            })
            .collect();
        assert_eq!(asked, ["kitchen:projects", "kitchen:desk"], "the panels are asked either way");
    }

    /// docs/plans/widgets-apps.md, stage 2: «открой стол кофейни» opens a project's desk only when there is such a
    /// project and the speaker sees it; Thinking in the project's chat is told what its desk shows.
    #[test]
    fn a_project_s_desk_is_heard_opened_and_told_to_thinking() {
        let chat = chat();
        let pack = crate::talk::pack::of(crate::memory::text::Lang::Ru);
        let heard = |text: &str| chat.hear(pack, &crate::skills::text::normalize(text));
        assert_eq!(heard("открой стол кофейни"), None, "no such project: the phrase goes on");
        let station = Origin::station("kitchen", true);
        chat.create_by_voice(&station, Some("Кофейня"), pack);
        let cafe = chat.project_said(None, "Кофейня").expect("the project");
        assert_eq!(heard("Открой стол кофейни"), Some(Heard::ProjectDesk { name: "кофейни".into() }));
        assert_eq!(heard("покажи стол проекта кофейня"), Some(Heard::ProjectDesk { name: "кофейня".into() }));
        assert_eq!(heard("открой стол"), Some(Heard::Place { place: "desk".into() }), "the person's own desk");
        let en = crate::talk::pack::of(crate::memory::text::Lang::En);
        chat.create_by_voice(&station, Some("Coffee shop"), en);
        assert_eq!(
            chat.hear(en, "open the desk of coffee shop"),
            Some(Heard::ProjectDesk { name: "coffee shop".into() })
        );
        assert_eq!(chat.hear(en, "show the coffee shop desk"), Some(Heard::ProjectDesk { name: "coffee shop".into() }));
        assert_eq!(chat.hear(en, "go to the desk"), Some(Heard::Place { place: "desk".into() }));

        let mut events = chat.events.subscribe();
        assert_eq!(chat.open_desk(&station, "кофейни", pack), "Пульт сейчас не открыт.", "no panel listens");
        chat.set_panels(Arc::new(|| true));
        assert_eq!(chat.open_desk(&station, "кофейни", pack), "Открыла стол «Кофейня».");
        assert_eq!(chat.open_desk(&station, "отпуска", pack), "Проекта «Отпуска» нет.");
        // A person's own project is not named to a station.
        chat.create_project(&person("u-1"), "Ремонт").unwrap();
        assert_eq!(chat.open_desk(&station, "ремонт", pack), "Проекта «Ремонт» нет.");
        // On the computer, and in the person's own words, it is (hand check 2.6, 08.12): the panel opens it for its
        // person only.
        let computer = Origin::computer(crate::core::origin::Activator::Button);
        assert_eq!(chat.open_desk(&computer, "ремонт", pack), "Открыла стол «Ремонт».");
        let typed = Origin::station("kitchen", true).by(Some("u-1".into()));
        assert_eq!(chat.open_desk(&typed, "ремонт", pack), "Открыла стол «Ремонт».");
        let other = Origin::station("kitchen", true).by(Some("u-2".into()));
        assert_eq!(chat.open_desk(&other, "ремонт", pack), "Проекта «Ремонт» нет.");
        let asked: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
            .filter_map(|event| match &*event {
                GatewayEvent::TalkPlace { place, .. } => Some(place.clone()),
                _ => None,
            })
            .collect();
        let desk = format!("desk:{}", cafe.id);
        let repair = format!("desk:{}", chat.project_said(None, "Ремонт").expect("the person's project").id);
        assert_eq!(
            asked,
            [desk.clone(), desk, repair.clone(), repair],
            "the panels are asked either way, only of a project there is"
        );

        // What the desk shows, for Thinking in the project's chat.
        assert_eq!(chat.desk_note(&cafe.id, None), None, "an empty desk says nothing");
        let layout = json!([{ "v": 1, "added": ["core.notes", "package.p-0123456789ab.card.sales", "package.p-ba9876543210.main"] }]);
        chat.db
            .with(|c| {
                c.execute(
                    "INSERT INTO state (kind, device, items, updated_at) VALUES ('desk', ?1, ?2, 'now')",
                    [super::super::desks::project_row(&cafe.id), layout.to_string()],
                )
            })
            .unwrap();
        let titles = |id: &str| (id == "p-0123456789ab").then(|| "Выручка".to_string());
        let note = chat.desk_note(&cafe.id, Some(&titles)).expect("a note");
        assert!(note.starts_with("This chat is the project «Кофейня»."), "{note}");
        assert!(note.contains("Выручка [p-0123456789ab] (card), [p-ba9876543210] (window)."), "{note}");
        assert!(note.contains("app_card"), "{note}");
        assert!(chat.desk_apps(&chat.household().unwrap().id).is_empty(), "a general chat has no desk of its own");
    }

    #[test]
    fn projects_by_voice_are_made_asked_about_and_named_in_a_phrase() {
        let chat = chat();
        let pack = crate::talk::pack::of(crate::memory::text::Lang::Ru);
        let heard = |text: &str| chat.hear(pack, &crate::skills::text::normalize(text));
        assert_eq!(heard("Заведи проект Переезд"), Some(Heard::ProjectNew { name: Some("Переезд".into()) }));
        assert_eq!(
            heard("создай новый проект «Ремонт кухни»"),
            Some(Heard::ProjectNew { name: Some("Ремонт кухни".into()) })
        );
        assert_eq!(heard("заведи проект"), Some(Heard::ProjectNew { name: None }));
        assert_eq!(heard("Что там у меня?"), Some(Heard::Now));
        assert_eq!(heard("что в проекте переезд"), None, "no such project yet: the model's");
        assert_eq!(heard("Сколько времени?"), None);

        let station = Origin::station("kitchen", true);
        let said = chat.create_by_voice(&station, Some("Переезд"), pack);
        assert_eq!(said, "Проект «Переезд» заведён: свой разговор, папка и регулярные дела.");
        assert_eq!(chat.create_by_voice(&station, Some("переезд"), pack), "Проект «Переезд» уже есть.");
        assert_eq!(chat.create_by_voice(&station, None, pack), pack.chat.say.unnamed);
        let moving = chat.project_said(None, "Переезд").expect("the project");
        assert_eq!(moving.owner, HOUSEHOLD, "a project made at a station is the home's");
        assert_eq!(heard("Что в проекте переезд?"), Some(Heard::ProjectWhat { name: "переезд".into() }));
        assert_eq!(chat.what_in("переезд", pack), "В проекте «Переезд» сейчас ничего не идёт и ничего не ждёт вас.");
        assert_eq!(chat.what_now("kitchen", pack), "Сейчас ничего не идёт и ничего не ждёт вас.");

        let found = |text: &str| chat.project_in_words(pack, text).map(|thread| thread.title);
        assert_eq!(found("В проекте переезд найди грузчиков"), Some("Переезд".into()));
        assert_eq!(found("Ди, для переезда купи коробки"), Some("Переезд".into()));
        assert_eq!(found("Найди грузчиков для мамы"), None);
        assert_eq!(found("Как дела?"), None);
    }

    #[test]
    fn the_journal_s_last_week_comes_into_a_new_chat_once() {
        let chat = chat();
        let now = 1_764_400_000_000u64;
        let at = |ago_ms: u64| chrono::DateTime::from_timestamp_millis((now - ago_ms) as i64).unwrap().to_rfc3339();
        let mut old = request("r-old", "kitchen", Origin::station("kitchen", true), "давно", "давно");
        old.started_at = at(KEEP_WORDS_MS + 60_000);
        let mut station = request("r-1", "kitchen", Origin::station("kitchen", true), "Ди, найди подарок", "Займусь.");
        station.started_at = at(3_600_000);
        let mut panel = request("r-2", COMPUTER, Origin::computer(Activator::Text), "Который час?", "Полдень.");
        panel.started_at = at(60_000);
        // Nobody signed up yet: the panel's phrase has no person to go to and stays out.
        assert_eq!(chat.import_journal(&[panel.clone(), station.clone(), old.clone()], now), 1);
        let home = chat.household().unwrap();
        assert_eq!(texts_of(&chat, &home.id), ["Ди, найди подарок", "Займусь."]);
        assert_eq!(chat.import_journal(&[panel, station, old], now), 0, "only into a new chat");
    }

    fn texts_of(chat: &Chat, thread: &str) -> Vec<String> {
        chat.lines(&[thread.to_string()], None, 50).unwrap().into_iter().map(|line| line.text).collect()
    }

    #[test]
    fn a_project_s_name_is_cleaned() {
        assert_eq!(clean_title("  «Переезд   в Тбилиси».  "), "Переезд в Тбилиси");
        assert_eq!(clean_title("\"Отпуск\""), "Отпуск");
        assert_eq!(clean_title(&"я".repeat(100)).chars().count(), TITLE_MAX);
    }
}
