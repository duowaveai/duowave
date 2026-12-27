//! Results (docs/plans/task-threads.md, section 5): what tasks made and what a person kept of a chat. Each is a row of
//! `talk_results`, its versions rows of `talk_result_versions` (migration 0035). What a card, a window and an answer hold
//! stands beside the base, in `DATA_DIR/results/<id>/<version>/`. A file and a page stand on the history of files
//! (`files`, docs/plans/file-marks.md, section 7): a result names its file (`file`), its version the file's
//! (`file_version`), and the bytes are the history's.
//!
//! - **By itself** a result is what a task left (`made`, `card`, `ended`): its files and pages, the cards and windows it
//!   showed, the things it built, its branch. **By a tap** it is an answer of the chat (`keep`).
//! - **Shown in the chat** (`show`, docs/plans/show-in-chat.md): a picture, a sound, a film, a file. It stands apart
//!   (`shown`), under «Из чата», until a person moves it to «Основное» or a task changes it, and only `shown_keep_gb` of
//!   them are kept (`keep_within`).
//! - **The same thing changed is a new version, not a new result:** the same address, draft or card; in one task the
//!   same name; else the result the person's words pointed at (`Origin.about`). One run makes one version: what it shows
//!   again takes the place of what it showed before.
//! - **What has a home of its own keeps it:** a draft of the Workshop, a skill, a branch have a row and no copy.
//! - **A page is all its files** (`page_parts`): they are not results beside it.
//! - **A file stays the person's.** Its versions are beside it, so a later change does not lose the one before. Nothing
//!   here deletes a file in a person's folder; «Вернуть эту» writes the old bytes back only after the ones in place are
//!   kept as a version. A file of the person's own folder is changed in a working copy (`files/lend.rs`): the changed one
//!   is the next version of the same result, and waits for their press.
//! - **Limits:** `VERSIONS` in the list; how many of them have their bytes is the history's to say, and one without them
//!   opens from where it lies while it is the newest. A station keeps rows alone (`root` none), the last `STATION_KEPT`
//!   of a month.
//! - **Found** by the home's search (`results:<id>`, search_sources.rs): its row is written with each change.
//! - **Rule 4:** each change is the event `result.change`; the tables hold only what is now.

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};

use regex::Regex;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row, ToSql};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::attach::{Place, TalkFiles};
use super::given::Piece;
use super::origin::About;
use super::result_shots::Shots;
use super::result_view::{look_of, Look};
use super::search_sources::RESULTS;
use super::threads::{self, Message, Thread, ThreadKind, EVERYONE, HOUSEHOLD};
use super::works::{made, Made, Work};
use crate::core::events::{EventBus, GatewayEvent};
use crate::course::{self, kinds, Event, How};
use crate::files::{self, Copied, History, No, Step};
use crate::search::index;
use crate::storage::Db;
use crate::utils::ids::random_hex;
use crate::utils::preview;
use crate::utils::time::now_ms;

/// A page: an HTML file with the files it is made of.
pub const PAGE: &str = "page";
/// A connection's window: its page and the data it was given.
pub const WINDOW: &str = "window";
/// An answer of the chat, kept by a tap.
pub const MESSAGE: &str = "message";
/// What a thing kept of a chat's line is the same by (`Of.id`): this and the line's id.
const LINE: &str = "line:";

/// Versions of one result, at most: the oldest go first, never the newest.
pub const VERSIONS: usize = 20;
/// A thing up to this is read for the home's search, in bytes: a bigger one is found by its name and its words.
const READ_MAX: u64 = 2 * 1024 * 1024;
/// The files of a page, at most.
const PAGE_FILES: usize = 300;
/// How deep a page's folder is read.
const PAGE_DEPTH: usize = 8;
/// The files one run leaves that become results by themselves, at most; the rest stay in their folder.
const RUN_FILES: usize = 20;
/// A removed result waits this long for «Вернуть» before its copies go.
const REMOVED_KEPT_MS: u64 = 12 * 3600 * 1000;
/// What a station keeps.
const STATION_KEPT: i64 = 60;
const STATION_KEPT_MS: u64 = 31 * 24 * 3600 * 1000;
/// A title at most, in characters.
pub const TITLE_CHARS: usize = 120;
/// What was asked of a version, at most, in characters.
const WORDS_CHARS: usize = 200;
/// The files a card, a window and an answer are kept in.
const CARD_FILE: &str = "card.json";
const WINDOW_PAGE: &str = "page.html";
const WINDOW_FILE: &str = "window.json";
const TEXT_FILE: &str = "text.md";
/// Files made to be looked at. One a run left becomes a result by itself only when it is of these: a program's parts
/// stay in their folder. A file its agent names in a card is one whatever it is.
const LOOKED_AT: &[&str] = &[
    "html", "htm", "pdf", "doc", "docx", "rtf", "odt", "pages", "xls", "xlsx", "ods", "csv", "tsv", "numbers", "ppt",
    "pptx", "odp", "key", "epub", "md", "txt", "png", "jpg", "jpeg", "webp", "gif", "heic", "svg", "mp3", "m4a", "wav",
    "ogg", "mp4", "mov", "webm", "zip", "ics",
];
/// What a page is made of: these are the page's, never results beside it. A document it only links to is both.
const PAGE_PARTS: &[&str] = &[
    "css", "js", "mjs", "json", "map", "svg", "png", "jpg", "jpeg", "webp", "gif", "avif", "ico", "woff", "woff2",
    "ttf", "otf", "mp3", "m4a", "wav", "ogg", "mp4", "webm",
];

/// Whether a thing of this kind is kept by us: its versions have copies.
fn kept_here(kind: &str) -> bool {
    matches!(kind, made::FILE | made::CARD | PAGE | WINDOW | MESSAGE)
}

/// Whether a result of this kind is a file somewhere in the home's folders.
pub fn is_file(kind: &str) -> bool {
    matches!(kind, made::FILE | PAGE)
}

/// Whether a result of this kind waits for its person's «Выполнено»: a file, a page, a thing that was built. A card, a
/// connection's window and an answer are read where they stand, and looking at them is enough.
pub fn is_to_check(kind: &str) -> bool {
    !matches!(kind, made::CARD | WINDOW | MESSAGE)
}

/// Kinds that are one thing whatever they are read as at the time: a draft of the Workshop.
fn sort_of(kind: &str) -> &str {
    if made::is_draft(kind) {
        made::DRAFT
    } else {
        kind
    }
}

fn is_page(name: &str) -> bool {
    matches!(extension(name).as_str(), "html" | "htm")
}

fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default()
}

/// A name without its extension.
fn stem(name: &str) -> &str {
    name.rsplit_once('.').map(|(stem, _)| stem).filter(|stem| !stem.is_empty()).unwrap_or(name)
}

/// A file's name in its address.
pub fn name_in(address: &str) -> &str {
    address.rsplit('/').next().unwrap_or(address)
}

/// A result as its row has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub owner: String,
    pub thread: Option<String>,
    pub task: Option<String>,
    /// The work that made its newest version.
    pub work: Option<String>,
    /// The system or the executor that made it, or `person-<id>` who kept it.
    pub made_by: Option<String>,
    pub of: Of,
    pub version: u32,
    pub seen: Vec<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub removed_at: Option<u64>,
    /// Shown in the chat, and not moved to «Основное».
    pub shown: bool,
    /// Its file in the history of files; none: it is not one, or a station keeps rows alone.
    pub file: Option<String>,
}

impl Kept {
    /// Whether this person has opened its newest version. One made before the results were kept is no news for anyone.
    pub fn seen_by(&self, who: &str) -> bool {
        self.seen.iter().any(|seen| seen == who || seen == EVERYONE)
    }

    /// Whether this person sees it: it came from a chat of theirs, or of the home's.
    pub fn shown_to(&self, who: &str) -> bool {
        self.owner == who || self.owner == HOUSEHOLD
    }
}

/// What a result is the same thing by (`talk_results.ref`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Of {
    /// A file's address, a draft's id, the work whose card it is, `line:<id>` of the chat.
    pub id: String,
    /// Where a window or a card came from, for people: the server's or the app's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// A person named it: what changes it later leaves the name.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
}

/// A version of a result.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    #[serde(skip)]
    pub result: String,
    pub version: u32,
    pub at: u64,
    /// What was asked of it, the person's words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// The file its copy begins with; none: no copy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub bytes: u64,
    /// The SHA-256 of its file, of a page the one of the list of its files: whoever has the same has this version. It
    /// comes a moment after the version, and stays when our copy goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// A picture's size, in pixels, as it is to be seen.
    #[serde(skip)]
    pub size: Option<(u32, u32)>,
    /// Which version of its file it is.
    #[serde(skip)]
    pub file_version: Option<u32>,
}

/// A thing to show in the chat (`Results::show`).
#[derive(Debug, Clone, PartialEq)]
pub enum Showing {
    /// A result that is there already: it is shown as it is.
    Result(String),
    /// A file of the home's folders, by its address.
    File { address: String, title: Option<String> },
    /// What a tool gave (talk/given.rs): the file it is held in, its id and its name.
    Piece { id: String, place: PathBuf, name: String, title: Option<String>, from: Option<String> },
}

/// A connection's window as it is kept: its page and what it was given.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub page: String,
    /// The server and the tool with their titles, the arguments, the result, whether the tool only reads.
    pub data: Value,
    /// The server's name for people.
    pub from: Option<String>,
}

/// The windows of connections' tools (crates/duowave-apps, mcp/mcp_views.rs): what an open one holds.
pub trait Windows: Send + Sync {
    fn shown(&self, view: &str) -> Option<Shown>;
}

/// What a version holds, before it is written.
enum Content {
    /// Copied from the disk: each file's place and its name in the copy; the copy begins with the first.
    Files(Vec<(PathBuf, String)>),
    /// Written as they are.
    Texts(Vec<(&'static str, String)>),
    /// No copy: the thing has a home of its own, it is too big, or this is a station.
    Nothing,
}

impl Content {
    fn name(&self) -> Option<String> {
        match self {
            Content::Files(files) => files.first().map(|(_, name)| name.clone()),
            Content::Texts(texts) => texts.first().map(|(name, _)| name.to_string()),
            Content::Nothing => None,
        }
    }
}

/// A thing of a run as it comes to the store.
struct Coming<'a> {
    kind: &'a str,
    of: Of,
    title: String,
    content: Content,
    work: &'a Work,
    /// The working copy it was saved over: the thing is the file the copy is of.
    copy: Option<Copied>,
}

/// Who changes a result.
enum By<'a> {
    /// A run of a task: the hub saw it.
    Task(&'a Work),
    /// A person's tap.
    Person(&'a str),
    /// The file was changed in its folder, by its own program.
    Hand,
}

impl By<'_> {
    fn who(&self) -> String {
        match self {
            By::Task(work) => course::agent(work.system.as_deref().unwrap_or(&work.executor)),
            By::Person(who) => course::person(who),
            By::Hand => course::HOUSEHOLD.into(),
        }
    }

    fn work(&self) -> Option<&Work> {
        match self {
            By::Task(work) => Some(work),
            _ => None,
        }
    }

    /// Whoever made a version has seen it.
    fn seen(&self) -> Vec<String> {
        match self {
            By::Person(who) => vec![who.to_string()],
            _ => Vec::new(),
        }
    }
}

/// The results of the home.
pub struct Results {
    db: Arc<Db>,
    events: EventBus,
    /// What files were (files/mod.rs).
    history: Arc<History>,
    /// `DATA_DIR/results`; none: rows alone (a station).
    root: Option<PathBuf>,
    files: OnceLock<Arc<dyn TalkFiles>>,
    windows: OnceLock<Arc<dyn Windows>>,
    /// How much of what was shown in the chat is kept (shown.rs).
    pub(super) shown_limit: OnceLock<super::shown::ShownLimit>,
    /// The small pictures being taken (result_shots.rs).
    pub(super) shots: Shots,
    /// One change at a time: two calls about one thing never make two results of it.
    writing: Mutex<()>,
}

const COLUMNS: &str =
    "id, kind, title, owner, thread, task, work, made_by, ref, version, seen, created_at, updated_at, \
                       removed_at, shown, file";
const VERSION_COLUMNS: &str = "result, version, at, words, work, task, name, bytes, wide, high, file_version";
/// The same as they are read: the name and the size of a file's version are the history's, while its bytes are there.
static VERSION_READ: LazyLock<String> = LazyLock::new(|| {
    let of_file = |column: &str| {
        format!(
            "CASE WHEN v.file_version IS NULL THEN v.{column} ELSE (
                 SELECT h.{column} FROM talk_results r JOIN file_history_versions h ON h.file = r.file
                 WHERE r.id = v.result AND h.version = v.file_version AND h.kept IS NOT NULL) END"
        )
    };
    let (name, bytes) = (of_file("name"), of_file("bytes"));
    format!(
        "SELECT v.result, v.version, v.at, v.words, v.work, v.task, {name}, COALESCE({bytes}, 0), v.wide, v.high,
             v.file_version, (SELECT h.hash FROM talk_results r JOIN file_history_versions h ON h.file = r.file
                 WHERE r.id = v.result AND h.version = v.file_version) FROM talk_result_versions v"
    )
});

