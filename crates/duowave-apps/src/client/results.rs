//! The routes of the home's results (docs/plans/task-threads.md, sections 5–8 and 14). What a result is, its versions
//! and who sees it is the store's (`talk/results.rs`), how it reads for the panel is `talk/result_view.rs`. Here are the
//! list, what a person does with one, and its bytes, words, small picture and page.
//!
//! - `GET /api/v1/talk/results?sort=&project=&before=&limit=` → `{results, next?}`; `next` is the next page's `before`.
//!   `sort=shown` is what was shown in the chat («Из чата»), `sort=main` all the rest («Основное»), none is both.
//! - `POST /api/v1/talk/results {line}`: «В результаты», a line of the chat → the result; `{result}`: a thing shown in
//!   the chat stands in «Основное» from now on; `{address}`: a file of a folder, opened to be marked, is a result under
//!   «Из чата».
//! - `GET /api/v1/talk/results/room` → `{bytes, gb, sizes: [{gb, goes}], change}`: the place of what was shown, and how
//!   many bytes would go with each size; `PUT … {gb}`: whoever runs the hub. A speaker keeps no copies: 404.
//! - `GET …/{id}?version=` → `{result, versions, task?, can}`: one opened, at that version or the newest. Its card comes
//!   as this client draws cards; in the lists, where a card is a small view, its parts come whole.
//! - `PATCH …/{id} {title}`, `DELETE …/{id}`, `POST …/{id}/back`, `…/seen`, `…/refresh`, `…/restore {version}` → the
//!   result again.
//! - `POST …/{id}/put`, `…/beside`, `…/unput`: a changed file of the person's own folder (`own_files.rs`).
//! - `GET …/{id}/small?version=&size=`: a JPEG, of a picture, a film's cover, (on a Mac) a document's first page, or of a
//!   thing with a look of its own, as the app took it (`talk/result_shots.rs`). `small: true` on a result: there is one.
//! - `GET …/{id}/media?version=` → the engine's link to a picture, a sound or a film (`/media/v/<key>`, with Range).
//! - `GET …/{id}/bytes?version=&save=`: the file as it is, as a download with `save`.
//! - `GET …/{id}/text?version=&head=`: the file read for the screen (`bus/providers/files/document.rs`).
//! - `POST …/{id}/page {version?, at}` → `{address, until, window?}`: a page's address (`result_pages.rs`), and what a
//!   connection's window is opened with.
//! - `POST …/{id}/save {version?}` → `{address, name}`: a copy in «Документы». «Открыть в…» and «Показать в папке» are
//!   asked by the file's own address (`client/files.rs`, the folders' routes).
//!
//! - `GET /api/v1/talk/messages/{line}/marks/{n}/small`: the small picture of a mark's place (`talk/marks.rs`).
//!
//! **A thing that is not kept** (`passing`, an id of `g-…`: talk/given.rs) answers `small`, `media`, `bytes` and `text`
//! alone, while it is held.
//!
//! **Rights.** The chat's (`use:chat`); a result of a chat the caller does not see reads as not there. Its file goes
//! out as the household said of the folder it lies in, our copy of it too: closed to a role, or kept at home. A work's
//! folder is the chat's.

use std::collections::HashMap;
use std::path::{Path as FilePath, PathBuf};
use std::sync::Arc;

use axum::extract::{Path, Query, Request};
use axum::http::{header, HeaderValue};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::attach::{file_name, free_name};
use super::files::{
    asker, card_file, copy_into, files_of, keep_in_documents, let_out, openable, to_keep, told_kept, Closed,
};
use super::own_files::{self, Waits};
use super::result_pages::{plain_at, Of, ResultPages, Shows, IDLE};
use super::{drawn_for, Client};
use crate::bus::address::Address;
use crate::bus::providers::files::document::{self, Read};
use crate::bus::providers::files::routes::shown_to;
use crate::bus::providers::files::Files;
use crate::bus::{Bus, BusFolders};
use crate::core::identity::permissions::{use_of, SETTINGS_EDIT};
use crate::core::identity::Principal;
use crate::core::private::Thing;
use crate::files::No;
use crate::gateway::media::kind::Kind as MediaKind;
use crate::gateway::media::{engine, probe, Grant};
use crate::mcp::McpService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::settings::definitions::{SHOWN_GB, SHOWN_GB_USUAL, SHOWN_KEEP_GB};
use crate::settings::SettingsService;
use crate::skills::capabilities::CapabilityName;
use crate::talk::chat::{owner_of, Chat};
use crate::talk::marks::{Marks, OfResult};
use crate::talk::result_view::{ResultView, Views};
use crate::talk::results::{is_file, name_in, Asked, Kept, Results, Showing, Version, Whose, MESSAGE, PAGE, WINDOW};
use crate::talk::tasks::{may_change, TaskRow, Tasks};
use crate::talk::threads::{self, HOUSEHOLD};
use crate::talk::works::made;
use crate::talk::TalkLayer;
use crate::utils::preview;
use crate::utils::time::now_ms;

