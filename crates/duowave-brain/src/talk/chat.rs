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
use super::rules::Heard;
use super::threads::{self, Message, NewMessage, Thread, ThreadKind, Who, HOUSEHOLD, TITLE_MAX};
use super::works::{Work, WorkState};
use super::{Origin, COMPUTER};
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::core::requests::{RequestKind, RequestStatus, RequestView};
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
/// How long the panel's open project stays in focus for the computer's own ear without the panel saying it again.
pub const FOCUS_MS: u64 = 10 * 60_000;
/// How many words a phrase may have before the words that put it into a project.
const INTO_WITHIN: usize = 6;
/// The projects' folder in DuoWave's home folder (bus address `files/project/<name>`).
pub const PROJECTS: &str = "Projects";

/// A project's folder in DuoWave's home folder, made by the files' floor above (src/bus/providers/files).
pub trait ProjectFolders: Send + Sync {
    /// Makes `Projects/<name>` for a project's name; the folder's name as it stands on the disk (the name made safe).
    fn make(&self, name: &str) -> Result<String, String>;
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

/// A window noted for the line under its request's answer: where and by whom it was called, when, its card.
struct NotedView {
    device: String,
    who: Option<String>,
    at: u64,
    card: Value,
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

/// A request's phrase as its line keeps it: the words, and the card of its files.
struct Phrase {
    text: String,
    files: Option<Value>,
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
    /// Requests said on a phone's panel, until they end.
    phones: Mutex<Vec<String>>,
    /// The files' card of a request's phrase, until it ends (docs/plans/chat-attach.md).
    cards: Mutex<Vec<(String, Value)>>,
    /// The files' floor: held files placed into a chat's folder and read (none on a station).
    files: OnceLock<Arc<dyn super::attach::TalkFiles>>,
    /// The project the panel shows now, and until when: the computer's own ear says its phrases there (the focus of
    /// docs/plans/audio-interface.md, «Задел на несколько дел», rule 2).
    focus: Mutex<Option<(String, u64)>>,
    /// The windows of MCP tools' calls, until their request ends (docs/plans/mcp-apps.md).
    views: Mutex<Vec<NotedView>>,
    /// Whether a window's view is still open: the MCP service says.
    view_alive: OnceLock<ViewAlive>,
}

/// The card a line of a work carries.
pub fn work_card(work: &Work) -> Value {
    json!({ "kind": "work", "work": work.id, "startedAt": work.started_at, "state": work.state.as_str() })
}

/// The card of an MCP tool's window, on a line under the answer (docs/plans/mcp-apps.md, stage 2): the view the panel
/// opens, its server and tool, and the tool's text, shown once the view is gone.
pub fn view_card(view: &crate::dialog::dialog_service::ToolView) -> Value {
    json!({ "kind": VIEW, "view": view.id, "server": view.server, "tool": view.tool, "text": cut(&view.text) })
}

/// The channel of a phrase: where it was said.
pub fn channel_of(origin: &Origin) -> &'static str {
    match origin.device.as_str() {
        COMPUTER => "computer",
        "telegram" => "telegram",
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
            phones: Mutex::new(Vec::new()),
            cards: Mutex::new(Vec::new()),
            files: OnceLock::new(),
            focus: Mutex::new(None),
            views: Mutex::new(Vec::new()),
            view_alive: OnceLock::new(),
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
    /// that is open shows them as chips (docs/plans/chat-attach.md, 3.1). Folders keep their own offer.
    pub fn dropped(&self, paths: &[std::path::PathBuf]) -> Vec<super::attach::Held> {
        let Some(files) = self.files() else { return Vec::new() };
        let held = files.hold_paths(paths);
        if !held.is_empty() {
            let ids: Vec<&str> = held.iter().map(|file| file.id.as_str()).collect();
            self.events.emit(GatewayEvent::TalkDropped { files: ids.join(",") });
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
            }
        });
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
        views.push(NotedView { device: origin.device.clone(), who: origin.who.clone(), at: now_ms(), card });
        let over = views.len().saturating_sub(PHONES_KEPT);
        views.drain(..over);
    }