fn ms(row: &Row, at: usize) -> rusqlite::Result<u64> {
    row.get::<_, i64>(at).map(|value| value.max(0) as u64)
}

fn kept_of(row: &Row) -> rusqlite::Result<Kept> {
    Ok(Kept {
        id: row.get(0)?,
        kind: row.get(1)?,
        title: row.get(2)?,
        owner: row.get(3)?,
        thread: row.get(4)?,
        task: row.get(5)?,
        work: row.get(6)?,
        made_by: row.get(7)?,
        of: serde_json::from_str(&row.get::<_, String>(8)?).unwrap_or_default(),
        version: row.get(9)?,
        seen: serde_json::from_str(&row.get::<_, String>(10)?).unwrap_or_default(),
        created_at: ms(row, 11)?,
        updated_at: ms(row, 12)?,
        removed_at: row.get::<_, Option<i64>>(13)?.map(|at| at.max(0) as u64),
        shown: row.get(14)?,
        file: row.get(15)?,
    })
}

fn version_of(row: &Row) -> rusqlite::Result<Version> {
    Ok(Version {
        result: row.get(0)?,
        version: row.get(1)?,
        at: ms(row, 2)?,
        words: row.get(3)?,
        work: row.get(4)?,
        task: row.get(5)?,
        name: row.get(6)?,
        bytes: ms(row, 7)?,
        size: row.get::<_, Option<u32>>(8)?.zip(row.get::<_, Option<u32>>(9)?),
        file_version: row.get(10)?,
        hash: row.get(11)?,
    })
}