crate::route_needs!(Arc<TalkLayer>, Arc<Chat>, Arc<Bus>, Arc<McpService>, Arc<ResultPages>, Arc<SettingsService>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    let one_result = "/api/v1/talk/results/{id}";
    let of_it = |act: &str| format!("{one_result}/{act}");
    Router::new()
        .route("/api/v1/talk/results", get(list).post(keep))
        .route("/api/v1/talk/results/room", get(room).put(set_room))
        .route(one_result, get(one).patch(rename).delete(remove))
        .route(&of_it("back"), post(back))
        .route(&of_it("seen"), post(seen))
        .route(&of_it("refresh"), post(refresh))
        .route(&of_it("restore"), post(restore))
        .route(&of_it("small"), get(small))
        .route(&of_it("media"), get(media))
        .route(&of_it("bytes"), get(bytes))
        .route(&of_it("text"), get(text))
        .route(&of_it("page"), post(page))
        .route(&of_it("save"), post(save))
        .route("/api/v1/talk/messages/{line}/marks/{n}/small", get(mark_small))
        .merge(own_files::routes())
}

/// The results of a page of the list when none are asked for, and at most.
const LISTED: usize = 60;
const LISTED_MOST: usize = 200;
/// How long the panel may keep a small picture: of our own copy, whose address there says when it was made, and of a
/// file in its own place.
const COPY_CACHE: &str = "private, max-age=86400";
const PLACE_CACHE: &str = "private, max-age=30";
/// A title in a saved file's name, at most, in characters: the extension has room after it.
const SAVED_TITLE: usize = 100;

// ───────── One asked for ─────────

/// A result a person asked for, one of its versions in hand.
pub(super) struct Held {
    pub principal: Principal,
    zone: Zone,
    pub results: Arc<Results>,
    pub kept: Kept,
    pub version: Version,
}

fn no_such() -> ApiError {
    ApiError::not_found(crate::tr!(works::no_such_result))
}

fn store(talk: &TalkLayer) -> Result<Arc<Results>, ApiError> {
    talk.results().cloned().ok_or_else(no_such)
}

/// The person who asks, by the chat's right.
fn person(caller: &Caller) -> Result<Principal, ApiError> {
    Ok(caller.permitted(&use_of(CapabilityName::Chat))?.clone())
}

/// Work of the disk, off the async threads.
pub(super) async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work).await.map_err(|error| ApiError::internal(error.to_string()))
}

impl Held {
    /// The version asked for, else the newest.
    fn of(talk: &TalkLayer, caller: &Caller, id: &str, version: Option<u32>) -> Result<Held, ApiError> {
        let principal = person(caller)?;
        let results = store(talk)?;
        let kept = results.get(id).filter(|kept| kept.shown_to(&owner_of(&principal))).ok_or_else(no_such)?;
        let version = results.version(id, version.unwrap_or(kept.version));
        let version = version.ok_or_else(|| ApiError::not_found(crate::tr!(works::version_is_gone)))?;
        Ok(Held { principal, zone: caller.zone, results, kept, version })
    }

    pub fn who(&self) -> String {
        owner_of(&self.principal)
    }

    fn newest(&self) -> bool {
        self.version.version == self.kept.version
    }

    /// One whose name, place in the list and versions this person may change, not only look at.
    pub fn to_change(talk: &TalkLayer, caller: &Caller, id: &str, version: Option<u32>) -> Result<Held, ApiError> {
        let held = Held::of(talk, caller, id, version)?;
        if !may_change(talk, &held.principal, &held.kept) {
            return Err(ApiError::forbidden(crate::tr!(works::only_one_who)));
        }
        Ok(held)
    }

    /// Whether its file goes to this person where they are; true: on the home network only. A file whose folder is no
    /// more is the chat's alone, as an answer is.
    pub fn home_only(&self, files: Option<&Files>) -> Result<bool, ApiError> {
        let address = Address::parse(&self.kept.of.id).ok().filter(|_| is_file(&self.kept.kind));
        let Some((files, address)) = files.zip(address) else { return Ok(false) };
        let Some(spot) = files.places().spot(&address) else { return Ok(false) };
        let_out(files, &self.principal, self.zone, &spot).map_err(|closed| {
            ApiError::forbidden(match closed {
                Closed::Own => crate::tr!(plugins::this_file_is_not),
                Closed::Role => crate::tr!(plugins::folder_is_closed_to_you),
                Closed::Away => crate::tr!(plugins::kept_at_home),
            })
        })
    }

