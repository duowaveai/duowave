//! Files attached at the chat's line, the files' side (docs/plans/chat-attach.md, 3.2). A file is held first in
//! `DATA_DIR/talk/attach/<id>/` under an id `a-<12 hex>`: uploaded by the panel, or copied from a path dropped on the
//! app's window. A file dropped from inside the home folder is not copied: it is used where it lies, and its folder's
//! tick «модели в облаке можно читать» decides whether the chip asks. When the message is sent, each file moves to the
//! chat's folder — a project's `Projects/<name>/`, the general chat's `Chat/` — « (2)», « (3)» before the extension
//! when its name is taken, and its text is read for the model. What stays held and unsent goes after 24 hours.
//!
//! The routes (the talk's right, `use:chat`; a guest may not attach):
//! - `POST /api/v1/talk/files?name=` with the bytes as the body → the held file (`Held`): 25 MB at most;
//! - `GET /api/v1/talk/files?ids=a-…,a-…` → the held files of these ids (the open chat reads a drop's);
//! - `DELETE /api/v1/talk/files/{id}` — a chip's cross;
//! - `GET /api/v1/talk/files/{id}/preview` → a held picture made small, as a JPEG.
//!
//! A station's own gateway takes no files: its chat has no files' floor, and the routes say so in words.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::{Deserialize, Serialize};

use crate::bus::providers::files::{places, text, Places};
use crate::bus::{Bus, BusFolders};
use crate::core::identity::permissions::use_of;
use crate::core::identity::{Principal, Role};
use crate::platform::http::{ok, ApiError, ApiResult, Caller, Uses};
use crate::skills::capabilities::CapabilityName;
use crate::talk::attach::{AttachedFile, Content, Held, Kind, TalkFiles, MOST_BYTES};
use crate::talk::chat::{Chat, PROJECTS};
use crate::talk::threads::{Thread, ThreadKind};
use crate::utils::time::now_ms;

/// The general chat's folder in the home folder (bus address `files/home/Chat`), «Чат» for people.
pub const CHAT_FOLDER: &str = "Chat";
/// A held file and its words, in its own folder of the holding place.
const META: &str = "meta.json";
const BYTES: &str = "file";
/// A held picture made small, its longer side.
const PREVIEW_SIDE: u32 = 160;

/// How a held file is kept.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Meta {
    name: String,
    size: u64,
    /// Whose it is: the person who uploaded it; none for a drop on the app's window (this computer's person).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
    /// A file dropped from inside the home folder: where it lies, used there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<PathBuf>,
    at: u64,
}