/// Whose results a list shows.
#[derive(Debug, Clone, Copy)]
pub enum Whose<'a> {
    /// Of one chat: a project's.
    Thread(&'a str),
    /// Of every chat this person sees: their own and the home's.
    Person(&'a str),
}

/// Which of them it asks for.
#[derive(Debug, Clone, Default)]
pub struct Asked {
    /// Of these kinds; empty: any.
    pub kinds: Vec<String>,
    /// Only what was shown in the chat, or all but that; none: both.
    pub shown: Option<bool>,
    /// Changed before this moment, ms since the epoch: the next page.
    pub before: Option<u64>,
    pub limit: usize,
}

impl Results {
    /// `history`: what files were; its folder has the results' own beside it.
    pub fn new(db: Arc<Db>, events: EventBus, history: Arc<History>) -> Arc<Results> {
        let root = history.data().map(|data| data.join("results"));
        let (files, windows, shown_limit) = (OnceLock::new(), OnceLock::new(), OnceLock::new());
        let (shots, writing) = (Shots::default(), Mutex::new(()));
        Arc::new(Results { db, events, history, root, files, windows, shown_limit, shots, writing })
    }

    /// The history of the files.
    pub fn history(&self) -> &Arc<History> {
        &self.history
    }

    /// The files' floor: where a made file lies.
    pub fn set_files(&self, files: Arc<dyn TalkFiles>) {
        let _ = self.files.set(files);
    }

    /// The connections' windows: what an open one holds.
    pub fn set_windows(&self, windows: Arc<dyn Windows>) {
        let _ = self.windows.set(windows);
    }

    pub(super) fn writing(&self) -> MutexGuard<'_, ()> {
        self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Where a file of this address lies now.
    fn place(&self, address: &str) -> Option<PathBuf> {
        self.files.get()?.file_at(address)
    }

    /// Where a file of the home's folders lies.
    pub fn place_of(&self, address: &str) -> Option<PathBuf> {
        self.place(address).filter(|place| place.is_file())
    }

    /// Where a file of this address goes: its place, also when nothing lies there now.
    pub(super) fn goes_to(&self, address: &str) -> Option<PathBuf> {
        self.place(address).or_else(|| self.files.get()?.place_for(address))
    }

    pub(super) fn address_at(&self, place: &Path) -> Option<String> {
        self.files.get()?.address_at(place)
    }

    /// What a press writes of itself, to the event log.
    pub(super) fn course(&self) -> &course::CourseLog {
        self.db.course()
    }

    /// The versions a file got with no result of them become this result's: what its person had changed there.
    pub(super) fn found_changed(&self, known: &Kept, place: &Path) {
        let content = self.copied(parts_of(&known.kind, &known.of.id, place));
        self.next(known.clone(), content, &By::Hand, None, "version");
    }

    // ───────── What a task leaves ─────────

    /// A thing a run made or changed: a file, a draft, a skill, a branch. Its card comes by `card`.
    pub fn made(&self, work: &Work, thing: &Made) {
        let _one = self.writing();
        match thing.kind.as_str() {
            made::CARD => {}
            made::FILE => self.file_left(work, thing),
            kind => {
                let of = Of { id: thing.id.clone(), ..Of::default() };
                self.come(Coming { kind, of, title: thing.title.clone(), content: Content::Nothing, work, copy: None });
            }
        }
    }

    /// A thing a connection's tool gave to a run, held at `place` till now: the run's as a file it made.
    pub fn gave(&self, work: &Work, piece: &Piece, place: &Path) {
        let content = self.copied(vec![(place.to_path_buf(), piece.name.clone())]);
        if content.name().is_none() {
            return;
        }
        let _one = self.writing();
        let of = Of { id: format!("given/{}/{}", piece.id, piece.name), from: piece.from.clone(), named: false };
        self.come(Coming { kind: made::FILE, of, title: stem(&piece.name).into(), content, work, copy: None });
    }

    /// The card or the window a run shows now, and the file it names there.
    pub fn card(&self, work: &Work) {
        let _one = self.writing();
        let Some(card) = &work.card else { return };
        if let Some(file) = card.parts.get("file") {
            let field = |name: &str| file.get(name).and_then(Value::as_str).unwrap_or_default();
            if field("address").starts_with("files/") {
                self.file(work, field("address"), field("title"));
            }
            // A card that only hands a file over is that file.
            if card.view.is_none() && only_a_file(&card.parts) {
                return;
            }
        }
        let window = card.view.as_deref().and_then(|view| self.windows.get()?.shown(view));
        let (kind, from, content) = match &window {
            Some(shown) => (WINDOW, shown.from.clone(), window_content(shown, &card.words)),
            None => (made::CARD, None, card_content(card.title.as_deref(), &card.parts, &card.words)),
        };
        let title = card.title.clone().unwrap_or_else(|| work.title.clone());
        let content = if self.root.is_some() { content } else { Content::Nothing };
        self.come(Coming {
            kind,
            of: Of { id: work.id.clone(), from, named: false },
            title,
            content,
            work,
            copy: None,
        });
    }

    /// A run ended: its files as they are now. What it wrote again after it had named them is in this run's version.
    pub fn ended(&self, work: &Work) {
        let _one = self.writing();
        for thing in work.made.iter().filter(|thing| thing.kind == made::FILE) {
            self.file_left(work, thing);
        }
        self.copies_saved(work);
    }

    /// A working copy a run wrote over and named nowhere is the next version of its file all the same.
    fn copies_saved(&self, work: &Work) {
        for copy in self.history.changed_copies(&step_key(work)) {
            self.saved_over(work, copy, "");
        }
    }

    /// Before a run: the files of the folder it comes to are set aside, so what it changes has a version before it.
    pub fn run_comes(&self, work: &Work, place: &Place) {
        let Some((folder, address)) = self.files.get().and_then(|files| files.folder_at(place)) else { return };
        let of = |about: &About| self.get(&about.result).map(|kept| kept.of.id);
        let meant: Vec<String> = pointed_things(work).filter_map(of).collect();
        self.history.before(&step_key(work), &address, &folder, &meant);
    }

    /// A run is over, however it ended: what it changed in its folders is one step of their files' history, those it
    /// named nowhere too, and its working copies are nobody's.
    pub fn run_over(&self, work: &Work) {
        let _one = self.writing();
        self.copies_saved(work);
        let key = step_key(work);
        let kept = |version: Version| self.get(&version.result).filter(|kept| kept.kind == PAGE);
        let pages = self.of_works(std::slice::from_ref(&work.id)).into_iter().filter_map(kept);
        let inside = pages.flat_map(|page| self.addresses_of(&page.of.id).into_iter().skip(1)).collect();
        let label = label(self.thread_of(work).as_ref(), Some(&work.task));
        self.history.after(&key, &run_step(work, label), &inside);
        self.history.given_back(&key);
    }

    /// A file as a run gets it: where it lies in DuoWave's own folders, which its agent sees and changes in place; a
    /// working copy of one in a folder of the person's own, and of what came to the chat (docs/plans/file-marks.md,
    /// section 10). None: there is nothing to give.
    pub fn file_for(&self, work: &Work, known: &Kept) -> Option<PathBuf> {
        let files = self.files.get().filter(|_| is_file(&known.kind))?;
        let key = step_key(work);
        match self.place_of(&known.of.id) {
            Some(place) if !changed_in_a_copy(&known.of.id) => Some(place),
            Some(place) => {
                self.history.lend(&known.of.id, &place, &files.copies_folder()?, Some(&key), self.waits(known))
            }
            None => {
                let version = self.version(&known.id, known.version)?.file_version?;
                self.history.lend_kept(known.file.as_deref()?, version, &files.copies_folder()?, Some(&key))
            }
        }
    }

    /// The same of a file by its path on this computer; none: it is given as it is.
    pub fn copy_for(&self, work: &Work, place: &Path) -> Option<PathBuf> {
        let files = self.files.get()?;
        let address = files.address_at(place).filter(|address| changed_in_a_copy(address))?;
        let owner = self.thread_of(work).map_or_else(|| HOUSEHOLD.to_string(), |thread| thread.owner);
        let file = self.history.of_address(&address);
        let of_file = "WHERE file = ?1 AND owner = ?2 AND removed_at IS NULL ORDER BY updated_at DESC LIMIT 1";
        let known = file.and_then(|file| self.rows(of_file, &[&file.id, &owner]).pop());
        let go_on = known.is_some_and(|known| self.waits(&known));
        self.history.lend(&address, place, &files.copies_folder()?, Some(&step_key(work)), go_on)
    }

    /// A task's words as its agent gets them: the files they name (`- <path>`, as `attach::brief_with` writes them) at
    /// the places it may change them. A file the words are about that lies where no agent looks is named too, under
    /// `head`.
    pub fn with_copies(&self, work: &Work, text: &str, head: &str) -> String {
        let mut lines: Vec<String> = Vec::new();
        for line in text.lines() {
            let copy = line.strip_prefix("- ").map(Path::new).filter(|place| place.is_absolute());
            match copy.and_then(|place| self.copy_for(work, place)) {
                Some(copy) => lines.push(format!("- {}", copy.display())),
                None => lines.push(line.to_string()),
            }
        }
        let mut about: Vec<Kept> = pointed_things(work).filter_map(|about| self.get(&about.result)).collect();
        about.dedup_by(|one, two| one.id == two.id);
        about.retain(|known| !of_its_own(&known.of.id));
        let named =
            about.iter().filter_map(|known| self.file_for(work, known)).map(|copy| format!("- {}", copy.display()));
        let named: Vec<String> = named.filter(|line| !lines.contains(line)).collect();
        if !named.is_empty() {
            lines.push(String::new());
            lines.push(head.to_string());
            lines.extend(named);
        }
        lines.join("\n")
    }

    /// What a run of an older version left (`older.rs`): results of the day it ended, no news for anyone.
    pub fn of_older(&self, work: &Work) {
        for thing in &work.made {
            self.made(work, thing);
        }
        self.card(work);
        let at = work.ended_at.unwrap_or(work.updated_at) as i64;
        self.write("UPDATE talk_result_versions SET at = ?2 WHERE work = ?1", &[&work.id, &at]);
        self.write(
            "UPDATE talk_results SET seen = json_array(?3), created_at = MIN(created_at, ?2), updated_at = ?2
             WHERE work = ?1",
            &[&work.id, &at, &EVERYONE],
        );
    }

    /// The files of a run that stand at its end as what it made, in a result or inside a page of its own.
    pub fn files_shown(&self, work: &Work) -> Vec<String> {
        let kept = |version: Version| self.get(&version.result).filter(|kept| is_file(&kept.kind));
        let results: Vec<Kept> = self.of_works(std::slice::from_ref(&work.id)).into_iter().filter_map(kept).collect();
        let mut shown: Vec<String> = results.iter().map(|kept| kept.of.id.clone()).collect();
        // A working copy is shown as the file it is of.
        let of_copy = |address: &str| {
            let copy = self.place(address).and_then(|place| self.history.copy_at(&place));
            copy.is_some_and(|copy| results.iter().any(|kept| kept.file.as_deref() == Some(copy.file.as_str())))
        };
        let files = work.made.iter().filter(|thing| thing.kind == made::FILE).map(|thing| &thing.id);
        shown.extend(files.filter(|address| self.part_of_a_page(work, address) || of_copy(address)).cloned());
        shown
    }

    /// Whether a file only served the run: nobody can look at it, and the run left something they can. The data and the
    /// script a page came of stay in the task's folder and are not told beside the page.
    pub fn only_served(&self, work: &Work, address: &str) -> bool {
        let result = |version: Version| self.get(&version.result).is_some_and(|kept| is_file(&kept.kind));
        !LOOKED_AT.contains(&extension(address).as_str())
            && self.of_works(std::slice::from_ref(&work.id)).into_iter().any(result)
    }

    /// A file a run left: a result when it is one to look at, and not a part of a page.
    fn file_left(&self, work: &Work, thing: &Made) {
        if let Some(copy) = self.place(&thing.id).and_then(|place| self.history.copy_at(&place)) {
            return self.saved_over(work, copy, &thing.title);
        }
        let known = self.of_thing(&thing.id).iter().any(|known| is_file(&known.kind) && known.removed_at.is_none());
        let of_run = || {
            let files = "WHERE work = ?1 AND kind IN ('file', 'page')";
            self.rows(files, &[&work.id]).len()
        };
        let looked_at = LOOKED_AT.contains(&extension(&thing.id).as_str());
        if known || (looked_at && !self.part_of_a_page(work, &thing.id) && of_run() < RUN_FILES) {
            self.file(work, &thing.id, &thing.title);
        }
    }

    /// A run saved over a working copy: what lies there is the next version of the file the copy is of. One it only read
    /// is no news, unless its agent shows it (`file`).
    fn saved_over(&self, work: &Work, copy: Copied, title: &str) {
        let name = copy.path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        if !self.history.is(&copy.file, copy.version, &[(copy.path.clone(), name)]) {
            self.copy_came(work, copy, title);
        }
    }

    /// A file of the person's own folder keeps its place, and the version waits for their press. What came to the chat or
    /// from a tool goes on where the copy lies: what was sent stays as it was sent.
    fn copy_came(&self, work: &Work, copy: Copied, title: &str) {
        let Some(mut file) = self.history.file(&copy.file) else { return };
        if !of_a_person(&file.address) {
            let here = self.files.get().and_then(|files| files.address_at(&copy.path));
            file.address = here.unwrap_or(file.address);
        }
        let name = name_in(&file.address).to_string();
        let title = Some(title.trim()).filter(|title| !title.is_empty() && *title != name).unwrap_or(stem(&name));
        let (title, kind) = (title.to_string(), if is_page(&name) { PAGE } else { made::FILE });
        let content = self.copied(vec![(copy.path.clone(), name)]);
        let of = Of { id: file.address, ..Of::default() };
        self.come(Coming { kind, of, title, content, work, copy: Some(copy) });
    }

    fn file(&self, work: &Work, address: &str, title: &str) {
        let name = name_in(address);
        let (kind, place) = (if is_page(name) { PAGE } else { made::FILE }, self.place(address));
        if let Some(copy) = place.as_deref().and_then(|place| self.history.copy_at(place)) {
            return self.copy_came(work, copy, title);
        }
        let parts = place.as_deref().map(|place| parts_of(kind, address, place)).unwrap_or_default();
        if kind == PAGE {
            self.fold_in(work, name, &parts);
        }
        let title = match title.trim() {
            title if !title.is_empty() && title != name => title.to_string(),
            // A page nobody named has a title of its own.
            _ => place.as_deref().filter(|_| kind == PAGE).and_then(page_title).unwrap_or_else(|| stem(name).into()),
        };
        let of = Of { id: address.to_string(), ..Of::default() };
        self.come(Coming { kind, of, title, content: self.copied(parts), work, copy: None });
    }

    /// The files as what a version holds; nothing on a station.
    fn copied(&self, parts: Vec<(PathBuf, String)>) -> Content {
        if parts.is_empty() || self.root.is_none() {
            return Content::Nothing;
        }
        Content::Files(parts)
    }

    /// Whether a file is a page's of the same run.
    fn part_of_a_page(&self, work: &Work, address: &str) -> bool {
        let Some(file) = self.place(address) else { return false };
        work.made
            .iter()
            .filter(|page| page.kind == made::FILE && page.id != address && is_page(&page.id))
            .filter(|page| holds(name_in(&page.id), name_in(address)))
            .filter_map(|page| self.place(&page.id).map(|place| parts_of(PAGE, &page.id, &place)))
            .any(|parts| parts.iter().any(|(part, _)| *part == file))
    }

    /// What this run left before the page it belongs to is the page's now.
    fn fold_in(&self, work: &Work, page: &str, parts: &[(PathBuf, String)]) {
        // It has no version somebody else made: only what it was before this run, at most.
        let before = "WHERE work = ?1 AND kind IN ('file', 'page') AND NOT EXISTS (
                 SELECT 1 FROM talk_result_versions v
                 WHERE v.result = talk_results.id AND v.version < talk_results.version AND v.at >= talk_results.created_at)";
        for known in self.rows(before, &[&work.id]) {
            let place = self.place(&known.of.id);
            let inside = place.is_some_and(|place| parts.iter().skip(1).any(|(part, _)| *part == place));
            if inside && holds(page, name_in(&known.of.id)) {
                self.erase(&known.id);
            }
        }
    }

    // ───────── What is shown in the chat ─────────

    /// A thing shown in a chat (docs/plans/show-in-chat.md, section 6): a result that is there already as it is, else a
    /// new one under «Из чата», kept with its bytes. `made`: whose tool gave it, in the event log. None: it is gone, or
    /// there is no copy to keep (a station).
    pub fn show(&self, thread: &Thread, task: Option<&str>, showing: &Showing) -> Option<Kept> {
        let _one = self.writing();
        let to_all = |known: &Kept| known.owner == thread.owner || known.owner == HOUSEHOLD;
        let (id, title, from, content) = match showing {
            Showing::Result(id) => {
                let known = self.get(id).filter(|known| known.removed_at.is_none())?;
                if to_all(&known) {
                    return Some(known);
                }
                // A person's own result shown in a chat others read: a copy of it, theirs to see.
                let version = self.version(&known.id, known.version)?;
                let files = self.files_of(&known, &version).filter(|_| is_file(&known.kind))?;
                // Of a home's folder it keeps its address, and with it the folder's rules: who may see it, and where.
                let of = match self.place(&known.of.id) {
                    Some(_) => known.of.id.clone(),
                    None => format!("shown/{}/{}", known.id, name_in(&known.of.id)),
                };
                (of, Some(known.title), known.of.from, self.copied(files))
            }
            Showing::File { address, title } => {
                if let Some(known) = self.of_file(address).filter(to_all) {
                    return Some(known);
                }
                let place = self.place(address).filter(|place| place.is_file())?;
                let kind = if is_page(name_in(address)) { PAGE } else { made::FILE };
                (address.clone(), title.clone(), None, self.copied(parts_of(kind, address, &place)))
            }
            Showing::Piece { id, place, name, title, from } => {
                let content = self.copied(vec![(place.clone(), name.clone())]);
                (format!("given/{id}/{name}"), title.clone(), from.clone(), content)
            }
        };
        if let Some(mut known) = self.of_thing(&id).into_iter().find(to_all) {
            if known.removed_at.take().is_some() {
                self.write_row(&known);
                self.told(&known, &By::Hand, "shown");
                self.changed(&known);
            }
            return Some(known);
        }
        // A file too big for a copy is opened from where it lies; what has no place of its own cannot be kept so.
        content.name().or_else(|| self.place(&id).filter(|_| self.root.is_some()).map(|_| String::new()))?;
        let name = name_in(&id).to_string();
        let title = title.map(|title| title.trim().to_string()).filter(|title| !title.is_empty());
        let now = now_ms();
        let kept = Kept {
            id: new_id(),
            kind: if is_page(&name) { PAGE } else { made::FILE }.into(),
            title: cut(&title.unwrap_or_else(|| stem(&name).into()), TITLE_CHARS),
            owner: thread.owner.clone(),
            thread: Some(thread.id.clone()),
            task: task.map(str::to_string),
            work: None,
            made_by: None,
            of: Of { id, from, named: false },
            version: 1,
            seen: vec![EVERYONE.into()],
            created_at: now,
            updated_at: now,
            removed_at: None,
            shown: true,
            file: None,
        };
        self.add(kept, content, &By::Hand, None)
    }

    /// «В результаты» on a shown thing: it stands in «Основное» from now on, and no limit takes it.
    pub fn keep_shown(&self, id: &str, who: &str) -> Option<Kept> {
        let _one = self.writing();
        let mut known = self.get(id).filter(|known| known.removed_at.is_none())?;
        if known.shown {
            known.shown = false;
            self.write_row(&known);
            self.told(&known, &By::Person(who), "kept");
            self.changed(&known);
        }
        Some(known)
    }

    /// The place all that was shown takes, in bytes.
    pub fn shown_bytes(&self) -> u64 {
        self.shown_sizes().into_iter().map(|(_, bytes)| bytes).sum()
    }

    /// The shown things with the bytes of their versions, the newest first.
    fn shown_sizes(&self) -> Vec<(String, u64)> {
        let read = self.db.with(|c| {
            let mut asked = c.prepare(
                "SELECT r.id, SUM(COALESCE(h.bytes, 0)) FROM talk_results r
                 LEFT JOIN talk_result_versions v ON v.result = r.id
                 LEFT JOIN file_history_versions h ON h.file = r.file AND h.version = v.file_version
                     AND h.kept IS NOT NULL
                 WHERE r.shown = 1 GROUP BY r.id ORDER BY r.updated_at DESC, r.id",
            )?;
            let rows = asked.query_map([], |row| Ok((row.get(0)?, ms(row, 1)?)))?;
            rows.collect::<rusqlite::Result<Vec<(String, u64)>>>()
        });
        read.unwrap_or_else(|error| {
            tracing::warn!(target: "results", "the shown things are not read: {error}");
            Vec::new()
        })
    }

    /// The shown things over `most` bytes, the oldest: they go first. The newest stays, whatever its size.
    fn over(&self, most: u64) -> Vec<(String, u64)> {
        let mut taken = 0;
        let mut over = Vec::new();
        for (at, (id, bytes)) in self.shown_sizes().into_iter().enumerate() {
            taken += bytes;
            if at > 0 && taken > most {
                over.push((id, bytes));
            }
        }
        over
    }

    /// How many bytes would go with this limit: said before a smaller one is chosen.
    pub fn would_go(&self, most: u64) -> u64 {
        self.over(most).into_iter().map(|(_, bytes)| bytes).sum()
    }

    /// The shown things kept within `most` bytes. «Основное» is neither counted nor touched. How many went.
    pub fn keep_within(&self, most: u64) -> usize {
        let _one = self.writing();
        let gone: Vec<Kept> = self.over(most).iter().filter_map(|(id, _)| self.get(id)).collect();
        for kept in &gone {
            self.erase(&kept.id);
            self.changed(kept);
        }
        gone.len()
    }

    // ───────── What a person does with a result ─────────

    /// «В результаты»: a line of a chat, kept by `who`; none for a line with nothing to keep.
    pub fn keep(&self, who: &str, thread: &Thread, line: &Message) -> Option<Kept> {
        let _one = self.writing();
        let of = format!("{LINE}{}", line.id);
        if let Some(known) = self.of_thing(&of).into_iter().next() {
            return if known.removed_at.is_some() { self.put_back(&known.id, who) } else { Some(known) };
        }
        let field = |name: &str| line.card.as_ref()?.get(name)?.as_str().map(str::to_string);
        let window = field("view").and_then(|view| self.windows.get()?.shown(&view));
        let parts = line.card.as_ref().and_then(|card| card.get("parts")).filter(|parts| parts.is_object());
        let named = field("title").filter(|title| !title.trim().is_empty());
        let text = line.text.trim();
        let words = field("text").unwrap_or_else(|| text.to_string());
        let (kind, title, from, content) = if let Some(shown) = &window {
            let title = named.or_else(|| field("tool")).or_else(|| shown.from.clone());
            (WINDOW, title, shown.from.clone(), window_content(shown, &words))
        } else if let Some(parts) = parts {
            (made::CARD, named.clone(), field("from"), card_content(named.as_deref(), parts, &words))
        } else if !text.is_empty() {
            (MESSAGE, None, None, Content::Texts(vec![(TEXT_FILE, text.to_string())]))
        } else {
            return None;
        };
        // Without a folder of ours an answer has nowhere to stay.
        self.root.as_ref()?;
        let now = now_ms();
        let kept = Kept {
            id: new_id(),
            kind: kind.into(),
            title: cut(&title.unwrap_or_else(|| first_words(text)), TITLE_CHARS),
            owner: thread.owner.clone(),
            thread: Some(thread.id.clone()),
            task: line.task.clone(),
            work: None,
            made_by: Some(course::person(who)),
            of: Of { id: of, from, named: false },
            version: 1,
            seen: vec![who.to_string()],
            created_at: now,
            updated_at: now,
            removed_at: None,
            shown: false,
            file: None,
        };
        self.add(kept, content, &By::Person(who), None)
    }

    /// What a kept window's tool answers now, asked by a person's tap (section 8).
    pub fn refreshed(&self, id: &str, who: &str, shown: &Shown, words: &str) -> Option<Kept> {
        let _one = self.writing();
        let known = self.get(id).filter(|known| known.kind == WINDOW)?;
        self.next(known, window_content(shown, words), &By::Person(who), None, "refreshed")
    }

    /// «Вернуть эту»: an old version becomes the newest. What was newest stays a version, and a file's own place gets
    /// the old bytes too: the next change begins from what the person sees. Bytes spoilt on the disk do not come back.
    pub fn restore(&self, id: &str, version: u32, who: &str) -> Result<Kept, No> {
        // Read whole for that, so before the store is held.
        if self.is_spoilt(id, version) {
            return Err(No::Spoilt);
        }
        let _one = self.writing();
        let known = self.settle(self.get(id).ok_or(No::Gone)?);
        if known.version == version {
            return Ok(known);
        }
        let old = self.version(id, version).filter(|old| old.name.is_some()).ok_or(No::Gone)?;
        let mut parts = self.files_of(&known, &old).ok_or(No::Gone)?;
        // One that waits for its person's word goes on waiting: the folder is not touched.
        if is_file(&known.kind) && !self.behind(&known) {
            let place = self.place(&known.of.id);
            match place.map(|place| self.history.lay(&parts, &place)) {
                Some(Ok(laid)) => parts = laid,
                Some(Err(error)) => {
                    let place = &known.of.id;
                    tracing::warn!(target: "results", "{id}: version {version} is not written back to {place}: {error}");
                }
                None => {}
            }
        }
        let said = crate::tr!(works::version_brought_back, version = version);
        self.next(known, Content::Files(parts), &By::Person(who), Some(said), "restored").ok_or(No::Gone)
    }

    fn is_spoilt(&self, id: &str, version: u32) -> bool {
        let file = self.get(id).and_then(|known| known.file);
        let held = self.version(id, version).and_then(|version| version.file_version);
        file.zip(held).is_some_and(|(file, held)| self.history.is_spoilt(&file, held))
    }

    pub fn rename(&self, id: &str, title: &str, who: &str) -> Option<Kept> {
        let _one = self.writing();
        let mut known = self.get(id)?;
        let title = cut(title, TITLE_CHARS);
        if title.is_empty() {
            return Some(known);
        }
        known.title = title;
        known.of.named = true;
        self.write_row(&known);
        self.told(&known, &By::Person(who), "renamed");
        Some(known)
    }

    /// «Убрать»: out of the lists at once, its copies go at night.
    pub fn remove(&self, id: &str, who: &str) -> Option<Kept> {
        let _one = self.writing();
        let mut known = self.get(id)?;
        known.removed_at = Some(now_ms());
        self.write_row(&known);
        self.told(&known, &By::Person(who), "removed");
        Some(known)
    }

    /// «Вернуть» after «Убрать».
    pub fn back(&self, id: &str, who: &str) -> Option<Kept> {
        let _one = self.writing();
        self.put_back(id, who)
    }

    fn put_back(&self, id: &str, who: &str) -> Option<Kept> {
        let mut known = self.get(id)?;
        known.removed_at = None;
        self.write_row(&known);
        self.told(&known, &By::Person(who), "back");
        Some(known)
    }

    /// A person opened its newest version.
    pub fn seen(&self, id: &str, who: &str) -> Option<Kept> {
        let _one = self.writing();
        let mut known = self.get(id)?;
        if !known.seen_by(who) {
            known.seen.push(who.to_string());
            self.write_row(&known);
            self.changed(&known);
        }
        Some(known)
    }

    /// A result as it is now, about to be opened with no run of its task going: what the person changed in the file by
    /// hand is a version too, and a thing made before the results were kept gets its first copy.
    pub fn settled(&self, id: &str) -> Option<Kept> {
        let _one = self.writing();
        self.get(id).map(|known| self.settle(known))
    }

    fn settle(&self, known: Kept) -> Kept {
        // While a newer version waits, what lies in the folder is the one before it: its person's press looks at it.
        let place = self.place(&known.of.id).filter(|_| is_file(&known.kind) && !self.behind(&known));
        let Some(place) = place else { return known };
        let content = self.copied(parts_of(&known.kind, &known.of.id, &place));
        let Some(last) = self.version(&known.id, known.version).filter(|_| content.name().is_some()) else {
            return known;
        };
        // Nobody knows what it was: it is what lies there.
        let seen = last.file_version.and_then(|version| self.history.version(known.file.as_deref()?, version));
        if last.name.is_none() && !seen.is_some_and(|version| version.is_known()) {
            self.replace(&known, &last, &content, &By::Hand);
            return known;
        }
        if self.holds_it(&known, &last, &content) {
            return known;
        }
        self.next(known.clone(), content, &By::Hand, None, "version").unwrap_or(known)
    }

    // ───────── The store ─────────

    /// A thing of a run comes: the next version of the one it is, or a new result.
    fn come(&self, coming: Coming) {
        let work = coming.work;
        let thread = self.thread_of(work);
        let owner = thread.as_ref().map_or_else(|| HOUSEHOLD.to_string(), |thread| thread.owner.clone());
        let title = cut(&coming.title, TITLE_CHARS);
        let Some(before) = self.same(&coming, &owner) else {
            let now = now_ms();
            let kept = Kept {
                id: new_id(),
                kind: coming.kind.into(),
                title,
                owner,
                thread: thread.map(|thread| thread.id),
                task: Some(work.task.clone()),
                work: Some(work.id.clone()),
                made_by: Some(work.system.clone().unwrap_or_else(|| work.executor.clone())),
                of: coming.of,
                version: 1,
                seen: Vec::new(),
                created_at: now,
                updated_at: now,
                removed_at: None,
                shown: false,
                file: coming.copy.as_ref().map(|copy| copy.file.clone()),
            };
            let kept = self.add(kept, coming.content, &By::Task(work), words_of(work));
            self.saved(work, kept.as_ref(), coming.copy.as_ref().map(|copy| copy.path.as_path()));
            return;
        };
        let mut known = before.clone();
        known.kind = coming.kind.into();
        if !known.of.named && !title.is_empty() {
            known.title = title;
        }
        // What an agent left elsewhere for a file of the person's own folder is that file's next version: it does not
        // move there. It goes on in the file that was left.
        let left = match &coming.content {
            Content::Files(parts)
                if coming.copy.is_none() && of_a_person(&known.of.id) && known.of.id != coming.of.id =>
            {
                parts.first().map(|(place, _)| place.clone())
            }
            _ => None,
        };
        if left.is_none() {
            known.of.id = coming.of.id;
        }
        let copy = left.or(coming.copy.as_ref().map(|copy| copy.path.clone()));
        known.of.from = coming.of.from.or(known.of.from);
        // What a task changed is the task's own from now on, not only a thing once shown.
        known.shown = false;
        let last = self.version(&known.id, known.version);
        // One run, one version: what it shows again stands in its place, when nobody has changed the file since.
        let newest = |last: &Version| {
            let file = known.file.as_deref().and_then(|file| self.history.file(file));
            file.is_none_or(|file| last.file_version == Some(file.head))
        };
        let same_run = last.as_ref().filter(|last| last.work.as_deref() == Some(work.id.as_str()) && newest(last));
        let unchanged = match (&coming.content, &last) {
            // Nothing to compare: the same run said the same thing again.
            (Content::Nothing, _) => same_run.is_some(),
            (content, Some(last)) => self.holds_it(&known, last, content),
            (_, None) => false,
        };
        match (unchanged, same_run) {
            (true, _) => {
                if known != before {
                    self.write_row(&known);
                    self.changed(&known);
                }
            }
            (false, Some(last)) => {
                self.replace(&known, last, &coming.content, &By::Task(work));
                (known.updated_at, known.seen, known.removed_at) = (now_ms(), Vec::new(), None);
                self.write_row(&known);
                self.indexed(&known.id);
                self.changed(&known);
            }
            (false, None) => {
                self.next(known, coming.content, &By::Task(work), words_of(work), "version");
            }
        }
        self.saved(work, self.get(&before.id).as_ref(), copy.as_deref());
    }

    /// What a run saved over a working copy is kept: the copy is of that version now, and the run goes on in it.
    fn saved(&self, work: &Work, kept: Option<&Kept>, copy: Option<&Path>) {
        let (Some(kept), Some(copy)) = (kept, copy) else { return };
        let version = self.version(&kept.id, kept.version).and_then(|version| version.file_version);
        if let (Some(file), Some(version)) = (&kept.file, version) {
            self.history.copy_is(copy, file, version, Some(&step_key(work)));
        }
    }

    /// The result a thing is, if it is one already. A thing of another person's chat is never this one's version.
    fn same(&self, coming: &Coming, owner: &str) -> Option<Kept> {
        let sort = sort_of(coming.kind);
        let of_file = |file: &str| {
            let tail = "WHERE file = ?1 AND owner = ?2 AND kind = ?3 AND removed_at IS NULL ORDER BY updated_at DESC";
            self.rows(tail, &[&file, &owner, &coming.kind]).into_iter().next()
        };
        // A working copy is of its own file, never of another of that name.
        if let Some(copy) = &coming.copy {
            return of_file(&copy.file);
        }
        let known = self.of_thing(&coming.of.id).into_iter().find(|known| sort_of(&known.kind) == sort);
        if let Some(known) = known.filter(|known| known.owner == owner) {
            return Some(known);
        }
        // Its person or an agent gave the file another name, and nothing lies under the old one.
        let place = self.place(&coming.of.id).filter(|_| is_file(coming.kind));
        let renamed = place.and_then(|place| self.history.renamed(&place, &|old| self.place(old).is_none()));
        if let Some(known) = renamed.and_then(|file| of_file(&file.id)) {
            return Some(known);
        }
        if !kept_here(coming.kind) {
            return None;
        }
        // What this very run made is another thing: two files of one name lie in two folders.
        let work = coming.work;
        let earlier = |known: &Kept| known.kind == coming.kind && known.work.as_deref() != Some(work.id.as_str());
        let (name, title) = (name_in(&coming.of.id).to_lowercase(), coming.title.trim().to_lowercase());
        let named = |known: &Kept| match coming.kind {
            made::FILE | PAGE => name_in(&known.of.id).to_lowercase() == name,
            _ => known.title.trim().to_lowercase() == title,
        };
        let of_task = self.rows("WHERE task = ?1 AND removed_at IS NULL ORDER BY updated_at DESC", &[&work.task]);
        of_task.into_iter().find(|known| earlier(known) && named(known)).or_else(|| {
            // A table made of a photo is a thing of its own: only a picture is the next version of a picture.
            let alike = |known: &Kept| !is_file(coming.kind) || one_sort(&known.of.id, &coming.of.id);
            self.get(&pointed_at(work)?.result).filter(earlier).filter(alike)
        })
    }

    /// Whether a version holds this very content.
    fn holds_it(&self, kept: &Kept, version: &Version, content: &Content) -> bool {
        if let Content::Files(parts) = content {
            let held = kept.file.as_deref().zip(version.file_version);
            return held.is_some_and(|(file, version)| self.history.is(file, version, parts));
        }
        let folder = self.folder(&version.result, version.version).filter(|_| version.name.is_some());
        let Some(held) = folder.as_deref().and_then(files_below) else { return false };
        match content {
            Content::Nothing | Content::Files(_) => false,
            Content::Texts(texts) => {
                held.len() == texts.len()
                    && texts.iter().all(|(name, text)| {
                        let copy = held.iter().find(|(_, held_as)| held_as == name);
                        copy.is_some_and(|(copy, _)| std::fs::read(copy).is_ok_and(|held| held == text.as_bytes()))
                    })
            }
        }
    }

    /// A new result with its first version; of a file that has a history already, with the versions there were.
    fn add(&self, mut kept: Kept, content: Content, by: &By, words: Option<String>) -> Option<Kept> {
        kept.version = 0;
        let what = if kept.shown { "shown" } else { "kept" };
        let versions = self.held(&mut kept, &content, by, words, what);
        let written = self.db.transaction(|t| {
            t.execute(
                &format!(
                    "INSERT INTO talk_results ({COLUMNS})
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, NULL, ?14, ?15)"
                ),
                params![
                    kept.id,
                    kept.kind,
                    kept.title,
                    kept.owner,
                    kept.thread,
                    kept.task,
                    kept.work,
                    kept.made_by,
                    json!(kept.of).to_string(),
                    kept.version,
                    json!(kept.seen).to_string(),
                    kept.created_at as i64,
                    kept.updated_at as i64,
                    kept.shown,
                    kept.file,
                ],
            )?;
            versions.iter().try_for_each(|version| insert_version(t, version))
        });
        self.written(written, kept, by, what)
    }

    /// The next version of a result.
    fn next(&self, mut kept: Kept, content: Content, by: &By, words: Option<String>, what: &str) -> Option<Kept> {
        let before = kept.version;
        (kept.updated_at, kept.seen, kept.removed_at) = (now_ms(), by.seen(), None);
        if let Some(work) = by.work() {
            kept.work = Some(work.id.clone());
        }
        let versions = self.held(&mut kept, &content, by, words, what);
        // The file has nothing new.
        if kept.version == before {
            return self.get(&kept.id);
        }
        let written = self.db.transaction(|t| {
            update_row(t, &kept)?;
            versions.iter().try_for_each(|version| insert_version(t, version))
        });
        let kept = self.written(written, kept, by, what)?;
        self.trim(&kept);
        Some(kept)
    }

    /// The next version with its content written, and before it those its file got with no result of them: what it was
    /// before a run, what was changed by hand. The result's number is the newest one's.
    fn held(&self, kept: &mut Kept, content: &Content, by: &By, words: Option<String>, what: &str) -> Vec<Version> {
        let version = |kept: &Kept| Version {
            result: kept.id.clone(),
            version: kept.version,
            at: kept.updated_at,
            words: words.clone(),
            work: by.work().map(|work| work.id.clone()),
            task: by.work().map(|work| work.task.clone()).or_else(|| kept.task.clone()),
            name: None,
            bytes: 0,
            hash: None,
            size: None,
            file_version: None,
        };
        if let Content::Files(parts) = content {
            if let Some(now) = self.keep_file(kept, parts, None, by, words.clone(), what) {
                kept.file = Some(now.file.clone());
                let (last, others) = self.known_of(kept, &now.file);
                let mut missed = self.history.versions(&now.file);
                missed.retain(|row| row.version > last && row.version <= now.version);
                missed.retain(|row| row.version == now.version || !others.contains(&row.version));
                missed.sort_by_key(|row| row.version);
                let mut all = Vec::new();
                for row in missed {
                    kept.version += 1;
                    let mut mine = version(kept);
                    if row.version != now.version {
                        (mine.at, mine.words, mine.work, mine.task) = (row.at, None, None, None);
                    }
                    (mine.name, mine.bytes, mine.file_version) = (Some(row.name.clone()), row.bytes, Some(row.version));
                    let first = self.history.open(&row.file, row.version).and_then(|parts| parts.into_iter().next());
                    let first = first.or_else(|| parts.first().filter(|_| row.version == now.version).cloned());
                    mine.size = first.and_then(|(file, _)| preview::size_of(&file));
                    all.push(mine);
                }
                return all;
            }
        }
        kept.version += 1;
        let mut mine = version(kept);
        if let Content::Texts(_) = content {
            mine.name = self.put(&kept.id, kept.version, content);
            mine.bytes = if mine.name.is_some() { self.size(&kept.id, kept.version) } else { 0 };
        }
        vec![mine]
    }

    /// The last version of a file this result has, or a result of another person's does; and those made in somebody
    /// else's task: what is theirs never becomes a version here.
    fn known_of(&self, kept: &Kept, file: &str) -> (u32, Vec<u32>) {
        let last = "SELECT COALESCE(MAX(v.file_version), 0) FROM talk_result_versions v
             JOIN talk_results r ON r.id = v.result WHERE r.id = ?1 OR (r.file = ?2 AND r.owner != ?3)";
        let last = self.db.with(|c| c.query_row(last, [&kept.id, file, &kept.owner], |row| row.get(0)));
        (last.unwrap_or_default(), self.history.made_under_others(file, self.label_of(kept).as_deref()))
    }

    /// The files of a result go to their history: the next version there, or `over` one of the same run.
    fn keep_file(
        &self,
        kept: &Kept,
        parts: &[(PathBuf, String)],
        over: Option<u32>,
        by: &By,
        words: Option<String>,
        what: &str,
    ) -> Option<files::Kept> {
        let place = self.place(&kept.of.id);
        let placed = place.is_some() && place.as_ref() == parts.first().map(|(place, _)| place);
        let step = self.step(kept, by, words, what);
        let coming = files::Coming { file: kept.file.as_deref(), address: &kept.of.id, parts, placed, over };
        self.history.keep(&coming, &step)
    }

    /// Who changed a result's file, as its history writes it.
    fn step(&self, kept: &Kept, by: &By, words: Option<String>, what: &str) -> Step {
        let label = self.label_of(kept);
        let step = match (by, what) {
            (By::Task(work), _) => return run_step(work, label).words(words),
            (_, "restored") => Step::new(files::what::RESTORED, by.who(), How::Said),
            (_, "shown") => Step::new(files::what::CAME, by.who(), How::Seen),
            _ => Step::hand(),
        };
        step.label(label).words(words)
    }

    /// Whose history a result's file is a part of: its project's, else its task's, else its chat's.
    pub(super) fn label_of(&self, kept: &Kept) -> Option<String> {
        let thread = kept.thread.as_deref().and_then(|id| threads::thread(&self.db, id).ok().flatten());
        label(thread.as_ref(), kept.task.as_deref())
    }

    /// Another content of the same version.
    fn replace(&self, kept: &Kept, version: &Version, content: &Content, by: &By) {
        self.drop_shot(&version.result, version.version);
        let (name, bytes, size, file) = match content {
            Content::Files(parts) => {
                let over = version.file_version;
                let now = self.keep_file(kept, parts, over, by, version.words.clone(), "version");
                let size = parts.first().and_then(|(file, _)| preview::size_of(file));
                let bytes = now.as_ref().map_or(0, |now| now.bytes);
                (content.name().filter(|_| now.is_some()), bytes, size, now)
            }
            _ => {
                let name = self.put(&version.result, version.version, content);
                let bytes = if name.is_some() { self.size(&version.result, version.version) } else { 0 };
                (name, bytes, None, None)
            }
        };
        let (wide, high) = size.unzip();
        let file_version = file.as_ref().map(|file| file.version);
        self.write(
            "UPDATE talk_result_versions SET at = ?3, name = ?4, bytes = ?5, wide = ?6, high = ?7, file_version = ?8
             WHERE result = ?1 AND version = ?2",
            params![version.result, version.version, now_ms() as i64, name, bytes as i64, wide, high, file_version],
        );
        if let Some(file) = file {
            self.write("UPDATE talk_results SET file = ?2 WHERE id = ?1", params![version.result, file.file]);
        }
        self.shots.wake();
    }

    fn written(&self, written: rusqlite::Result<()>, kept: Kept, by: &By, what: &str) -> Option<Kept> {
        if let Err(error) = written {
            tracing::warn!(target: "results", "{} «{}» is not kept: {error}", kept.kind, kept.title);
            if let Some(folder) = self.folder(&kept.id, kept.version) {
                let _ = std::fs::remove_dir_all(folder);
            }
            return None;
        }
        self.told(&kept, by, what);
        Some(kept)
    }

    /// The oldest versions over the limit go. The bytes of a file's are its history's.
    fn trim(&self, kept: &Kept) {
        let copied =
            self.versions(&kept.id).into_iter().filter(|version| kept.file.is_some() || version.name.is_some());
        for version in copied.skip(VERSIONS) {
            if let Some(folder) = self.folder(&kept.id, version.version) {
                let _ = std::fs::remove_dir_all(folder);
            }
            self.drop_shot(&kept.id, version.version);
            let gone = "DELETE FROM talk_result_versions WHERE result = ?1 AND version = ?2";
            self.write(gone, params![kept.id, version.version]);
        }
    }

    /// Writes a version's content; the file it begins with, or none when there is no copy.
    fn put(&self, id: &str, version: u32, content: &Content) -> Option<String> {
        let folder = self.folder(id, version)?;
        let new = folder.with_file_name(format!(".new-{}", random_hex(4)));
        let written = (|| -> std::io::Result<()> {
            if content.name().is_some() {
                std::fs::create_dir_all(&new)?;
            }
            match content {
                Content::Texts(texts) => {
                    for (name, text) in texts {
                        std::fs::write(new.join(name), text)?;
                    }
                }
                Content::Nothing | Content::Files(_) => {}
            }
            if folder.exists() {
                std::fs::remove_dir_all(&folder)?;
            }
            if new.exists() {
                std::fs::rename(&new, &folder)?;
            }
            Ok(())
        })();
        if let Err(error) = written {
            tracing::warn!(target: "results", "{id}: version {version} has no copy: {error}");
            let _ = std::fs::remove_dir_all(&new);
            return None;
        }
        content.name()
    }

    fn size(&self, id: &str, version: u32) -> u64 {
        let files = self.folder(id, version).as_deref().and_then(files_below).unwrap_or_default();
        files.iter().filter_map(|(file, _)| std::fs::metadata(file).ok()).map(|meta| meta.len()).sum()
    }

    pub(super) fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Where a version's card, page of a window or text stands; none on a station. Not a promise that there is one: a
    /// file's versions are in its history.
    pub(super) fn folder(&self, id: &str, version: u32) -> Option<PathBuf> {
        self.root.as_ref().filter(|_| whole_id(id)).map(|root| root.join(id).join(version.to_string()))
    }

    // ───────── Reading ─────────

    /// Each kept card's file, whatever its version: read once, as the hub starts.
    pub fn each_card(&self, mut read: impl FnMut(&str)) -> std::io::Result<()> {
        let Some(root) = self.root.as_ref().filter(|root| root.is_dir()) else { return Ok(()) };
        for result in std::fs::read_dir(root)? {
            let result = result?.path();
            if !result.is_dir() {
                continue;
            }
            for version in std::fs::read_dir(&result)? {
                match std::fs::read_to_string(version?.path().join(CARD_FILE)) {
                    Ok(card) => read(&card),
                    // A file's result, a window's, or no version's folder at all.
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(())
    }

    fn rows(&self, tail: &str, values: &[&dyn ToSql]) -> Vec<Kept> {
        let read = self.db.with(|c| {
            let mut statement = c.prepare(&format!("SELECT {COLUMNS} FROM talk_results {tail}"))?;
            let rows = statement.query_map(values, kept_of)?;
            rows.collect::<rusqlite::Result<Vec<Kept>>>()
        });
        read.unwrap_or_else(|error| {
            tracing::warn!(target: "results", "the results are not read: {error}");
            Vec::new()
        })
    }

    fn version_rows(&self, tail: &str, values: &[&dyn ToSql]) -> Vec<Version> {
        let read = self.db.with(|c| {
            let mut statement = c.prepare(&format!("{} {tail}", *VERSION_READ))?;
            let rows = statement.query_map(values, version_of)?;
            rows.collect::<rusqlite::Result<Vec<Version>>>()
        });
        read.unwrap_or_else(|error| {
            tracing::warn!(target: "results", "the versions are not read: {error}");
            Vec::new()
        })
    }

    pub fn get(&self, id: &str) -> Option<Kept> {
        self.rows("WHERE id = ?1", &[&id]).pop()
    }

    /// The results of one thing, those not removed first.
    fn of_thing(&self, thing: &str) -> Vec<Kept> {
        let tail = "WHERE json_extract(ref, '$.id') = ?1 ORDER BY removed_at IS NOT NULL, updated_at DESC";
        self.rows(tail, &[&thing])
    }

    /// The page or the file at an address, if it is a result.
    pub fn of_file(&self, address: &str) -> Option<Kept> {
        self.of_thing(address).into_iter().find(|known| is_file(&known.kind) && known.removed_at.is_none())
    }

    /// Its versions, the newest first.
    pub fn versions(&self, id: &str) -> Vec<Version> {
        self.version_rows("WHERE result = ?1 ORDER BY version DESC", &[&id])
    }

    pub fn version(&self, id: &str, version: u32) -> Option<Version> {
        self.version_rows("WHERE result = ?1 AND version = ?2", &[&id, &version]).pop()
    }

    /// The results of a task, the newest change first: those it made or changed, whichever task they began in.
    pub fn of_task(&self, task: &str) -> Vec<Kept> {
        let tail = "WHERE removed_at IS NULL
                AND (task = ?1 OR id IN (SELECT result FROM talk_result_versions WHERE task = ?1))
            ORDER BY updated_at DESC, id";
        self.rows(tail, &[&task])
    }

    /// The tasks whose runs left something nobody has said «Выполнено» of since, the newest end first, `most` at most.
    pub fn tasks_to_check(&self, most: usize) -> Vec<String> {
        let found = self.db.with(|c| {
            let mut asked = c.prepare(
                "SELECT w.task FROM talk_results r JOIN works w ON w.id = r.work
                 LEFT JOIN talk_task_checks k ON k.task = w.task
                 WHERE r.removed_at IS NULL AND r.kind NOT IN (?1, ?2, ?3) AND w.task IS NOT NULL
                     AND w.ended_at > COALESCE(k.at, 0)
                 GROUP BY w.task ORDER BY MAX(w.ended_at) DESC LIMIT ?4",
            )?;
            let rows = asked.query_map(params![made::CARD, WINDOW, MESSAGE, most as i64], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<Vec<String>>>()
        });
        found.unwrap_or_else(|error| {
            tracing::warn!(target: "talk", "the tasks to check are not read: {error}");
            Vec::new()
        })
    }

    /// What each of these works made or changed: the result and its version.
    pub fn of_works(&self, works: &[String]) -> Vec<Version> {
        if works.is_empty() {
            return Vec::new();
        }
        let marks = vec!["?"; works.len()].join(", ");
        let tail = format!(
            "WHERE work IN ({marks}) AND result IN (SELECT id FROM talk_results WHERE removed_at IS NULL)
             ORDER BY at, result"
        );
        let values: Vec<&dyn ToSql> = works.iter().map(|work| work as &dyn ToSql).collect();
        self.version_rows(&tail, &values)
    }

    /// The results kept of these lines of a chat, by the line's id.
    pub fn of_lines(&self, lines: &[i64]) -> std::collections::HashMap<i64, String> {
        if lines.is_empty() {
            return Default::default();
        }
        let things: Vec<String> = lines.iter().map(|line| format!("{LINE}{line}")).collect();
        let marks = vec!["?"; things.len()].join(", ");
        let tail = format!("WHERE removed_at IS NULL AND json_extract(ref, '$.id') IN ({marks})");
        let values: Vec<&dyn ToSql> = things.iter().map(|thing| thing as &dyn ToSql).collect();
        let line_of = |kept: &Kept| kept.of.id.strip_prefix(LINE)?.parse::<i64>().ok();
        self.rows(&tail, &values).into_iter().filter_map(|kept| Some((line_of(&kept)?, kept.id))).collect()
    }

    /// The results of the home changed last, whosever they are.
    pub(super) fn lately(&self, most: usize) -> Vec<Kept> {
        self.rows("WHERE removed_at IS NULL ORDER BY updated_at DESC, id LIMIT ?1", &[&(most as i64)])
    }

    /// A page of the results of a chat or of a person, the newest change first, and the moment to ask the next page with;
    /// none: this is the last. Those changed at one moment (a run's many files, what the migration found) stay on one page.
    pub fn page(&self, whose: Whose, asked: &Asked) -> (Vec<Kept>, Option<u64>) {
        let (column, owners) = match whose {
            Whose::Thread(id) => ("thread", vec![id]),
            Whose::Person(who) => ("owner", vec![who, HOUSEHOLD]),
        };
        let marks = |count: usize| vec!["?"; count].join(", ");
        let kinds =
            if asked.kinds.is_empty() { String::new() } else { format!("AND kind IN ({})", marks(asked.kinds.len())) };
        let shown = match asked.shown {
            None => "",
            Some(true) => "AND shown = 1",
            Some(false) => "AND shown = 0",
        };
        let tail = format!(
            "WHERE removed_at IS NULL AND updated_at >= ? AND updated_at < ? AND {column} IN ({}) {kinds} {shown}
             ORDER BY updated_at DESC, id LIMIT ?",
            marks(owners.len())
        );
        let read = |since: u64, limit: usize| {
            let (since, limit) = (since as i64, limit as i64);
            let before = asked.before.map_or(i64::MAX, |before| before as i64);
            let mut values: Vec<&dyn ToSql> = vec![&since, &before];
            values.extend(owners.iter().map(|owner| owner as &dyn ToSql));
            values.extend(asked.kinds.iter().map(|kind| kind as &dyn ToSql));
            values.push(&limit);
            self.rows(&tail, &values)
        };
        let limit = asked.limit.max(1);
        let mut found = read(0, limit + 1);
        if found.len() <= limit {
            return (found, None);
        }
        let last = found[limit - 1].updated_at;
        if found[limit].updated_at < last {
            found.truncate(limit);
        } else {
            // SQLite takes a limit below zero for none.
            found = read(last, usize::MAX);
        }
        (found, Some(last))
    }

    /// Whether a result's file lies in its own place in the home's folders now.
    pub fn in_place(&self, known: &Kept) -> bool {
        is_file(&known.kind) && self.place(&known.of.id).is_some_and(|place| place.is_file())
    }

    /// Whether the newest version of a file waits for its person's word: the folder has the one before it
    /// (docs/plans/file-marks.md, section 10).
    pub fn waits(&self, known: &Kept) -> bool {
        let file = known.file.as_deref().and_then(|file| self.history.file(file));
        let newest = || self.version(&known.id, known.version)?.file_version;
        file.is_some_and(|file| newest().is_some_and(|version| self.history.waits(&file, version)))
    }

    /// Whether the folder has not the newest version of a file, whosever that is.
    fn behind(&self, known: &Kept) -> bool {
        known.file.as_deref().and_then(|file| self.history.file(file)).is_some_and(|file| file.is_behind())
    }

    /// The file a version begins with: its copy's, else the file in its own place for the newest one.
    pub fn file_of(&self, known: &Kept, version: &Version) -> Option<PathBuf> {
        if let Some(name) = &version.name {
            if let Some((file, version)) = known.file.as_deref().zip(version.file_version) {
                return self.history.open(file, version)?.into_iter().next().map(|(file, _)| file);
            }
            return self.folder(&known.id, version.version).map(|at| at.join(name)).filter(|file| file.is_file());
        }
        let newest = is_file(&known.kind) && version.version == known.version && !self.waits(known);
        self.place(&known.of.id).filter(|_| newest)
    }

    /// Every file a version is made of, the one it begins with first, each with its name beside it: a page with its
    /// pictures and styles. Of our copy, else as they lie in their own place.
    pub fn files_of(&self, known: &Kept, version: &Version) -> Option<Vec<(PathBuf, String)>> {
        let first = self.file_of(known, version)?;
        if let Some(name) = &version.name {
            if let Some((file, version)) = known.file.as_deref().zip(version.file_version) {
                return self.history.open(file, version);
            }
            return Some(in_order(files_below(&self.folder(&known.id, version.version)?)?, name));
        }
        Some(parts_of(&known.kind, &known.of.id, &first))
    }

    /// A card or a window's data as a version holds it.
    pub fn data_of(&self, known: &Kept, version: &Version) -> Option<Value> {
        let file = match known.kind.as_str() {
            WINDOW => WINDOW_FILE,
            made::CARD => CARD_FILE,
            _ => return None,
        };
        let folder = self.folder(&known.id, version.version).filter(|_| version.name.is_some())?;
        serde_json::from_str(&std::fs::read_to_string(folder.join(file)).ok()?).ok()
    }

    /// What a version says in words, for a model and for a small view: an answer's text, a card's or a window's words,
    /// a file's text by the files' reader.
    pub fn text_of(&self, known: &Kept, version: &Version) -> Option<String> {
        let text = match known.kind.as_str() {
            WINDOW | made::CARD => self.data_of(known, version)?.get("words")?.as_str().map(str::to_string),
            MESSAGE => std::fs::read_to_string(self.file_of(known, version)?).ok(),
            _ => self.files.get()?.text_at(&self.file_of(known, version)?),
        };
        text.map(|text| text.trim().to_string()).filter(|text| !text.is_empty())
    }

    // ───────── Upkeep ─────────

    /// Words went to a task. The first ones about a result kept from the chat, or the first marks on it, begin its task: the
    /// result is that task's from now on.
    pub fn words_went(&self, work: &Work) {
        let _one = self.writing();
        for about in pointed_things(work) {
            let Some(mut known) = self.get(&about.result).filter(|known| known.task.is_none()) else { continue };
            known.task = Some(work.task.clone());
            self.write("UPDATE talk_results SET task = ?2 WHERE id = ?1", params![known.id, known.task]);
            self.changed(&known);
        }
    }

    /// Whose a chat is changed (shared with the home, or a person's own again): its results are whoever's it is.
    pub fn owned_by(&self, thread: &Thread) {
        self.write("UPDATE talk_results SET owner = ?2 WHERE thread = ?1", params![thread.id, thread.owner]);
        self.rows("WHERE thread = ?1", &[&thread.id]).iter().for_each(|kept| self.indexed(&kept.id));
    }

    /// How many results each of these chats has, but what was only shown there.
    pub fn counts(&self, threads: &[String]) -> std::collections::HashMap<String, usize> {
        if threads.is_empty() {
            return Default::default();
        }
        let marks = vec!["?"; threads.len()].join(", ");
        let counted = self.db.with(|c| {
            let mut statement = c.prepare(&format!(
                "SELECT thread, COUNT(*) FROM talk_results WHERE removed_at IS NULL AND shown = 0 AND thread IN ({marks})
                 GROUP BY thread"
            ))?;
            let rows = statement.query_map(params_from_iter(threads), |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?.max(0) as usize))
            })?;
            rows.collect::<rusqlite::Result<_>>()
        });
        counted.unwrap_or_default()
    }

    /// A task goes to another chat: its results go along.
    pub fn move_task(&self, task: &str, thread: &Thread) {
        let moved = "UPDATE talk_results SET thread = ?2, owner = ?3 WHERE task = ?1";
        self.write(moved, params![task, thread.id, thread.owner]);
        let moved = self.rows("WHERE task = ?1", &[&task]);
        let files: Vec<String> = moved.iter().filter_map(|kept| kept.file.clone()).collect();
        if let Some(label) = label(Some(thread), Some(task)) {
            self.history.relabel(&files, &label);
            self.history.relabel_all(&format!("task:{task}"), &label);
        }
        moved.iter().for_each(|kept| self.indexed(&kept.id));
    }

    /// A task's results whose files have other addresses now: the search and the open pages read them again.
    pub fn readdressed(&self, task: &str) {
        for kept in self.of_task(task) {
            self.indexed(&kept.id);
            self.changed(&kept);
        }
    }

    /// The files a thing is made of, itself first: each by its address.
    pub(super) fn addresses_of(&self, address: &str) -> Vec<String> {
        let kind = if is_page(name_in(address)) { PAGE } else { made::FILE };
        let Some(place) = self.place(address) else { return vec![address.to_string()] };
        let folder = address.rsplit_once('/').map_or("", |(folder, _)| folder);
        let mut parts: Vec<String> =
            parts_of(kind, address, &place).into_iter().map(|(_, name)| format!("{folder}/{name}")).collect();
        parts.retain(|part| part != address);
        parts.insert(0, address.to_string());
        parts
    }

    /// The addresses below `under` of the things other tasks made or changed.
    pub(super) fn of_others(&self, task: &str, under: &str) -> Vec<String> {
        let tail = "WHERE removed_at IS NULL AND instr(json_extract(ref, '$.id'), ?2) = 1
            AND (task IS NOT ?1 OR id IN (SELECT result FROM talk_result_versions WHERE task IS NOT ?1))";
        self.rows(tail, &[&task, &under]).into_iter().map(|kept| kept.of.id).collect()
    }

    /// A deleted task's results and our copies go; a person's files stay. How many went.
    pub fn forget_task(&self, task: &str) -> usize {
        let gone = self.forget("task = ?1", &task);
        self.history.forget_label(&format!("task:{task}"), &|file| self.has_file(file));
        gone
    }

    /// What was kept of a chat that is deleted; of a project, with the history of its files.
    pub fn forget_thread(&self, thread: &str) -> usize {
        let gone = self.forget("thread = ?1", &thread);
        self.history.forget_label(&format!("project:{thread}"), &|file| self.has_file(file));
        gone
    }

    /// Whether some result is of this file.
    fn has_file(&self, file: &str) -> bool {
        !self.rows("WHERE file = ?1 LIMIT 1", &[&file]).is_empty()
    }

    fn forget(&self, which: &str, value: &dyn ToSql) -> usize {
        let _one = self.writing();
        let gone = self.rows(&format!("WHERE {which}"), &[value]);
        for kept in &gone {
            self.erase(&kept.id);
        }
        gone.len()
    }

    fn erase(&self, id: &str) {
        let file = self.get(id).and_then(|kept| kept.file);
        self.write("DELETE FROM talk_result_versions WHERE result = ?1", params![id]);
        self.write("DELETE FROM talk_results WHERE id = ?1", params![id]);
        self.indexed(id);
        if let Some(folder) = self.folder(id, 1).as_deref().and_then(Path::parent) {
            let _ = std::fs::remove_dir_all(folder);
        }
        if let Some(file) = file.filter(|file| !self.has_file(file)) {
            self.history.forget(&file);
        }
    }

    /// The upkeep's pass: the removed ones with their copies, copies of nothing, and what a station does not keep.
    pub fn sweep(&self, now: u64) {
        let ago = |span: u64| now.saturating_sub(span) as i64;
        self.forget("removed_at < ?1", &ago(REMOVED_KEPT_MS));
        let Some(root) = &self.root else {
            self.forget("updated_at < ?1", &ago(STATION_KEPT_MS));
            self.forget("id NOT IN (SELECT id FROM talk_results ORDER BY updated_at DESC LIMIT ?1)", &STATION_KEPT);
            return;
        };
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let id = entry.file_name().to_string_lossy().to_string();
            let known =
                self.db.with(|c| c.query_row("SELECT 1 FROM talk_results WHERE id = ?1", [&id], |_| Ok(())).optional());
            // Only a folder of this store's own naming, and only when its row is really gone.
            if whole_id(&id) && matches!(known, Ok(None)) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        self.history.clean(&|file| self.has_file(file));
    }

    /// The chat a run reports in: the one it was asked for in, else the home's.
    fn thread_of(&self, work: &Work) -> Option<Thread> {
        let named = work.origin.thread.as_deref().and_then(|id| threads::thread(&self.db, id).ok().flatten());
        named.or_else(|| threads::main_of(&self.db, HOUSEHOLD, now_ms()).ok())
    }

    fn write_row(&self, kept: &Kept) {
        if let Err(error) = self.db.with(|c| update_row(c, kept)) {
            tracing::warn!(target: "results", "{} is not written: {error}", kept.id);
        }
    }

    fn write(&self, sql: &str, values: &[&dyn ToSql]) {
        if let Err(error) = self.db.with(|c| c.execute(sql, params_from_iter(values))) {
            tracing::warn!(target: "results", "a result is not written: {error}");
        }
    }

    /// The panels showing its chat read it again.
    pub(super) fn changed(&self, kept: &Kept) {
        if let Some(thread) = &kept.thread {
            self.events.emit(GatewayEvent::TalkChanged { thread: thread.clone() });
        }
    }

    fn told(&self, kept: &Kept, by: &By, what: &str) {
        let of = by.work().and_then(|work| work.course.clone()).or_else(course::current);
        let how = if matches!(by, By::Person(_)) { How::Said } else { How::Seen };
        let mut data = json!({ "result": kept.id, "kind": kept.kind, "version": kept.version, "what": what });
        if let Some(from) = kept.of.from.as_ref().filter(|_| what == "shown") {
            data["from"] = json!(from);
        }
        let event = Event::new(of.unwrap_or_else(|| course::NONE.into()), kinds::RESULT_CHANGE, by.who(), how)
            .work(kept.work.clone().unwrap_or_default())
            .text(kept.title.clone())
            .data(data);
        self.db.course().write(event);
        self.indexed(&kept.id);
        self.changed(kept);
        self.shots.wake();
    }

    /// A result's row in the home's search as the result is now; one that is gone or removed has none.
    fn indexed(&self, id: &str) {
        let row = self.get(id).filter(|kept| kept.removed_at.is_none()).map(|kept| self.found_by(&kept));
        let written = self.db.with(|c| match &row {
            Some(row) => index::put(c, row),
            None => index::remove(c, RESULTS, id),
        });
        if let Err(error) = written {
            tracing::warn!(target: "search", "the result {id} is not in the search: {error}");
        }
    }

    /// A result as the search keeps it: its name, what was asked of it, what it says.
    pub fn found_by(&self, kept: &Kept) -> index::Row {
        let versions = self.versions(&kept.id);
        let mut body: Vec<String> = versions.iter().filter_map(|version| version.words.clone()).collect();
        body.dedup();
        let newest = versions.first().filter(|version| version.bytes <= READ_MAX);
        body.extend(newest.and_then(|newest| self.text_of(kept, newest)));
        index::Row {
            kind: RESULTS.into(),
            id: kept.id.clone(),
            owner: kept.owner.clone(),
            at: kept.updated_at,
            title: kept.title.clone(),
            body: body.join("\n"),
            state: None,
        }
    }

    /// All of them in the order they were made, for the search to be filled.
    pub fn all(&self, from: usize, count: usize) -> Vec<Kept> {
        let tail = "WHERE removed_at IS NULL ORDER BY created_at, id LIMIT ?1 OFFSET ?2";
        self.rows(tail, &[&(count as i64), &(from as i64)])
    }
}