    /// The windows made on this device, by this person, while a request ran: taken once.
    fn took_views(&self, view: &RequestView, started: u64, ended: u64) -> Vec<Value> {
        let who = view.origin.as_ref().and_then(|origin| origin.who.clone());
        let mut views = locked(&self.views);
        let mut taken = Vec::new();
        views.retain(|noted| {
            let its = noted.device == view.device
                && noted.who == who
                && noted.at + 1000 >= started
                && noted.at <= ended + 5000;
            if its {
                taken.push(noted.card.clone());
            }
            !its
        });
        taken
    }

    /// Whether a screen next to the computer's person shows the chat now: the app's window is there, or a panel
    /// listens (stage 4 of docs/plans/mcp-apps.md: the answer may say «Показал на экране»).
    pub fn screen_nearby(&self) -> bool {
        WINDOW.get().is_some() || self.panels.get().is_some_and(|open| open())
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
            .ok_or_else(|| ApiError::not_found(crate::tr!("Такого чата нет.")))?;
        if !self.sees(principal, &thread) {
            return Err(ApiError::not_found(crate::tr!("Такого чата нет.")));
        }
        Ok(thread)
    }

    /// Whether a person sees a thread: their own, or the home's (its shared general chat, a project made at a station).
    pub fn sees(&self, principal: &Principal, thread: &Thread) -> bool {
        thread.owner == owner_of(principal) || thread.owner == HOUSEHOLD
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

    /// A new project of a person: its chat and its folder `Projects/<name>`.
    pub fn create_project(&self, principal: &Principal, title: &str) -> Result<Thread, ApiError> {
        let title = clean_title(title);
        if title.is_empty() {
            return Err(ApiError::field("title", crate::tr!("Назовите проект.")));
        }
        let owner = owner_of(principal);
        if threads::project_named(&self.db, &owner, &title).map_err(store_error)?.is_some() {
            return Err(ApiError::conflict(crate::tr!("Проект «{title}» уже есть.", title = title)));
        }
        let folder = match self.folders.get() {
            Some(folders) => match folders.make(&title) {
                Ok(name) => Some(format!("{PROJECTS}/{name}")),
                Err(error) => {
                    tracing::warn!(target: "chat", "a project's folder is not made: {error}");
                    None
                }
            },
            None => None,
        };
        let thread =
            threads::create_project(&self.db, &owner, &title, folder.as_deref(), now_ms()).map_err(store_error)?;
        self.changed(&thread.id);
        Ok(thread)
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
                return Err(ApiError::field("title", crate::tr!("Назовите проект.")));
            }
            if threads::project_named(&self.db, &thread.owner, title)
                .map_err(store_error)?
                .is_some_and(|other| other.id != thread.id)
            {
                return Err(ApiError::conflict(crate::tr!("Проект «{title}» уже есть.", title = title)));
            }
        }
        let thread = threads::update_project(&self.db, &thread.id, title.as_deref(), None, archived)
            .map_err(store_error)?
            .ok_or_else(|| ApiError::not_found(crate::tr!("Такого проекта нет.")))?;
        self.changed(&thread.id);
        Ok(thread)
    }

    /// A project of this person goes with its chat; its folder stays: the files are the person's.
    pub fn delete_project(&self, principal: &Principal, id: &str) -> Result<(), ApiError> {
        let thread = self.own_project(principal, id)?;
        threads::delete_project(&self.db, &thread.id).map_err(store_error)?;
        self.changed(&thread.id);
        Ok(())
    }

    /// A project this person may change: their own, or the home's. Anyone else is told there is no such project.
    pub fn own_project(&self, principal: &Principal, id: &str) -> Result<Thread, ApiError> {
        threads::thread(&self.db, id)
            .map_err(store_error)?
            .filter(|thread| thread.kind == ThreadKind::Project && self.sees(principal, thread))
            .ok_or_else(|| ApiError::not_found(crate::tr!("Такого проекта нет.")))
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
        self.events.emit(GatewayEvent::TalkPlace { place: place.to_string(), device: device.to_string() });
        let window = if device == COMPUTER { WINDOW.get() } else { None };
        if let Some(show) = window {
            show();
        }
        let say = &pack.chat.say;
        if window.is_none() && !self.panels.get().is_some_and(|open| open()) {
            return say.no_panel.to_string();
        }
        let name = say.places.iter().find(|(id, _)| *id == place).map_or(place, |(_, name)| *name);
        pack::fill(say.opened, &[("place", name)])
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

    /// The panel shows a project now (none — it shows none): the computer's own ear says its phrases there.
    pub fn set_focus(&self, principal: &Principal, thread: Option<&str>) -> Result<(), ApiError> {
        let mut focus = locked(&self.focus);
        *focus = match thread {
            Some(id) => {
                let thread = self.thread_for(principal, Some(id))?;
                (thread.kind == ThreadKind::Project).then(|| (thread.id, now_ms() + FOCUS_MS))
            }
            None => None,
        };
        Ok(())
    }

    /// The project in focus on this computer, while it is.
    fn focus_now(&self) -> Option<Thread> {
        let focus = locked(&self.focus).clone()?;
        if focus.1 < now_ms() {
            return None;
        }
        threads::thread(&self.db, &focus.0).ok().flatten()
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
        let card = if let Some(work) = own_work {
            work_card(&work)
        } else {
            json!({
            "kind": "outbox",
            "id": item.id,
            "source": item.source,
            "quiet": quiet,
            "card": item.card.clone().filter(|card| card.get("telegram").is_none()),
            })
        };
        let written = self.keep(NewMessage {
            thread: thread.id.clone(),
            at: now,
            who: Some(Who::Character),
            text,
            card: Some(card),
            ..NewMessage::default()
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

    /// The thread a line of this origin goes to: the one it names, else the home's shared general chat.
    fn thread_of(&self, origin: &Origin) -> Option<Thread> {
        if let Some(id) = &origin.thread {
            if let Ok(Some(thread)) = threads::thread(&self.db, id) {
                return Some(thread);
            }
        }
        self.household().ok()
    }

    /// A request ended: its phrase and its answer, once.
    fn on_request(&self, view: &RequestView) {
        if !worth_a_line(view) {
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
        let origin = view.origin.clone().unwrap_or_else(|| Origin::station(&view.device, true));
        let named = origin.thread.as_deref().and_then(|id| threads::thread(&self.db, id).ok().flatten());
        // A phrase said into the general chat may name a project («в проекте переезд …»); the computer's own ear says
        // its phrases into the project the panel shows.
        let moved = match &named {
            Some(thread) if thread.kind == ThreadKind::Project => None,
            _ => self
                .project_in_words(super::pack::of(self.talk.lang(&view.device)), &text)
                .or_else(|| (named.is_none() && view.device == COMPUTER).then(|| self.focus_now()).flatten()),
        };
        let Some(thread) = moved.clone().or(named).or_else(|| self.household().ok()) else { return };
        let started = ms_of(&view.started_at);
        let channel = if self.took_phone(&view.id) { "phone" } else { channel_of(&origin) }.to_string();
        // The work this phrase began or added to: its card rides on the answer when it is this chat's. A phrase moved
        // into a project takes its new work along: the work reports there.
        let mut work = self.talk.touched_since(&view.device, started).and_then(|id| self.talk.works().get(&id));
        if let (Some(found), Some(project)) = (&work, &moved) {
            if found.started_at >= started && found.origin.thread.as_deref() != Some(project.id.as_str()) {
                let id = project.id.clone();
                work = self.talk.works().update(&found.id, |work| work.origin.thread = Some(id));
            }
        }
        if let Some(work) = &work {
            self.claimed(&work.id);
        }
        let card = work
            .as_ref()
            .filter(|work| self.thread_of(&work.origin).is_some_and(|its| its.id == thread.id))
            .map(work_card);
        let wrote = self.request_lines(view, &thread, Phrase { text, files }, channel.clone(), card);
        let shown = self.view_lines(view, &thread, &channel);
        if wrote || shown {
            self.changed(&thread.id);
        }
        // An answer with a window: the pill gives it «Открыть», to the place its line stands in.
        if shown {
            let place = if thread.kind == ThreadKind::Project { thread.id.clone() } else { "chat".to_string() };
            self.events.emit(GatewayEvent::TalkView { request: view.id.clone(), place });
        }
    }

    /// The windows of a request's calls (docs/plans/mcp-apps.md, stage 2): a line each under its answer, in order.
    /// While the words are not kept, a line keeps the window without the tool's text.
    fn view_lines(&self, view: &RequestView, thread: &Thread, channel: &str) -> bool {
        let started = ms_of(&view.started_at);
        let ended = started + view.ms.unwrap_or(0).max(1);
        let kept = self.words_kept();
        let mut wrote = false;
        for (at, mut card) in self.took_views(view, started, ended).into_iter().enumerate() {
            if !kept {
                card["text"] = json!("");
            }
            wrote |= self.keep(NewMessage {
                thread: thread.id.clone(),
                at: ended + 1 + at as u64,
                who: Some(Who::Character),
                text: String::new(),
                card: Some(card),
                channel: Some(channel.to_string()),
                device: Some(view.device.clone()),
                ..NewMessage::default()
            });
        }
        wrote
    }

    /// A request's phrase and answer in a thread, once; whether a line is new. While the words are not kept, only
    /// the card stays.
    fn request_lines(
        &self,
        view: &RequestView,
        thread: &Thread,
        phrase: Phrase,
        channel: String,
        card: Option<Value>,
    ) -> bool {
        let Phrase { text, files } = phrase;
        // While the words are not kept, a line of files keeps its card: the files are the person's, in their folder.
        let with_files = files.is_some();
        let kept = self.words_kept();
        let started = ms_of(&view.started_at);
        let ended = started + view.ms.unwrap_or(0).max(1);
        let said_by = view.origin.as_ref().and_then(|origin| origin.who.clone());
        let wrote_phrase = (kept || with_files)
            && self.keep(NewMessage {
                thread: thread.id.clone(),
                at: started,
                who: Some(Who::Person),
                text: if kept { text } else { String::new() },
                card: files,
                channel: Some(channel.clone()),
                device: Some(view.device.clone()),
                said_by,
                request: Some(view.id.clone()),
                ..NewMessage::default()
            });
        let answer = view.answer.as_deref().map(cut).filter(|answer| !answer.is_empty() && kept).unwrap_or_default();
        let wrote_answer = (!answer.is_empty() || card.is_some())
            && self.keep(NewMessage {
                thread: thread.id.clone(),
                at: ended,
                who: Some(Who::Character),
                text: answer,
                card,
                channel: Some(channel),
                device: Some(view.device.clone()),
                request: Some(view.id.clone()),
                ..NewMessage::default()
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
            if self.request_lines(view, &thread, Phrase { text, files: None }, channel_of(&origin).to_string(), None) {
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

    /// A work changed: a question it asks or its end goes into its chat as a line with its card.
    fn on_work(&self, id: &str, change: &str) {
        if change == "started" {
            self.alone_for_a_while(id);
            return;
        }
        if !line_of_change(change) {
            return;
        }
        let Some(work) = self.talk.works().get(id) else { return };
        self.claimed(id);
        // A work begun outside DuoWave, in its system by hand, is quiet unless watched (work-systems D1). An agent's own
        // timer's work is its news: only the outbox writes its line, when the agent may speak (hand check 05.12).
        if (work.outside && !work.watched) || super::ready::agent_source(&work).is_some() {
            return;
        }
        let Some(thread) = self.thread_of(&work.origin) else { return };
        let text = if self.words_kept() { line_of(&work, change) } else { String::new() };
        if self.keep(NewMessage {
            thread: thread.id.clone(),
            at: now_ms(),
            who: Some(Who::Character),
            text,
            card: Some(work_card(&work)),
            ..NewMessage::default()
        }) {
            self.changed(&thread.id);
        }
    }

    /// A person's reply from an agent's card (docs/plans/own-agent/result-cards.md, «Taps and replies»), as a request
    /// is written: their line with the tapped words («Сеансы · «Тихий берег»») in the card's chat, and the answer's
    /// line, which carries the card of the work the reply began (`next`): the new work stands at the bottom at once.
    pub fn card_reply(&self, origin: &Origin, work: &Work, text: &str, answer: &str, next: Option<&Work>) {
        let Some(thread) = self.thread_of(&work.origin) else { return };
        if let Some(next) = next {
            self.claimed(&next.id);
        }
        let kept = self.words_kept();
        let at = now_ms();
        let channel = channel_of(origin).to_string();
        let said = kept
            && self.keep(NewMessage {
                thread: thread.id.clone(),
                at,
                who: Some(Who::Person),
                text: cut(text),
                channel: Some(channel.clone()),
                device: Some(origin.device.clone()),
                // The household's voice is anyone in the room, not a name: the line shows only where it was said.
                said_by: origin.who.clone().filter(|_| !origin.household),
                ..NewMessage::default()
            });
        let card = next.map(work_card);
        let answer = if kept { cut(answer) } else { String::new() };
        let answered = (!answer.is_empty() || card.is_some())
            && self.keep(NewMessage {
                thread: thread.id.clone(),
                at: at + 1,
                who: Some(Who::Character),
                text: answer,
                card,
                channel: Some(channel),
                device: Some(origin.device.clone()),
                ..NewMessage::default()
            });
        if said || answered {
            self.changed(&thread.id);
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
            if (work.outside && !work.watched) || super::ready::agent_source(&work).is_some() {
                return;
            }
            if threads::work_lines(&chat.db, &id).map(|lines| !lines.is_empty()).unwrap_or(true) {
                return;
            }
            let Some(thread) = chat.thread_of(&work.origin) else { return };
            let text = if chat.words_kept() { work.title.clone() } else { String::new() };
            if chat.keep(NewMessage {
                thread: thread.id.clone(),
                at: work.started_at,
                who: Some(Who::Character),
                text,
                card: Some(work_card(&work)),
                ..NewMessage::default()
            }) {
                chat.changed(&thread.id);
            }
        });
    }

    fn claimed(&self, id: &str) {
        locked(&self.alone).remove(id);
    }

    /// Keeps a line; whether it is new.
    fn keep(&self, line: NewMessage) -> bool {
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
        return crate::tr!("Разговор без дел.");
    }
    titles.into_iter().map(|title| format!("{title}.")).collect::<Vec<_>>().join(" ")
}

/// Whether a request of the journal is the character's talk: said or typed (not our own speech), not cancelled, not
/// Alice's answer, and not a Турбо's phrase thought on its hub (the hub writes it).
fn worth_a_line(view: &RequestView) -> bool {
    view.kind != RequestKind::Say
        && view.status != RequestStatus::Cancelled
        && view.thought_in.is_none()
        && view.executor.as_deref() != Some("yandex")
}

/// The words of a work's change: its question, or its end. A finished work says its summary: the line of its end is
/// made to be said aloud («…: готово. {summary} Подробности в пульте. Рассказать подробнее?»), and in the chat its card
/// is right under it (hand check 46).
fn line_of(work: &Work, change: &str) -> String {
    if change == "asks" {
        if let Some(question) = &work.question {
            return cut(&question.text);
        }
    }
    let summary = work.result.as_ref().and_then(|result| result.summary.as_deref()).map(str::trim);
    match &work.result {
        _ if work.state == WorkState::Done && summary.is_some_and(|summary| !summary.is_empty()) => {
            cut(summary.unwrap_or_default())
        }
        _ if work.state == WorkState::Done => crate::tr!("Готово: {title}.", title = work.title),
        Some(result) if !result.line.trim().is_empty() => cut(&result.line),
        _ => match work.state {
            WorkState::Failed | WorkState::Interrupted => crate::tr!("Не получилось: {title}.", title = work.title),
            WorkState::Stopped => crate::tr!("Остановлено: {title}.", title = work.title),
            _ => crate::tr!("Готово: {title}.", title = work.title),
        },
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
    ApiError::internal(crate::tr!("Чат не прочитался."))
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
                end: None,
                summary: None,
                data: None,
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

    #[test]
    fn projects_are_named_said_and_kept_apart() {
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
        chat.delete_project(&anna, &moving.id).unwrap();
        assert!(chat.thread_for(&anna, Some(&moving.id)).is_err());
    }

    #[test]
    fn with_the_memory_paused_only_the_cards_are_kept() {
        // The service without a memory keeps words: the pause is the memory's (its tests cover `writing`).
        let chat = chat();
        assert!(chat.words_kept());
        assert_eq!(channel_of(&Origin::computer(Activator::Text)), "computer");
        assert_eq!(channel_of(&Origin::station("kitchen", true)), "speaker");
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