    /// The file its version begins with, for this person, and whether it opens on the home network only.
    fn file(&self, files: Option<&Files>) -> Result<(PathBuf, bool), ApiError> {
        if !is_file(&self.kept.kind) && self.kept.kind != MESSAGE {
            return Err(ApiError::conflict(crate::tr!(works::result_has_no_file)));
        }
        let home_only = self.home_only(files)?;
        let gone = || {
            ApiError::not_found(if self.newest() {
                crate::tr!(plugins::this_file_is)
            } else {
                crate::tr!(works::version_is_gone)
            })
        };
        Ok((self.results.file_of(&self.kept, &self.version).ok_or_else(gone)?, home_only))
    }

    /// The name it is saved under: its own; an answer and a page called `index` are named by their title.
    fn saved_as(&self) -> String {
        let own = name_in(&self.kept.of.id);
        let titled = |extension: &str| {
            let title: String = self.kept.title.replace(['/', '\\'], "-").chars().take(SAVED_TITLE).collect();
            file_name(&format!("{}.{extension}", title.trim()))
        };
        match (self.kept.kind.as_str(), own.rsplit_once('.')) {
            (MESSAGE, _) => titled("md"),
            (PAGE, Some((stem, extension))) if stem.eq_ignore_ascii_case("index") => titled(extension),
            _ => file_name(own),
        }
    }

    /// The files of a page that is more than one of them; none: it is one file.
    fn parts(&self) -> Option<Vec<(PathBuf, String)>> {
        let parts = self.results.files_of(&self.kept, &self.version).filter(|_| self.kept.kind == PAGE);
        parts.filter(|parts| parts.len() > 1)
    }
}

/// A result again after an act.
pub(super) fn drawn(talk: &TalkLayer, results: &Results, who: &str, kept: &Kept) -> ResultView {
    Views::new(talk, results, who).newest(kept)
}

// ───────── The list ─────────

#[derive(Debug, Default, Deserialize)]
struct Wanted {
    sort: Option<String>,
    project: Option<String>,
    before: Option<u64>,
    limit: Option<usize>,
}

#[derive(Debug, Serialize)]
struct List {
    results: Vec<ResultView>,
    /// The next page's `before`; none: this is the last.
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<u64>,
}

/// The kinds of a sort of «Результаты»; none for «Всё».
fn kinds_of(sort: Option<&str>) -> Result<Vec<String>, ApiError> {
    let kinds: &[&str] = match sort.map(str::trim).unwrap_or_default() {
        "" | "main" | "shown" => &[],
        "page" => &[PAGE],
        "file" => &[made::FILE],
        "plug" => &[made::CARD, WINDOW],
        "chat" => &[MESSAGE],
        "apps" => &[made::WIDGET, made::GAME, made::THEME, made::APP, made::DRAFT, made::SKILL],
        _ => return Err(ApiError::field("sort", "page | file | plug | chat | apps | main | shown")),
    };
    Ok(kinds.iter().map(|kind| kind.to_string()).collect())
}

async fn list(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Query(wanted): Query<Wanted>,
) -> ApiResult<List> {
    let principal = person(&caller)?;
    let results = store(&talk)?;
    let who = owner_of(&principal);
    let project = match wanted.project.as_deref().map(str::trim).filter(|project| !project.is_empty()) {
        Some(project) => Some(chat.own_project(&principal, project)?.id),
        None => None,
    };
    let limit = wanted.limit.unwrap_or(LISTED).clamp(1, LISTED_MOST);
    let shown = match wanted.sort.as_deref().map(str::trim) {
        Some("main") => Some(false),
        Some("shown") => Some(true),
        _ => None,
    };
    let asked = Asked { kinds: kinds_of(wanted.sort.as_deref())?, shown, before: wanted.before, limit };
    let listed = aside(move || {
        let whose = project.as_deref().map_or(Whose::Person(&who), Whose::Thread);
        let (kept, next) = results.page(whose, &asked);
        List { results: Views::new(&talk, &results, &who).all(&kept), next }
    });
    Ok(ok(listed.await?))
}

/// A line of the chat, a thing shown in it, or a file by its address.
#[derive(Debug, Deserialize)]
struct ToKeep {
    line: Option<i64>,
    result: Option<String>,
    address: Option<String>,
}

async fn keep(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(chat): Uses<Arc<Chat>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Body(body): Body<ToKeep>,
) -> ApiResult<ResultView> {
    let principal = person(&caller)?;
    if let Some(id) = &body.result {
        // Whoever sees it may: nobody loses anything by it.
        let held = Held::of(&talk, &caller, id, None)?;
        return changed(&talk, held, |held| held.results.keep_shown(&held.kept.id, &held.who())).await;
    }
    let (results, who) = (store(&talk)?, owner_of(&principal));
    if let Some(address) = &body.address {
        let (address, _) = card_file(&*files_of(&bus)?, &principal, caller.zone, address)?;
        let (thread, results, who) = (chat.thread_for(&principal, None)?, results.clone(), who.clone());
        let kept = aside(move || {
            let file = Showing::File { address: address.to_string(), title: None };
            Some(drawn(&talk, &results, &who, &results.show(&thread, None, &file)?))
        });
        return Ok(ok(kept.await?.ok_or_else(|| ApiError::conflict(crate::tr!(works::nothing_to_keep)))?));
    }
    let wanted = body.line.ok_or_else(|| ApiError::field("line", "a line, a result or a file's address"))?;
    let line = threads::line(chat.db(), wanted).ok().flatten();
    let seen = line.and_then(|line| Some((chat.known(Some(&line.thread))?, line)));
    let seen = seen.filter(|(thread, _)| chat.sees(&principal, thread));
    let nothing = || ApiError::conflict(crate::tr!(works::nothing_to_keep));
    let (thread, line) = seen.ok_or_else(nothing)?;
    let kept = aside({
        let (results, who) = (results.clone(), who.clone());
        move || results.keep(&who, &thread, &line)
    });
    Ok(ok(drawn(&talk, &results, &who, &kept.await?.ok_or_else(nothing)?)))
}