fn update_row(c: &Connection, kept: &Kept) -> rusqlite::Result<()> {
    c.execute(
        "UPDATE talk_results SET kind = ?2, title = ?3, work = ?4, ref = ?5, version = ?6, seen = ?7, updated_at = ?8,
             removed_at = ?9, shown = ?10, file = ?11
         WHERE id = ?1",
        params![
            kept.id,
            kept.kind,
            kept.title,
            kept.work,
            json!(kept.of).to_string(),
            kept.version,
            json!(kept.seen).to_string(),
            kept.updated_at as i64,
            kept.removed_at.map(|at| at as i64),
            kept.shown,
            kept.file,
        ],
    )?;
    Ok(())
}

fn insert_version(c: &Connection, version: &Version) -> rusqlite::Result<()> {
    let marks = "?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11";
    let (wide, high) = version.size.unzip();
    c.execute(
        &format!("INSERT INTO talk_result_versions ({VERSION_COLUMNS}) VALUES ({marks})"),
        params![
            version.result,
            version.version,
            version.at as i64,
            version.words,
            version.work,
            version.task,
            version.name,
            version.bytes as i64,
            wide,
            high,
            version.file_version,
        ],
    )?;
    Ok(())
}

/// The key of a run's step in the history of files.
pub fn step_key(work: &Work) -> String {
    format!("work-{}", work.id)
}