/// The home folder's files for the chat: held, placed, read.
pub struct HomeTalkFiles {
    bus: Arc<Bus>,
    /// Whether the model answering the chat sees pictures now: a picture's chip says so.
    sight: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl HomeTalkFiles {
    pub fn new(bus: Arc<Bus>, sight: Arc<dyn Fn() -> bool + Send + Sync>) -> Arc<HomeTalkFiles> {
        Arc::new(HomeTalkFiles { bus, sight })
    }

    fn files(&self) -> Result<Arc<crate::bus::providers::files::Files>, ApiError> {
        self.bus.files().ok_or_else(|| ApiError::conflict(crate::tr!("Домашняя папка ещё не готова.")))
    }

    /// The holding place: DATA_DIR/talk/attach.
    fn holding(places: &Places) -> PathBuf {
        places.files.parent().map(Path::to_path_buf).unwrap_or_default().join("talk").join("attach")
    }

    /// A new held file's folder and id; the old unsent ones go first.
    fn new_slot(&self, places: &Places) -> Result<(String, PathBuf), ApiError> {
        let holding = HomeTalkFiles::holding(places);
        sweep(&holding, places::TMP_TTL);
        let id = format!("a-{}", hex::encode(crate::utils::ids::random_bytes(6)));
        let dir = holding.join(&id);
        std::fs::create_dir_all(&dir).map_err(|error| ApiError::internal(error.to_string()))?;
        Ok((id, dir))
    }

    fn meta(places: &Places, id: &str) -> Option<(PathBuf, Meta)> {
        if !valid_id(id) {
            return None;
        }
        let dir = HomeTalkFiles::holding(places).join(id);
        let meta = serde_json::from_slice(&std::fs::read(dir.join(META)).ok()?).ok()?;
        Some((dir, meta))
    }

    /// A held file a person may use: their own, or one dropped on this computer's window.
    fn mine(places: &Places, principal: &Principal, id: &str) -> Result<(PathBuf, Meta), ApiError> {
        HomeTalkFiles::meta(places, id)
            .filter(|(_, meta)| meta.owner.as_deref().is_none_or(|owner| owner == principal.id))
            .ok_or_else(|| ApiError::not_found(crate::tr!("Такого файла нет: добавьте его ещё раз.")))
    }

    /// The chip of a held file: its kind, whether the cloud gets it and whether the chip asks.
    fn view(&self, id: &str, meta: &Meta) -> Held {
        let files = self.bus.files();
        let cloud = files.as_ref().is_some_and(|files| files.leaving().1);
        let (place, ask) = match (&meta.source, &files) {
            (Some(source), Some(files)) => {
                let place = home_place(files.places(), source);
                let closed = place.as_deref().and_then(folder_address).is_some_and(|folder| !files.may_model(&folder));
                (place, cloud && closed)
            }
            _ => (None, false),
        };
        Held {
            id: id.to_string(),
            name: meta.name.clone(),
            size: meta.size,
            kind: kind_of(&meta.name),
            cloud,
            ask,
            sees: (self.sight)(),
            place,
        }
    }

    /// One file of a message moved to the chat's folder (or left where it lies in the home folder) and read.
    fn place(
        &self,
        files: &crate::bus::providers::files::Files,
        folder: &Path,
        id: &str,
        given: &[String],
        dir: &Path,
        meta: Meta,
    ) -> Result<AttachedFile, ApiError> {
        let places = files.places();
        let path = match &meta.source {
            Some(source) => source.clone(),
            None => {
                let target = free_name(folder, &meta.name);
                move_file(&dir.join(BYTES), &target).map_err(|error| {
                    ApiError::new(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        crate::tr!("Файл «{name}» не положить в папку: {error}", name = meta.name, error = error),
                    )
                })?;
                target
            }
        };
        let _ = std::fs::remove_dir_all(dir);
        let place = home_place(places, &path).unwrap_or_else(|| meta.name.clone());
        let address = address_of(&place);
        let kind = kind_of(&meta.name);
        let cloud = files.leaving().1;
        let closed = meta.source.is_some()
            && folder_address(&place).is_some_and(|folder| !files.may_model(&folder))
            && cloud
            && !given.iter().any(|given| given == id);
        let content = if closed { Content::Withheld } else { content_of(&path, &meta.name, kind) };
        let name = path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or(meta.name);
        Ok(AttachedFile { id: id.to_string(), name, place, address, path, size: meta.size, kind, content })
    }
}

impl TalkFiles for HomeTalkFiles {
    fn hold(&self, principal: &Principal, name: &str, bytes: &[u8]) -> Result<Held, ApiError> {
        if principal.role == Some(Role::Guest) {
            return Err(ApiError::forbidden(crate::tr!("Гость не может добавлять файлы в чат.")));
        }
        let name = file_name(name);
        if bytes.len() as u64 > MOST_BYTES {
            return Err(too_big());
        }
        let files = self.files()?;
        let (id, dir) = self.new_slot(files.places())?;
        let meta =
            Meta { name, size: bytes.len() as u64, owner: Some(principal.id.clone()), source: None, at: now_ms() };
        let written = std::fs::write(dir.join(BYTES), bytes)
            .and_then(|_| std::fs::write(dir.join(META), serde_json::to_vec(&meta).unwrap_or_default()));
        if let Err(error) = written {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(ApiError::internal(error.to_string()));
        }
        Ok(self.view(&id, &meta))
    }