// ───────── The place of what was shown ─────────

#[derive(Debug, Serialize)]
struct Room {
    /// What is kept now, in bytes, and the most, in GB.
    bytes: u64,
    gb: u32,
    sizes: Vec<RoomSize>,
    /// This person may choose another.
    change: bool,
}

#[derive(Debug, Serialize)]
struct RoomSize {
    gb: u32,
    /// How many bytes would go with it.
    goes: u64,
}

fn room_of(results: &Results, settings: &SettingsService, change: bool) -> Room {
    let sizes = SHOWN_GB.iter().map(|gb| RoomSize { gb: *gb, goes: results.would_go(u64::from(*gb) << 30) });
    let gb = settings.get(&SHOWN_KEEP_GB, None).unwrap_or(SHOWN_GB_USUAL);
    Room { bytes: results.shown_bytes(), gb, sizes: sizes.collect(), change }
}

/// The results, where copies are kept: none on a speaker.
fn with_copies(talk: &TalkLayer) -> Result<Arc<Results>, ApiError> {
    if cfg!(feature = "station") {
        return Err(no_such());
    }
    store(talk)
}

async fn room(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
) -> ApiResult<Room> {
    person(&caller)?;
    let (results, change) = (with_copies(&talk)?, caller.permitted(SETTINGS_EDIT).is_ok());
    Ok(ok(aside(move || room_of(&results, &settings, change)).await?))
}

#[derive(Debug, Deserialize)]
struct NewRoom {
    gb: u32,
}

async fn set_room(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<NewRoom>,
) -> ApiResult<Room> {
    caller.permitted(SETTINGS_EDIT)?;
    let results = with_copies(&talk)?;
    if !SHOWN_GB.contains(&body.gb) {
        return Err(ApiError::field("gb", "1 | 2 | 5 | 10 | 20 | 50"));
    }
    settings.set(&SHOWN_KEEP_GB, &body.gb, caller.actor()).map_err(|error| ApiError::internal(error.to_string()))?;
    let room = aside(move || {
        results.keep_to_limit();
        room_of(&results, &settings, true)
    });
    Ok(ok(room.await?))
}

// ───────── One opened, and what is done with it ─────────

#[derive(Debug, Default, Deserialize)]
struct Versioned {
    version: Option<u32>,
}

#[derive(Serialize)]
struct Opened {
    result: ResultView,
    /// The newest first.
    versions: Vec<Version>,
    #[serde(skip_serializing_if = "Option::is_none")]
    task: Option<TaskRow>,
    can: Can,
    /// Its person's folder has the file before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    waits: Option<Waits>,
    /// The marks ever made on it that this person may read, the oldest first, and the number of the next one.
    marks: Vec<OfResult>,
    next: u32,
}

/// What works for this person, here and now, with the version shown.
#[derive(Debug, Serialize)]
struct Can {
    /// «Открыть в…»: the computer's own program takes it.
    open: bool,
    /// «Показать в папке»: it lies in a home's folder on this computer, whatever its kind.
    reveal: bool,
    /// «Сохранить», in «Документы» or as a download.
    save: bool,
    /// «Обновить» of a connection's window.
    refresh: bool,
    /// «Вернуть эту»: an old version we have a copy of.
    restore: bool,
    /// «Переименовать», «Убрать» and «Вернуть».
    change: bool,
    /// «Отметить» (talk/marks.rs).
    mark: bool,
    /// «Заменить в папке», «Положить рядом», «Вернуть прежний» (own_files.rs).
    put: bool,
    beside: bool,
    unput: bool,
}