/// A run as a step of its files' history.
pub(super) fn run_step(work: &Work, label: Option<String>) -> Step {
    let who = course::agent(work.system.as_deref().unwrap_or(&work.executor));
    Step::new(files::what::RUN, who, How::Seen)
        .key(step_key(work))
        .label(label)
        .course(work.course.clone())
        .words(words_of(work))
        .data(json!({ "work": work.id, "task": work.task }))
}

/// Whose history files are a part of, in the results' words.
pub(super) fn label(thread: Option<&Thread>, task: Option<&str>) -> Option<String> {
    match (thread, task) {
        (Some(thread), _) if thread.kind == ThreadKind::Project => Some(format!("project:{}", thread.id)),
        (_, Some(task)) => Some(format!("task:{task}")),
        (Some(thread), None) => Some(format!("thread:{}", thread.id)),
        (None, None) => None,
    }
}

/// Whether an address is in a folder of the person's own: an agent changes nothing there, what it made waits for their
/// press. DuoWave's own folders are the projects, the works' and `Agent`.
pub fn of_a_person(address: &str) -> bool {
    let parts: Vec<&str> = address.split('/').collect();
    matches!(parts.as_slice(), ["files", "home", folder, ..] if *folder != "Agent" && *folder != "Chat")
}

/// Whether an agent changes a file of this address in a copy: it lies in the home folder and not in the two folders
/// agents work in, `Agent` and `Projects`.
fn changed_in_a_copy(address: &str) -> bool {
    address.strip_prefix("files/home/").is_some_and(|rest| !rest.starts_with("Agent/"))
}