    fn hold_paths(&self, paths: &[PathBuf]) -> Vec<Held> {
        let Ok(files) = self.files() else { return Vec::new() };
        let places = files.places();
        let mut held = Vec::new();
        for path in paths.iter().filter(|path| path.is_file()) {
            let size = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
            if size > MOST_BYTES {
                tracing::info!(target: "chat", "a dropped file over {} MB is not attached", MOST_BYTES / 1024 / 1024);
                continue;
            }
            let name = file_name(&path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default());
            let Ok((id, dir)) = self.new_slot(places) else { continue };
            // A file of the home folder is used where it lies; any other is copied now: it may go before the send.
            let inside = home_place(places, path).is_some();
            let copied = inside || std::fs::copy(path, dir.join(BYTES)).is_ok();
            let meta = Meta { name, size, owner: None, source: inside.then(|| path.clone()), at: now_ms() };
            if !copied || std::fs::write(dir.join(META), serde_json::to_vec(&meta).unwrap_or_default()).is_err() {
                tracing::warn!(target: "chat", "a dropped file is not held");
                let _ = std::fs::remove_dir_all(&dir);
                continue;
            }
            held.push(self.view(&id, &meta));
        }
        held
    }

    fn held(&self, principal: &Principal, ids: &[String]) -> Vec<Held> {
        let Ok(files) = self.files() else { return Vec::new() };
        ids.iter()
            .filter_map(|id| {
                HomeTalkFiles::mine(files.places(), principal, id).ok().map(|(_, meta)| self.view(id, &meta))
            })
            .collect()
    }

    fn forget(&self, principal: &Principal, id: &str) -> Result<(), ApiError> {
        let files = self.files()?;
        let (dir, _) = HomeTalkFiles::mine(files.places(), principal, id)?;
        std::fs::remove_dir_all(dir).map_err(|error| ApiError::internal(error.to_string()))
    }

    fn preview(&self, principal: &Principal, id: &str) -> Result<Vec<u8>, ApiError> {
        let files = self.files()?;
        let (dir, meta) = HomeTalkFiles::mine(files.places(), principal, id)?;
        if kind_of(&meta.name) != Kind::Picture {
            return Err(ApiError::not_found(crate::tr!("У этого файла нет картинки.")));
        }
        let source = meta.source.clone().unwrap_or_else(|| dir.join(BYTES));
        let kept = files.places().files.parent().map(Path::to_path_buf).unwrap_or_default().join("folder-previews");
        crate::utils::preview::preview(&source, PREVIEW_SIDE, &kept).map_err(ApiError::bad_request)
    }