async fn one(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    Uses(mcp): Uses<Arc<McpService>>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(wanted): Query<Versioned>,
) -> ApiResult<Opened> {
    let newest = Held::of(&talk, &caller, &id, None)?;
    if !talk.changes_now(&newest.kept) {
        // What the person changed in the file by hand since is a version of its own.
        let id = id.clone();
        aside(move || newest.results.settled(&id)).await?;
    }
    let held = Held::of(&talk, &caller, &id, wanted.version)?;
    let here = caller.zone_at_least(Zone::Local).is_ok() && !cfg!(feature = "station");
    let client = Client::of(&caller.headers, &bus);
    let opened = aside(move || {
        let files = bus.files();
        let file = held.file(files.as_deref()).ok();
        // The program opens what lies in the folder: not while that is the file before this one.
        let lies = held.newest() && is_file(&held.kept.kind) && !held.results.waits(&held.kept);
        let own = files.clone().filter(|_| here && lies);
        let own = own.and_then(|files| {
            let (address, real) = card_file(&files, &held.principal, held.zone, &held.kept.of.id).ok()?;
            Some((shown_to(&files, &held.principal, &address).is_ok(), real))
        });
        let window = held.results.data_of(&held.kept, &held.version).filter(|_| held.kept.kind == WINDOW);
        let who = held.who();
        let task = held.kept.task.as_deref().and_then(|task| Tasks::new(&talk, &held.principal)?.of(task));
        let change = may_change(&talk, &held.principal, &held.kept);
        let mut result = Views::new(&talk, &held.results, &who).at(&held.kept, Some(&held.version));
        if let Some(card) = &mut result.card {
            card.parts = drawn_for(card.parts.take(), &client);
        }
        let marks = talk.marks();
        let press = match held.newest() {
            true => own_files::press(&held, files.as_deref(), change),
            false => Default::default(),
        };
        Opened {
            can: Can {
                open: own.as_ref().is_some_and(|(_, real)| openable(real)),
                reveal: own.is_some_and(|(shown, _)| shown),
                save: file.is_some(),
                refresh: held.newest() && window.is_some_and(|data| mcp.window_may_again(&data, &held.principal)),
                restore: change && !held.newest() && held.version.name.is_some(),
                change,
                mark: result.mark,
                put: press.put,
                beside: press.beside,
                unput: press.unput,
            },
            waits: press.waits,
            result,
            versions: held.results.versions(&held.kept.id),
            task: task.filter(|row| row.talk),
            next: marks.map_or(1, |marks| marks.next(std::slice::from_ref(&held.kept.id), held.kept.task.as_deref())),
            marks: marks.map(|marks| of_result(marks, &chat, &held)).unwrap_or_default(),
        }
    });
    Ok(ok(opened.await?))
}

/// The marks on it, those of the chats this person reads.
fn of_result(marks: &Marks, chat: &Chat, held: &Held) -> Vec<OfResult> {
    let mut sees: HashMap<String, bool> = HashMap::new();
    let its = marks.on_result(&held.kept.id).into_iter().filter(|(thread, _)| {
        let read = || chat.known(Some(thread)).is_some_and(|thread| chat.sees(&held.principal, &thread));
        *sees.entry(thread.clone()).or_insert_with(read)
    });
    its.map(|(_, mark)| mark).collect()
}

/// The small picture of a mark's place, for whoever reads the message and may see the file.
async fn mark_small(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(chat): Uses<Arc<Chat>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Path((line, n)): Path<(i64, u32)>,
) -> Result<Response, ApiError> {
    asker(&caller)?;
    let principal = person(&caller)?;
    let read = threads::line(chat.db(), line).ok().flatten().and_then(|line| chat.known(Some(&line.thread)));
    read.filter(|thread| chat.sees(&principal, thread)).ok_or_else(no_such)?;
    let marks = talk.marks().ok_or_else(no_such)?;
    let set = marks.of_line(line).ok_or_else(no_such)?;
    let mark = set.marks.iter().find(|mark| mark.n == n && mark.small).ok_or_else(no_such)?;
    Held::of(&talk, &caller, &mark.result, None)?.home_only(bus.files().as_deref())?;
    let picture = marks.small(&set.id, n).ok_or_else(no_such)?;
    let bytes = aside(move || std::fs::read(picture)).await?.map_err(|_| no_such())?;
    Ok(engine::jpeg(bytes, COPY_CACHE))
}

/// Does something to a result and gives it again.
async fn changed(
    talk: &TalkLayer,
    held: Held,
    act: impl FnOnce(&Held) -> Option<Kept> + Send + 'static,
) -> ApiResult<ResultView> {
    let (results, who) = (held.results.clone(), held.who());
    let kept = aside(move || act(&held)).await?.ok_or_else(no_such)?;
    Ok(ok(drawn(talk, &results, &who, &kept)))
}