/// Whether a file lies where the work's agent finds it by its address.
fn of_its_own(address: &str) -> bool {
    address.starts_with("files/") && !changed_in_a_copy(address)
}

/// Whether one file may be the next version of the other: a picture of a picture, a table of a table.
fn one_sort(one: &str, two: &str) -> bool {
    let (first, second) = (look_of(one), look_of(two));
    files::same_sort(name_in(one), name_in(two)) || (first == second && !matches!(first, Look::None | Look::First))
}

fn new_id() -> String {
    format!("r-{}", random_hex(6))
}

/// An id of this store: nothing else names a folder in its place.
fn whole_id(id: &str) -> bool {
    id.strip_prefix("r-").is_some_and(|rest| rest.len() == 12 && rest.chars().all(|c| c.is_ascii_hexdigit()))
}

/// What the words of a run pointed at, the last said first.
pub fn pointed_at(work: &Work) -> Option<&About> {
    work.notes.iter().rev().find_map(|note| note.origin.about.as_ref()).or(work.origin.about.as_ref())
}

/// Everything the words of a run pointed at.
fn pointed_things(work: &Work) -> impl Iterator<Item = &About> {
    work.origin.things().chain(work.notes.iter().flat_map(|note| note.origin.things()))
}

/// What was asked of a run, the person's own words.
fn words_of(work: &Work) -> Option<String> {
    let said = work.notes.last().map(|note| note.text.as_str()).or(work.said.as_deref()).unwrap_or(&work.brief);
    Some(cut(said, WORDS_CHARS)).filter(|words| !words.is_empty())
}