    fn take(
        &self,
        principal: &Principal,
        thread: &Thread,
        ids: &[String],
        given: &[String],
    ) -> Result<Vec<AttachedFile>, ApiError> {
        let files = self.files()?;
        let places = files.places();
        let held: Vec<(String, PathBuf, Meta)> = ids
            .iter()
            .map(|id| HomeTalkFiles::mine(places, principal, id).map(|(dir, meta)| (id.clone(), dir, meta)))
            .collect::<Result<_, _>>()?;
        let folder = chat_folder(places, thread);
        std::fs::create_dir_all(&folder).map_err(|error| ApiError::internal(error.to_string()))?;
        held.into_iter().map(|(id, dir, meta)| self.place(&files, &folder, &id, given, &dir, meta)).collect()
    }
}

/// The folder a chat's files go to: a project's `Projects/<name>`, the general chat's `Chat`.
fn chat_folder(places: &Places, thread: &Thread) -> PathBuf {
    match thread.kind {
        ThreadKind::Project => {
            let name = thread.folder.clone().unwrap_or_else(|| super::chat::folder_name(&thread.title));
            places.home.join(PROJECTS).join(name)
        }
        _ => places.home.join(CHAT_FOLDER),
    }
}

/// A held id: `a-` and twelve hex digits; nothing else names a folder of the holding place.
fn valid_id(id: &str) -> bool {
    id.len() == 14 && id.starts_with("a-") && id[2..].chars().all(|c| c.is_ascii_hexdigit())
}

/// A file's own name, safe for any disk: no folders in it, no control characters; «file» when nothing is left.
fn file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = last
        .chars()
        .map(|c| if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.').chars().take(120).collect::<String>();
    if trimmed.is_empty() {
        "file".into()
    } else {
        trimmed
    }
}

/// A name not taken in a folder: «смета.csv», then «смета (2).csv», «смета (3).csv»… (a card's file saved into
/// «Документы» is named the same way, client/files.rs).
pub(crate) fn free_name(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if first.symlink_metadata().is_err() {
        return first;
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    (2..10_000)
        .map(|n| folder.join(format!("{stem} ({n}){extension}")))
        .find(|path| path.symlink_metadata().is_err())
        .unwrap_or(first)
}

/// A file moved: renamed when it can be, else copied and the held one removed.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    std::fs::remove_file(from)
}

/// Where a path lies in the home folder, as people read it (`Projects/Ремонт/смета.csv`); none outside it.
fn home_place(places: &Places, path: &Path) -> Option<String> {
    let home = places.home.canonicalize().unwrap_or_else(|_| places.home.clone());
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let rest = real.strip_prefix(&home).ok()?;
    let parts: Vec<String> = rest.components().map(|part| part.as_os_str().to_string_lossy().to_string()).collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The bus address of a place in the home folder: a project's `files/project/<name>/…`, else `files/home/…`.
fn address_of(place: &str) -> String {
    match place.strip_prefix(&format!("{PROJECTS}/")) {
        Some(rest) => format!("files/project/{rest}"),
        None => format!("files/home/{place}"),
    }
}

/// The folder whose rule holds for a place: `files/project/<name>`, `files/home/<folder>`.
fn folder_address(place: &str) -> Option<crate::bus::address::Address> {
    let mut parts = place.split('/');
    let first = parts.next()?;
    let folder =
        if first == PROJECTS { format!("files/project/{}", parts.next()?) } else { format!("files/home/{first}") };
    crate::bus::address::Address::parse(&folder).ok()
}

/// A file's kind for its thumbnail: a picture, a document, another file.
pub fn kind_of(name: &str) -> Kind {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    if crate::utils::preview::picture(name) || matches!(extension.as_str(), "bmp" | "tif" | "tiff" | "svg") {
        Kind::Picture
    } else if text::readable(name) || matches!(extension.as_str(), "xls" | "doc" | "odt" | "pages" | "numbers") {
        Kind::Document
    } else {
        Kind::Other
    }
}

/// What the model gets of a placed file.
fn content_of(path: &Path, name: &str, kind: Kind) -> Content {
    if kind == Kind::Picture {
        return Content::Picture;
    }
    let lower = name.to_lowercase();
    if lower.ends_with(".xls") {
        return Content::Unread(crate::tr!("старый формат Excel: сохраните его как .xlsx или CSV"));
    }
    if !text::readable(name) {
        return Content::Other;
    }
    match text::text_of(path) {
        Ok(text) => Content::Text(text),
        Err(why) if lower.ends_with(".pdf") && why == crate::tr!("в этом PDF нет текста — похоже, это скан") => {
            Content::Scan
        }
        Err(why) => Content::Unread(why),
    }
}

/// The held files older than their time go.
fn sweep(holding: &Path, ttl: Duration) {
    let now = SystemTime::now();
    for entry in std::fs::read_dir(holding).into_iter().flatten().flatten() {
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|modified| now.duration_since(modified).unwrap_or_default() > ttl);
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn too_big() -> ApiError {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        crate::tr!("Файл больше {max} МБ: так его не добавить.", max = MOST_BYTES / 1024 / 1024),
    )
}

crate::route_needs!(Arc<Chat>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route(
            "/api/v1/talk/files",
            get(list).post(upload).layer(DefaultBodyLimit::max(MOST_BYTES as usize + 64 * 1024)),
        )
        .route("/api/v1/talk/files/{id}", axum::routing::delete(remove))
        .route("/api/v1/talk/files/{id}/preview", get(preview))
}

/// The files' floor of this gateway, and the person who may attach.
fn floor(chat: &Chat, caller: &Caller) -> Result<(Arc<dyn TalkFiles>, Principal), ApiError> {
    let principal = caller.permitted(&use_of(CapabilityName::Chat))?.clone();
    let files = chat.files().ok_or_else(|| ApiError::conflict(crate::tr!("На колонке файлы в чат не добавить.")))?;
    Ok((files, principal))
}

#[derive(Debug, Deserialize)]
struct UploadQuery {
    name: Option<String>,
}

async fn upload(
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Query(query): Query<UploadQuery>,
    bytes: Bytes,
) -> ApiResult<Held> {
    let (files, principal) = floor(&chat, &caller)?;
    let name = query.name.unwrap_or_default();
    if bytes.len() as u64 > MOST_BYTES {
        return Err(too_big());
    }
    let held = tokio::task::spawn_blocking(move || files.hold(&principal, &name, &bytes))
        .await
        .map_err(|error| ApiError::internal(error.to_string()))??;
    Ok(ok(held))
}

async fn list(
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Vec<Held>> {
    let (files, principal) = floor(&chat, &caller)?;
    let ids: Vec<String> = query
        .get("ids")
        .map(|ids| ids.split(',').map(str::trim).filter(|id| !id.is_empty()).map(str::to_string).collect())
        .unwrap_or_default();
    Ok(ok(files.held(&principal, &ids)))
}

async fn remove(
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<serde_json::Value> {
    let (files, principal) = floor(&chat, &caller)?;
    files.forget(&principal, &id)?;
    Ok(ok(serde_json::json!({ "removed": id })))
}

async fn preview(
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    let (files, principal) = floor(&chat, &caller)?;
    let jpeg = tokio::task::spawn_blocking(move || files.preview(&principal, &id))
        .await
        .map_err(|error| ApiError::internal(error.to_string()))??;
    let mut response = (StatusCode::OK, jpeg).into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"));
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=3600"));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_gets_its_number_before_the_extension() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(free_name(dir.path(), "смета.csv"), dir.path().join("смета.csv"));
        std::fs::write(dir.path().join("смета.csv"), "1").unwrap();
        assert_eq!(free_name(dir.path(), "смета.csv"), dir.path().join("смета (2).csv"));
        std::fs::write(dir.path().join("смета (2).csv"), "2").unwrap();
        assert_eq!(free_name(dir.path(), "смета.csv"), dir.path().join("смета (3).csv"));
        std::fs::write(dir.path().join("README"), "r").unwrap();
        assert_eq!(free_name(dir.path(), "README"), dir.path().join("README (2)"));
    }

    #[test]
    fn names_ids_kinds_and_places_are_read_safely() {
        assert_eq!(file_name("../../etc/passwd"), "passwd");
        assert_eq!(file_name("C:\\Users\\me\\отчёт.pdf"), "отчёт.pdf");
        assert_eq!(file_name(".hidden"), "hidden");
        assert_eq!(file_name(""), "file");
        assert!(valid_id("a-0123456789ab"));
        for wrong in ["a-0123456789a", "b-0123456789ab", "a-../../etc/xx", "a-0123456789aZ"] {
            assert!(!valid_id(wrong), "{wrong}");
        }
        assert_eq!(kind_of("кот.JPG"), Kind::Picture);
        assert_eq!(kind_of("смета.xlsx"), Kind::Document);
        assert_eq!(kind_of("договор.pdf"), Kind::Document);
        assert_eq!(kind_of("архив.zip"), Kind::Other);
        assert_eq!(address_of("Projects/Ремонт/смета.csv"), "files/project/Ремонт/смета.csv");
        assert_eq!(address_of("Chat/кот.jpg"), "files/home/Chat/кот.jpg");
        assert_eq!(folder_address("Documents/a/b.txt").map(|a| a.to_string()).as_deref(), Some("files/home/Documents"));
        assert_eq!(folder_address("Projects/Ремонт/x").map(|a| a.to_string()).as_deref(), Some("files/project/Ремонт"));
    }

    #[test]
    fn unsent_files_go_after_their_time() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a-000000000001")).unwrap();
        sweep(dir.path(), Duration::from_secs(3600));
        assert!(dir.path().join("a-000000000001").exists(), "a fresh one stays");
        sweep(dir.path(), Duration::ZERO);
        std::thread::sleep(Duration::from_millis(5));
        sweep(dir.path(), Duration::ZERO);
        assert!(!dir.path().join("a-000000000001").exists());
    }
}