async fn rename(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<ResultView> {
    let held = Held::to_change(&talk, &caller, &id, None)?;
    let title = body.get("title").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    if title.is_empty() {
        return Err(ApiError::field("title", crate::tr!(works::name_the_result)));
    }
    changed(&talk, held, move |held| held.results.rename(&held.kept.id, &title, &held.who())).await
}

async fn remove(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller, Path(id): Path<String>) -> ApiResult<ResultView> {
    let held = Held::to_change(&talk, &caller, &id, None)?;
    changed(&talk, held, |held| held.results.remove(&held.kept.id, &held.who())).await
}

async fn back(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller, Path(id): Path<String>) -> ApiResult<ResultView> {
    let held = Held::to_change(&talk, &caller, &id, None)?;
    changed(&talk, held, |held| held.results.back(&held.kept.id, &held.who())).await
}

async fn seen(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller, Path(id): Path<String>) -> ApiResult<ResultView> {
    let held = Held::of(&talk, &caller, &id, None)?;
    // Whoever opened what a task made has looked at the task.
    let task = held.version.task.as_ref().or(held.kept.task.as_ref());
    if let Some((chat, task)) = talk.chat().zip(task) {
        chat.task_seen(task, &held.who());
    }
    changed(&talk, held, |held| held.results.seen(&held.kept.id, &held.who())).await
}

async fn refresh(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<ResultView> {
    let held = Held::of(&talk, &caller, &id, None)?;
    let data = held.results.data_of(&held.kept, &held.version).filter(|_| held.kept.kind == WINDOW);
    let data = data.ok_or_else(|| ApiError::conflict(crate::tr!(services::window_not_again)))?;
    let (shown, words) = mcp.window_again(&data, &held.principal).await?;
    changed(&talk, held, move |held| held.results.refreshed(&held.kept.id, &held.who(), &shown, &words)).await
}

#[derive(Debug, Deserialize)]
struct Restored {
    version: u32,
}

async fn restore(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Restored>,
) -> ApiResult<ResultView> {
    let held = Held::to_change(&talk, &caller, &id, Some(body.version))?;
    if talk.changes_now(&held.kept) {
        return Err(ApiError::conflict(crate::tr!(works::agent_changes_it_now)));
    }
    if !held.newest() && held.version.name.is_none() {
        return Err(ApiError::not_found(crate::tr!(works::version_is_gone)));
    }
    let (results, who) = (held.results.clone(), held.who());
    let back = aside(move || held.results.restore(&held.kept.id, held.version.version, &held.who())).await?;
    let kept = back.map_err(|no| if no == No::Spoilt { own_files::spoilt() } else { no_such() })?;
    Ok(ok(drawn(&talk, &results, &who, &kept)))
}

// ───────── Its bytes, words and page ─────────

/// The file behind an address of bytes: a version's, or a thing that is only held.
struct Behind {
    place: PathBuf,
    home_only: bool,
    title: String,
    /// The name it is saved under.
    name: String,
    /// The panel may keep its small picture: the bytes never change.
    still: bool,
}

/// A thing not kept, by its `g-…`: for its person, while it is held. None: the id is a result's.
fn held_only(talk: &TalkLayer, caller: &Caller, id: &str) -> Result<Option<Behind>, ApiError> {
    if !id.starts_with("g-") {
        return Ok(None);
    }
    let who = owner_of(&person(caller)?);
    let gone = || ApiError::not_found(crate::tr!(works::no_longer_kept));
    let chat = talk.chat().ok_or_else(gone)?;
    let given = chat.given().ok_or_else(gone)?;
    let piece = given.get(id).filter(|piece| piece.owner == who || piece.owner == HOUSEHOLD).ok_or_else(gone)?;
    let place = given.file(&piece).ok_or_else(gone)?;
    Ok(Some(Behind { place, home_only: false, title: piece.name.clone(), name: piece.name, still: true }))
}

fn behind(
    talk: &TalkLayer,
    caller: &Caller,
    files: Option<&Files>,
    id: &str,
    version: Option<u32>,
) -> Result<Behind, ApiError> {
    if let Some(held) = held_only(talk, caller, id)? {
        return Ok(held);
    }
    let held = Held::of(talk, caller, id, version)?;
    let (place, home_only) = held.file(files)?;
    let (title, name) = (held.kept.title.clone(), held.saved_as());
    Ok(Behind { place, home_only, title, name, still: held.version.name.is_some() })
}

#[derive(Debug, Default, Deserialize)]
struct Sized {
    version: Option<u32>,
    size: Option<u32>,
}

/// A picture beside an app's private words, by the id its screen was told: its person's alone, from memory, and no
/// screen or proxy keeps it (docs/plans/show-in-chat.md, section 6a).
const UNKEPT: &str = "private, no-store";

type Hidden = (Thing, Arc<Vec<u8>>);

fn hidden(talk: &TalkLayer, caller: &Caller, id: &str) -> Result<Option<Hidden>, ApiError> {
    if !id.starts_with("g-") {
        return Ok(None);
    }
    let who = owner_of(&person(caller)?);
    Ok(talk.chat().and_then(|chat| chat.given()?.hidden_of(id, &who)))
}

async fn small(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(wanted): Query<Sized>,
) -> Result<Response, ApiError> {
    asker(&caller)?;
    let files = files_of(&bus)?;
    let side = wanted.size.unwrap_or(preview::SIDE).clamp(64, preview::SIDE_MOST);
    if let Some((_, picture)) = hidden(&talk, &caller, &id)? {
        let made = aside(move || preview::of_bytes(&picture, side)).await?;
        return Ok(engine::jpeg(made.map_err(ApiError::conflict)?, UNKEPT));
    }
    if !id.starts_with("g-") {
        let held = Held::of(&talk, &caller, &id, wanted.version)?;
        if let Some(taken) = held.results.shot(&held.kept.id, held.version.version) {
            held.home_only(Some(&files))?;
            let made = aside(move || preview::preview(&taken, side, files.media().previews())).await?;
            return Ok(engine::jpeg(made.map_err(ApiError::conflict)?, PLACE_CACHE));
        }
    }
    let Behind { place, still, .. } = behind(&talk, &caller, Some(&files), &id, wanted.version)?;
    let _turn = files.media().turn().await.map_err(ApiError::internal)?;
    let made = aside({
        let files = files.clone();
        move || files.preview_of(&place, side)
    });
    let picture = made.await?.map_err(|error| ApiError::conflict(error.to_string()))?;
    Ok(engine::jpeg(picture, if still { COPY_CACHE } else { PLACE_CACHE }))
}

async fn media(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(wanted): Query<Versioned>,
) -> ApiResult<engine::Link> {
    asker(&caller)?;
    let files = files_of(&bus)?;
    let Behind { place, home_only, title, .. } = behind(&talk, &caller, Some(&files), &id, wanted.version)?;
    let link = aside(move || {
        let mut link = files.media().give(&place, Grant { app: None, home_only })?;
        if link.kind != MediaKind::Image {
            link.duration = probe::duration(&place, link.sniffed());
        }
        Ok::<_, String>(engine::Link { title, ..link })
    });
    Ok(ok(link.await?.map_err(ApiError::conflict)?))
}

#[derive(Debug, Default, Deserialize)]
struct BytesAsked {
    version: Option<u32>,
    #[serde(default)]
    save: bool,
}

async fn bytes(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(wanted): Query<BytesAsked>,
    request: Request,
) -> Result<Response, ApiError> {
    asker(&caller)?;
    if let Some((thing, picture)) = hidden(&talk, &caller, &id)? {
        let mut response = axum::response::IntoResponse::into_response(picture.as_ref().clone());
        let kind = match thing.name.rsplit_once('.').map(|(_, extension)| extension) {
            Some("png") => "image/png",
            Some("gif") => "image/gif",
            Some("webp") => "image/webp",
            _ => "image/jpeg",
        };
        response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
        engine::safe(response.headers_mut(), UNKEPT);
        if wanted.save {
            to_keep(&mut response, &thing.name)?;
        }
        return Ok(response);
    }
    let Behind { place, mut name, .. } = behind(&talk, &caller, bus.files().as_deref(), &id, wanted.version)?;
    let parts = match wanted.save && !id.starts_with("g-") {
        true => Held::of(&talk, &caller, &id, wanted.version)?.parts(),
        false => None,
    };
    let mut response = match parts {
        // A page with its pictures and styles goes as one file.
        Some(parts) => {
            let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
            name = format!("{stem}.zip");
            let packed = aside(move || packed(&parts)).await?.map_err(ApiError::internal)?;
            let mut response = axum::response::IntoResponse::into_response(packed);
            response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/zip"));
            response
        }
        None => engine::serve_whole(&place, request).await?,
    };
    // Whatever it is, it runs nothing opened as it is.
    engine::safe(response.headers_mut(), "private, no-cache");
    if wanted.save {
        to_keep(&mut response, &name)?;
    }
    Ok(response)
}

/// The files of a page as one zip.
fn packed(parts: &[(PathBuf, String)]) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (part, name) in parts {
        zip.start_file(name.as_str(), options).map_err(|error| error.to_string())?;
        let mut file = std::fs::File::open(part).map_err(|error| error.to_string())?;
        std::io::copy(&mut file, &mut zip).map_err(|error| error.to_string())?;
    }
    Ok(zip.finish().map_err(|error| error.to_string())?.into_inner())
}

#[derive(Debug, Default, Deserialize)]
struct TextAsked {
    version: Option<u32>,
    /// Its beginning alone, for the small view.
    #[serde(default)]
    head: bool,
}

async fn text(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(wanted): Query<TextAsked>,
) -> ApiResult<Read> {
    let Behind { place, .. } = behind(&talk, &caller, bus.files().as_deref(), &id, wanted.version)?;
    Ok(ok(aside(move || document::read(&place, wanted.head)).await?.map_err(ApiError::conflict)?))
}

#[derive(Debug, Default, Deserialize)]
struct PageAsked {
    version: Option<u32>,
    /// How the panel reaches this gateway: its own origin and the path before the gateway's. Behind the pass a second
    /// computer sees the home through, and behind a panel being developed, the gateway cannot know it.
    #[serde(default)]
    at: String,
    /// For a browser of the person's own («Открыть в браузере»).
    #[serde(default)]
    browser: bool,
}

async fn page(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    Uses(mcp): Uses<Arc<McpService>>,
    Uses(pages): Uses<Arc<ResultPages>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<PageAsked>,
) -> ApiResult<Value> {
    let held = Held::of(&talk, &caller, &id, body.version)?;
    let home_only = held.home_only(bus.files().as_deref())?;
    let Held { results, kept, version, .. } = held;
    let asked = PageOf { at: plain_at(&body.at), browser: body.browser, home_only };
    Ok(ok(address_of(results, &mcp, &pages, kept, version, asked).await?))
}

/// How a page is to be opened.
pub(super) struct PageOf {
    pub at: Option<String>,
    pub browser: bool,
    pub home_only: bool,
}

/// The address of a version's page, and what a connection's window is opened with.
pub(super) async fn address_of(
    results: Arc<Results>,
    mcp: &McpService,
    pages: &ResultPages,
    kept: Kept,
    version: Version,
    asked: PageOf,
) -> Result<Value, ApiError> {
    let PageOf { at, browser, home_only } = asked;
    let title = kept.title.clone();
    let of = Of { result: kept.id.clone(), version: version.version, at, browser };
    let gone = || ApiError::not_found(crate::tr!(works::version_is_gone));
    let mut window = Value::Null;
    let shows = match kept.kind.as_str() {
        PAGE => {
            let files = aside(move || results.files_of(&kept, &version).and_then(Shows::files));
            files.await?.ok_or_else(gone)?
        }
        WINDOW => {
            let data = results.data_of(&kept, &version).ok_or_else(gone)?;
            let html = results.file_of(&kept, &version);
            let html = html.and_then(|html| std::fs::read_to_string(html).ok()).ok_or_else(gone)?;
            let view = mcp.kept_view(&data);
            let shows = Shows::window(&html, &view.domains.allowed);
            window = json!(view);
            shows
        }
        _ => return Err(ApiError::conflict(crate::tr!(works::result_is_no_page))),
    };
    let address = pages.give(of, &title, shows, home_only);
    let mut answer = json!({ "address": address, "until": now_ms() + IDLE.as_millis() as u64 });
    if !window.is_null() {
        answer["window"] = window;
    }
    Ok(answer)
}

async fn save(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Versioned>,
) -> ApiResult<Value> {
    let principal = asker(&caller)?;
    let held = Held::of(&talk, &caller, &id, body.version)?;
    let files = files_of(&bus)?;
    let (place, _) = held.file(Some(&files))?;
    let (saved, name) = aside(move || {
        let name = held.saved_as();
        keep_in_documents(&files, &held.principal, |folder| match held.parts() {
            Some(parts) => copy_all(&parts, folder, name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem)),
            None => copy_into(&place, folder, &name),
        })
    })
    .await??;
    told_kept(&bus, &principal, caller.zone, &saved);
    Ok(ok(json!({ "address": saved, "name": name })))
}