fn cut(text: &str, most: usize) -> String {
    super::folder::cut_between_words(&text.split_whitespace().collect::<Vec<_>>().join(" "), most)
}

/// An answer's title: its first phrase.
fn first_words(text: &str) -> String {
    let line =
        text.lines().map(|line| line.trim_start_matches(['#', '*', '-', '>', ' '])).find(|line| !line.is_empty());
    let line = line.unwrap_or_default().replace("**", "");
    let phrase = line.split_inclusive(['.', '!', '?', ':']).next().unwrap_or_default().trim_end_matches(['.', ':']);
    cut(if phrase.chars().count() < 4 { &line } else { phrase }, 70)
}

fn card_content(title: Option<&str>, parts: &Value, words: &str) -> Content {
    Content::Texts(vec![(CARD_FILE, json!({ "title": title, "parts": parts, "words": words }).to_string())])
}

fn window_content(shown: &Shown, words: &str) -> Content {
    let mut data = shown.data.clone();
    data["words"] = json!(words);
    Content::Texts(vec![(WINDOW_PAGE, shown.page.clone()), (WINDOW_FILE, data.to_string())])
}

/// Whether a card has nothing to look at but the file it hands over.
fn only_a_file(parts: &Value) -> bool {
    let quiet = ["file", "say", "buttons", "actions"];
    parts.as_object().is_some_and(|parts| parts.keys().all(|key| quiet.contains(&key.as_str())))
}