/// A page with all it is made of, in a folder of its own.
fn copy_all(parts: &[(PathBuf, String)], folder: &FilePath, name: &str) -> std::io::Result<PathBuf> {
    let whole = free_name(folder, name);
    std::fs::create_dir(&whole)?;
    for (part, held_as) in parts {
        let (within, name) = held_as.rsplit_once('/').unwrap_or(("", held_as));
        let within = whole.join(within);
        std::fs::create_dir_all(&within)?;
        copy_into(part, &within, name)?;
    }
    Ok(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sort_names_its_kinds_and_an_unknown_one_is_refused() {
        assert!(kinds_of(None).unwrap().is_empty() && kinds_of(Some(" ")).unwrap().is_empty());
        assert_eq!(kinds_of(Some("plug")).unwrap(), ["card", "window"]);
        assert!(kinds_of(Some("apps")).unwrap().contains(&"skill".to_string()));
        assert!(kinds_of(Some("drafts")).is_err());
    }

    #[test]
    fn a_page_is_saved_whole_beside_what_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        std::fs::create_dir_all(from.join("img")).unwrap();
        std::fs::write(from.join("index.html"), "<img src=img/a.png>").unwrap();
        std::fs::write(from.join("img/a.png"), "png").unwrap();
        let parts = [(from.join("index.html"), "index.html".to_string()), (from.join("img/a.png"), "img/a.png".into())];
        let to = dir.path().join("Documents");
        std::fs::create_dir_all(to.join("Поездка")).unwrap();
        let saved = copy_all(&parts, &to, "Поездка").unwrap();
        assert_eq!(saved, to.join("Поездка (2)"));
        assert_eq!(std::fs::read_to_string(saved.join("img/a.png")).unwrap(), "png");
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(packed(&parts).unwrap())).unwrap();
        assert_eq!(zip.len(), 2);
        assert_eq!(zip.by_name("img/a.png").unwrap().size(), 3);
    }
}