// ───────── A page and its files ─────────

/// The files a thing is made of, itself first, each with its name in the copy.
fn parts_of(kind: &str, address: &str, place: &Path) -> Vec<(PathBuf, String)> {
    if kind == PAGE {
        return page_parts(place, own_folder(address));
    }
    vec![(place.to_path_buf(), name_in(address).to_string())]
}

/// Whether the folder a file lies in is the thing's own: not a run's, a project's, its `output` or one of the home
/// folder's, where things of many tasks lie side by side.
fn own_folder(address: &str) -> bool {
    let below = match address.split('/').collect::<Vec<_>>().as_slice() {
        ["files", "project", _, "output", below @ ..] => below.len(),
        ["files", "project" | "home" | "work", _, below @ ..] => below.len(),
        _ => 0,
    };
    below > 1
}

/// Whether a page called `page` takes a file called `part` for its own. Of pages only `index` holds others.
fn holds(page: &str, part: &str) -> bool {
    let index = |name: &str| stem(name).eq_ignore_ascii_case("index");
    if is_page(part) {
        index(page)
    } else {
        PAGE_PARTS.contains(&extension(part).as_str())
    }
}

/// A page's files: an `index.html` in a folder of its own is that whole folder; any other page is itself and the files
/// below its folder that it names, they too read for what they name (a style sheet and its pictures).
fn page_parts(page: &Path, own_folder: bool) -> Vec<(PathBuf, String)> {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        let named =
            r#"["'`]\s*([^"'`<>\n]{1,300}\.\w{1,8}(?:[?#][^"'`<>\n]*)?)\s*["'`]|url\(\s*([^"')\s]{1,300})\s*\)"#;
        Regex::new(named).expect("a fixed expression")
    });
    let (Some(folder), Some(name)) = (page.parent(), page.file_name()) else { return Vec::new() };
    let name = name.to_string_lossy().to_string();
    if own_folder && stem(&name).eq_ignore_ascii_case("index") {
        if let Some(files) = files_below(folder) {
            return in_order(files, &name);
        }
    }
    let mut parts = vec![(page.to_path_buf(), name)];
    let Ok(within) = folder.canonicalize() else { return parts };
    let mut at = 0;
    while at < parts.len() {
        let (file, held_as) = parts[at].clone();
        at += 1;
        if !matches!(extension(&held_as).as_str(), "html" | "htm" | "css" | "js" | "mjs") {
            continue;
        }
        let (Ok(text), Ok(base)) = (std::fs::read_to_string(&file), url::Url::from_file_path(&file)) else { continue };
        for named in NAMED.captures_iter(&text).filter_map(|found| found.get(1).or(found.get(2))) {
            let place = base.join(named.as_str().trim()).ok().and_then(|url| url.to_file_path().ok());
            let Some(place) = place.filter(|place| place.is_file()) else { continue };
            let Some(below) = place.strip_prefix(folder).ok().and_then(Path::to_str) else { continue };
            // No link out of the page's folder.
            let inside = place.canonicalize().is_ok_and(|real| real.starts_with(&within));
            let below = below.replace('\\', "/");
            if inside && parts.len() < PAGE_FILES && !parts.iter().any(|(_, known)| *known == below) {
                parts.push((place, below));
            }
        }
    }
    parts
}

/// The files below a folder with their names there, by name; hidden ones, links and a program's packages are left out.
/// None when they are more than a page's.
fn files_below(folder: &Path) -> Option<Vec<(PathBuf, String)>> {
    fn walk(folder: &Path, below: &str, depth: usize, found: &mut Vec<(PathBuf, String)>) -> Option<()> {
        for entry in std::fs::read_dir(folder).ok()?.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(kind) = entry.file_type() else { continue };
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let held_as = if below.is_empty() { name } else { format!("{below}/{name}") };
            if kind.is_dir() && depth < PAGE_DEPTH {
                walk(&entry.path(), &held_as, depth + 1, found)?;
            } else if kind.is_file() {
                found.push((entry.path(), held_as));
            }
            if found.len() > PAGE_FILES {
                return None;
            }
        }
        Some(())
    }
    let mut found = Vec::new();
    walk(folder, "", 0, &mut found)?;
    found.sort_by(|(_, one), (_, two)| one.cmp(two));
    Some(found)
}

/// The same files with the one named `first` leading.
fn in_order(mut files: Vec<(PathBuf, String)>, first: &str) -> Vec<(PathBuf, String)> {
    files.sort_by_key(|(_, name)| name != first);
    files
}

/// A page's own title.
fn page_title(page: &Path) -> Option<String> {
    let mut head = Vec::new();
    let file = std::fs::File::open(page).ok()?;
    std::io::Read::read_to_end(&mut std::io::Read::take(file, 64 * 1024), &mut head).ok()?;
    let text = String::from_utf8_lossy(&head);
    let from = text.to_ascii_lowercase().find("<title")?;
    let title = text[from..].split_once('>')?.1.split("</").next()?;
    let plain = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&nbsp;", " "), ("&amp;", "&")];
    let title = plain.iter().fold(title.to_string(), |title, (coded, sign)| title.replace(coded, sign));
    Some(cut(&title, TITLE_CHARS)).filter(|title| !title.is_empty())
}
