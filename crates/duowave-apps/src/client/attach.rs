//! Files attached at the chat's line, the files' side (docs/plans/chat-attach.md, 3.2). A file is held first in
//! `DATA_DIR/talk/attach/<id>/` under an id `a-<12 hex>`: uploaded by the panel, or copied from a path dropped on the
//! app's window. A file dropped from inside the home folder is not copied: it is used where it lies, and its folder's
//! tick «модели в облаке можно читать» decides whether the chip asks. When the message is sent, each file moves to the
//! chat's folder — a project's `Projects/<name>/`, the general chat's `Chat/` — « (2)», « (3)» before the extension
//! when its name is taken, and its text is read for the model. What stays held and unsent goes after 24 hours.
//!
//! The routes (the talk's right, `use:chat`; a guest may not attach):
//! - `POST /api/v1/talk/files?name=` with the bytes as the body → the held file (`Held`). Of any size: the bytes go to
//!   the disk as they come, while `LEFT_FREE` of it stays free;
//! - `POST /api/v1/talk/files/begin {name, size}` → `{id, piece}`, then `POST /api/v1/talk/files/<id>/piece?at=` with at
//!   most `piece` bytes, one after another → `{received, held?}`: the same for a big file. One request of a phone away
//!   from home, or of a second computer's panel, carries 16 MB at most (helpers/link.rs `BODY_MAX`), and a piece that
//!   did not come is sent again alone;
//! - `GET /api/v1/talk/files/room` → the room there is, asked before a big upload, and whether this computer's app can
//!   show the system's window to pick files;
//! - `POST /api/v1/talk/files/pick` — that window, for a panel on this computer: the picked files are taken by their
//!   paths, as dropped ones are, with no upload;
//! - `GET /api/v1/talk/files?ids=a-…,a-…` → the held files of these ids (the open chat reads a drop's);
//! - `DELETE /api/v1/talk/files/{id}` — a chip's cross;
//! - `GET /api/v1/talk/files/{id}/preview` → a held picture made small, as a JPEG;
//! - `POST /api/v1/talk/files/{id}/frame?at=` with a JPEG: a frame of a held film at one of the seconds its `frames`
//!   name, where this computer cannot cut the film itself (gateway/media/frames.rs).
//!
//! A station's own gateway takes no files: its chat has no files' floor, and the routes say so in words.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::{Deserialize, Serialize};

use crate::bus::address::Address;
use crate::bus::providers::files::{find, places, text, Places};
use crate::bus::{Bus, BusFolders, Trail};
use crate::core::identity::permissions::use_of;
use crate::core::identity::principal::household_principal;
use crate::core::identity::{Principal, Role};
use crate::gateway::media::{frames, Grant};
use crate::mcp::agent_media::AGENT_FOLDER;
use crate::platform::http::{ok, ApiError, ApiResult, Body as Said, Caller, Uses, Zone};
use crate::skills::capabilities::CapabilityName;
use crate::talk::attach::{
    AttachedFile, Content, Film, Goes, Held, HeldPaths, Kind, Output, Place, Received, Snapshot, Stamp, Taken,
    TalkFiles, LEFT_FREE,
};
use crate::talk::chat::{Chat, PROJECTS};
use crate::talk::subject::{sight_of, Sight, FRAMES};
use crate::talk::threads::{Thread, ThreadKind};
use crate::utils::time::now_ms;

/// The general chat's folder in the home folder (bus address `files/home/Chat`), «Чат» for people.
pub const CHAT_FOLDER: &str = "Chat";
/// A held file and its words, in its own folder of the holding place.
const META: &str = "meta.json";
const BYTES: &str = "file";
/// An upload while it comes.
const PART: &str = "part";
/// What is known of a file that comes in pieces, until the last of them.
const COMING: &str = "coming.json";
/// The biggest piece, in bytes: half of what one request carries over the home's link.
const PIECE: usize = 8 * 1024 * 1024;
/// A frame a screen made, in bytes: 640 pixels are some 60 KB.
const FRAME_MOST: usize = 2 * 1024 * 1024;
/// How often an upload looks at the room left, in bytes received.
const LOOK_EVERY: usize = 64 * 1024 * 1024;
/// The small picture of a mark is at most this big, in bytes.
const SMALL_PICTURE: u64 = 25 * 1024 * 1024;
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

/// `coming.json` of a file that comes in pieces: what it will be, and who sends it.
#[derive(Debug, Serialize, Deserialize)]
struct Coming {
    name: String,
    size: u64,
    owner: String,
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
        self.bus.files().ok_or_else(|| ApiError::conflict(crate::tr!(plugins::home_folder_is)))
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

    /// A file that comes in pieces, for the person who sends it.
    fn coming(places: &Places, principal: &Principal, id: &str) -> Option<(PathBuf, Coming)> {
        let dir = HomeTalkFiles::holding(places).join(Some(id).filter(|id| valid_id(id))?);
        let coming: Coming = serde_json::from_slice(&std::fs::read(dir.join(COMING)).ok()?).ok()?;
        (coming.owner == principal.id).then_some((dir, coming))
    }

    /// A held file a person may use: their own, or one dropped on this computer's window.
    fn mine(places: &Places, principal: &Principal, id: &str) -> Result<(PathBuf, Meta), ApiError> {
        HomeTalkFiles::meta(places, id)
            .filter(|(_, meta)| meta.owner.as_deref().is_none_or(|owner| owner == principal.id))
            .ok_or_else(|| ApiError::not_found(crate::tr!(plugins::there_is_no_such_file)))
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
        // Its frames are for a model that sees: a film the computer cannot cut is cut by the screen that has it.
        let film = (sight_of(&meta.name) == Sight::Film && !frames::cuts(&meta.name)).then(|| {
            let bytes = match (&meta.source, &files) {
                (Some(source), _) => source.clone(),
                (None, Some(files)) => HomeTalkFiles::holding(files.places()).join(id).join(BYTES),
                (None, None) => PathBuf::new(),
            };
            let link = files.as_ref().filter(|_| meta.owner.is_none());
            let link = link.and_then(|files| files.media().give(&bytes, Grant { app: None, home_only: true }).ok());
            (frames::evenly(frames::seconds(&bytes), FRAMES), link.map(|link| link.url))
        });
        let (frames, film) = film.unwrap_or_default();
        Held {
            id: id.to_string(),
            name: meta.name.clone(),
            size: meta.size,
            kind: kind_of(&meta.name),
            cloud,
            ask,
            sees: (self.sight)(),
            place,
            frames,
            film,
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
                        crate::tr!(plugins::file_name_could, name = meta.name, error = error),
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
    fn hold(&self, principal: &Principal, name: &str, received: &Path) -> Result<Held, ApiError> {
        not_a_guest(principal)?;
        let slot = received.parent().and_then(|dir| Some((dir.file_name()?.to_str()?.to_string(), dir.to_path_buf())));
        let (id, dir) = slot.filter(|(id, _)| valid_id(id)).ok_or_else(|| ApiError::internal("not a place of ours"))?;
        let size = std::fs::metadata(received).map(|meta| meta.len()).unwrap_or(0);
        let meta = Meta { name: file_name(name), size, owner: Some(principal.id.clone()), source: None, at: now_ms() };
        let written = std::fs::rename(received, dir.join(BYTES))
            .and_then(|_| std::fs::write(dir.join(META), serde_json::to_vec(&meta).unwrap_or_default()));
        if let Err(error) = written {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(ApiError::internal(error.to_string()));
        }
        Ok(self.view(&id, &meta))
    }

    fn receiving(&self) -> Result<PathBuf, ApiError> {
        let files = self.files()?;
        let dir = self.new_slot(files.places())?.1;
        Ok(dir.join(PART))
    }

    fn begin(&self, principal: &Principal, name: &str, size: u64) -> Result<String, ApiError> {
        not_a_guest(principal)?;
        if let Some(room) = self.room().filter(|room| size > *room) {
            return Err(no_room(room));
        }
        let received = self.receiving()?;
        let dir = received.parent().unwrap_or(&received);
        let coming = Coming { name: file_name(name), size, owner: principal.id.clone() };
        std::fs::File::create(&received)
            .and_then(|_| std::fs::write(dir.join(COMING), serde_json::to_vec(&coming).unwrap_or_default()))
            .map_err(|error| ApiError::internal(error.to_string()))?;
        Ok(dir.file_name().map(|id| id.to_string_lossy().to_string()).unwrap_or_default())
    }

    fn piece(&self, principal: &Principal, id: &str, at: u64, bytes: &[u8]) -> Result<Received, ApiError> {
        use std::io::{Seek, SeekFrom, Write};
        let files = self.files()?;
        let received = at.saturating_add(bytes.len() as u64);
        let Some((dir, coming)) = HomeTalkFiles::coming(files.places(), principal, id) else {
            // The answer to the last piece was lost on its way, and the piece came again.
            let (_, meta) = HomeTalkFiles::mine(files.places(), principal, id)?;
            let over = !bytes.is_empty() && meta.size == received;
            let held = over.then(|| self.view(id, &meta));
            let held = held.ok_or_else(|| ApiError::not_found(crate::tr!(plugins::there_is_no_such_file)))?;
            return Ok(Received { received, held: Some(held) });
        };
        let broken = |error: std::io::Error| ApiError::internal(error.to_string());
        let mut file = std::fs::File::options().write(true).open(dir.join(PART)).map_err(broken)?;
        let here = file.metadata().map_err(broken)?.len();
        if at > here || received > coming.size {
            return Err(ApiError::conflict(format!("this piece does not follow: {here} of {} are here", coming.size)));
        }
        if self.room() == Some(0) {
            return Err(no_room(0));
        }
        // An old piece that came late changes nothing after it.
        file.seek(SeekFrom::Start(at)).map_err(broken)?;
        file.write_all(bytes).map_err(broken)?;
        drop(file);
        if received < coming.size {
            return Ok(Received { received, held: None });
        }
        let held = self.hold(principal, &coming.name, &dir.join(PART))?;
        let _ = std::fs::remove_file(dir.join(COMING));
        Ok(Received { received, held: Some(held) })
    }

    fn room(&self) -> Option<u64> {
        let holding = HomeTalkFiles::holding(self.files().ok()?.places());
        let free = crate::operations::system_memory::free_disk_mb(&holding)? * 1024 * 1024;
        Some(free.saturating_sub(LEFT_FREE))
    }

    fn hold_paths(&self, paths: &[PathBuf]) -> HeldPaths {
        let Ok(files) = self.files() else { return HeldPaths::default() };
        let places = files.places();
        let mut taken = HeldPaths::default();
        for path in paths.iter().filter(|path| path.is_file()) {
            let size = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
            // A file of the home folder is used where it lies: a film is talked about too.
            let inside = home_place(places, path).is_some();
            let name = file_name(&path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default());
            let Ok((id, dir)) = self.new_slot(places) else { continue };
            // Any other is copied now: it may go before the send. A clone takes no room; a copy from another disk does.
            let bytes = dir.join(BYTES);
            let cloned = inside || crate::files::clone::clone(path, &bytes).unwrap_or(false);
            if !cloned && self.room().is_some_and(|room| size > room) {
                tracing::info!(target: "chat", "the disk has no room for a dropped file");
                let _ = std::fs::remove_dir_all(&dir);
                taken.no_room = true;
                continue;
            }
            let copied = cloned || std::fs::copy(path, &bytes).is_ok();
            let meta = Meta { name, size, owner: None, source: inside.then(|| path.clone()), at: now_ms() };
            if !copied || std::fs::write(dir.join(META), serde_json::to_vec(&meta).unwrap_or_default()).is_err() {
                tracing::warn!(target: "chat", "a dropped file is not held");
                let _ = std::fs::remove_dir_all(&dir);
                continue;
            }
            taken.held.push(self.view(&id, &meta));
        }
        taken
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
        // A file still coming goes as well.
        let dir = match HomeTalkFiles::coming(files.places(), principal, id) {
            Some((dir, _)) => dir,
            None => HomeTalkFiles::mine(files.places(), principal, id)?.0,
        };
        std::fs::remove_dir_all(dir).map_err(|error| ApiError::internal(error.to_string()))
    }

    fn preview(&self, principal: &Principal, id: &str) -> Result<Vec<u8>, ApiError> {
        let files = self.files()?;
        let (dir, meta) = HomeTalkFiles::mine(files.places(), principal, id)?;
        if kind_of(&meta.name) != Kind::Picture {
            return Err(ApiError::not_found(crate::tr!(plugins::this_file_has)));
        }
        let source = meta.source.clone().unwrap_or_else(|| dir.join(BYTES));
        crate::utils::preview::preview(&source, PREVIEW_SIDE, &previews(files.places())).map_err(ApiError::bad_request)
    }

    fn frame(&self, principal: &Principal, id: &str, at: f64, picture: &[u8]) -> Result<bool, ApiError> {
        let files = self.files()?;
        let (dir, meta) = HomeTalkFiles::mine(files.places(), principal, id)?;
        let film = meta.source.unwrap_or_else(|| dir.join(BYTES));
        let asked = frames::evenly(frames::seconds(&film), FRAMES);
        let asked = sight_of(&meta.name) == Sight::Film && asked.iter().any(|known| (known - at).abs() < 0.01);
        Ok(asked && frames::put(&film, at, picture, &previews(files.places())))
    }

    fn held_bytes(&self, principal: &Principal, id: &str) -> Result<Vec<u8>, String> {
        let files = self.files().map_err(|error| error.to_string())?;
        let (dir, meta) = HomeTalkFiles::mine(files.places(), principal, id).map_err(|error| error.to_string())?;
        if meta.size > SMALL_PICTURE {
            return Err("too big for a small picture".into());
        }
        std::fs::read(meta.source.unwrap_or_else(|| dir.join(BYTES))).map_err(|error| error.to_string())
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

    fn file_at(&self, address: &str) -> Option<PathBuf> {
        let files = self.files().ok()?;
        let parsed = crate::bus::address::Address::parse(address).ok()?;
        let spot = files.places().spot(&parsed)?;
        // Inside its folder after every link: an agent that may write there must not name a file of the computer by one.
        crate::bus::providers::files::path::existing(&spot.root, &spot.rest).ok().filter(|real| real.is_file())
    }

    fn text_at(&self, file: &Path) -> Option<String> {
        let name = file.file_name()?.to_string_lossy();
        text::readable(&name).then(|| text::text_of(file).ok()).flatten()
    }

    fn may_read(&self, file: &Path) -> bool {
        let Ok(files) = self.files() else { return false };
        let folder = home_place(files.places(), file).as_deref().and_then(folder_address);
        folder.is_some_and(|folder| files.may_model(&folder))
    }

    fn may_leave(&self, file: &Path) -> bool {
        let Ok(files) = self.files() else { return false };
        let folder = home_place(files.places(), file).as_deref().and_then(folder_address);
        folder.is_some_and(|folder| files.rule(&folder).model)
    }

    fn film(&self, file: &Path, at: &[f64], most: usize) -> Film {
        let Ok(files) = self.files() else { return Film::default() };
        let seconds = frames::seconds(file);
        // A screen made them all: some of these when fewer are asked.
        let by_screen = at.is_empty() && !frames::cuts(&file.to_string_lossy());
        let at = match at {
            [] => frames::evenly(seconds, if by_screen { FRAMES } else { most }),
            at => at.to_vec(),
        };
        let mut found = frames::frames(file, &at, &previews(files.places()));
        if by_screen && found.len() > most {
            let every = found.len().div_ceil(most.max(1));
            found = found.into_iter().step_by(every).collect();
        }
        Film { seconds, frames: found.into_iter().map(|frame| (frame.at, frame.jpeg)).collect() }
    }

    fn glance(&self, address: &str) -> Option<crate::talk::attach::Glance> {
        let path = self.file_at(address)?;
        let name = path.file_name()?.to_string_lossy().to_string();
        Some(crate::talk::attach::Glance { lines: first_lines(&path, &name), folder: folder_shown(address), name })
    }

    fn made_in(&self, work: &str, output: Option<&Output>) -> Vec<(String, String)> {
        let Ok(files) = self.files() else { return Vec::new() };
        if let Some(output) = output {
            return made_in_output(files.places(), output);
        }
        let Some(folder) = files.places().work(work) else { return Vec::new() };
        let Ok(entries) = std::fs::read_dir(&folder) else { return Vec::new() };
        let mut found: Vec<(String, String)> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.metadata().is_ok_and(|meta| meta.is_file() && meta.len() > 0))
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            // A card's pictures are copied here too: they are the card's, not things the work made.
            .filter(|name| !name.starts_with('.') && kind_of(name) != Kind::Picture)
            .map(|name| (format!("files/{}/{work}/{name}", places::WORKS), name))
            .collect();
        found.sort();
        found
    }

    fn snapshot(&self, place: &Place) -> Option<Snapshot> {
        let files = self.files().ok()?;
        snapshot_of(&folder_of(files.places(), place)?)
    }

    fn folder_at(&self, place: &Place) -> Option<(PathBuf, String)> {
        let files = self.files().ok()?;
        let folder = folder_of(files.places(), place)?;
        Some(match place {
            Place::Project(name) => (folder, format!("files/project/{name}")),
            Place::Task(name) => (folder, format!("files/home/{AGENT_FOLDER}/{name}")),
        })
    }

    fn address_at(&self, file: &Path) -> Option<String> {
        home_place(self.files().ok()?.places(), file).map(|place| address_of(&place))
    }

    fn place_for(&self, address: &str) -> Option<PathBuf> {
        let files = self.files().ok()?;
        let spot = files.places().spot(&Address::parse(address).ok()?)?;
        crate::bus::providers::files::path::writable(&spot.root, &spot.rest).ok()
    }

    fn copies_folder(&self) -> Option<PathBuf> {
        Some(self.files().ok()?.places().home.join(AGENT_FOLDER).join(CHAT_FOLDER))
    }

    fn take_to_project(&self, goes: &Goes) -> Result<Taken, String> {
        let files = self.files().map_err(|error| error.message)?;
        let taken = super::task_files::take(files.places(), goes)?;
        // «Папки» and whoever listens hear of them, as of any files put there.
        if let (false, Ok(folder)) =
            (taken.steps.is_empty(), Address::parse(&format!("files/project/{}", goes.project)))
        {
            self.bus.tell(
                Trail::principal(&household_principal(Role::Member, None)),
                folder,
                "file.added",
                serde_json::json!({ "files": taken.steps.len() }),
            );
        }
        Ok(taken)
    }

    fn put_back(&self, taken: &Taken) {
        super::task_files::put_back(taken);
    }

    fn output_count(&self, project: &str) -> Option<usize> {
        let files = self.files().ok()?;
        let folder = files.places().output(project)?;
        let entries = std::fs::read_dir(folder).ok()?;
        Some(
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
                .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
                .count(),
        )
    }

    /// As a card's «Сохранить в «Документы»» (client/files.rs, `keep_copy`): the folders' rules, a free name, and
    /// «Папки» told of the copy.
    fn keep(&self, principal: &Principal, address: &str, remote: bool) -> Result<String, ApiError> {
        if principal.role == Some(Role::Guest) {
            return Err(ApiError::forbidden(crate::tr!(works::guest_cannot_save)));
        }
        let zone = if remote { crate::platform::http::Zone::Remote } else { crate::platform::http::Zone::Local };
        let (saved, name) = super::files::keep_copy(&*self.files()?, principal, zone, address)?;
        super::files::told_kept(&self.bus, principal, zone, &saved);
        let shown = places::label(DOCUMENTS).unwrap_or_else(|| DOCUMENTS.to_string());
        Ok(format!("{shown}/{name}"))
    }
}

/// What a work made in a folder (docs/plans/projects-board.md, decision 10): the files new or changed in the project's
/// folder from the work's start to its end, in its subfolders too — `output`, where a card's file lands, and wherever
/// the agent wrote with its own shell (the hand check of 11.12, N34: «коробки.md» in the project's folder itself) —, by
/// the folder as the work found it (`Output::before`) and as it is now. A work with no start to compare with — begun
/// before a restart, or in a folder too big to see whole — keeps the earlier rule: the files of `output` written while
/// it ran. A task's own folder in `Agent` has no `output`: there the files at its top. An empty file is no thing made: an
/// agent leaves one where it meant to write (the hand check of 24.12).
fn made_in_output(places: &Places, output: &Output) -> Vec<(String, String)> {
    let Some(folder) = folder_of(places, &output.place) else { return Vec::new() };
    let (prefix, top) = match &output.place {
        Place::Project(name) => (format!("files/project/{name}"), Some(places::OUTPUT)),
        Place::Task(name) => (format!("files/home/{AGENT_FOLDER}/{name}"), None),
    };
    let now = output.before.as_ref().and_then(|_| snapshot_of(&folder));
    let mut found: Vec<(String, String)> = match (&output.before, now) {
        (Some(before), Some(now)) => now
            .files
            .into_iter()
            .filter(|(path, stamp)| stamp.size > 0 && before.files.get(path) != Some(stamp))
            .map(|(path, _)| {
                let name = path.rsplit('/').next().unwrap_or(&path).to_string();
                (format!("{prefix}/{path}"), name)
            })
            .collect(),
        _ => {
            let (folder, prefix) = match top {
                Some(top) => (folder.join(top), format!("{prefix}/{top}")),
                None => (folder, prefix),
            };
            written_while(&folder, output).into_iter().map(|name| (format!("{prefix}/{name}"), name)).collect()
        }
    };
    found.sort();
    found
}

/// A folder a work writes to: a project's, `Projects/<name>`, or a task's own, `Agent/<name>`; none for a name that is
/// not one folder.
pub(super) fn folder_of(places: &Places, place: &Place) -> Option<PathBuf> {
    match place {
        Place::Project(name) => places.output(name)?.parent().map(Path::to_path_buf),
        Place::Task(name) => {
            let plain = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\']);
            plain.then(|| places.home.join(AGENT_FOLDER).join(name))
        }
    }
}

/// What a project's folder holds now (`TalkFiles::snapshot`): its files as the folder shows them, walked as «найди»
/// walks it (no hidden entry, no link out of it, within its limits). None when it is too big to see whole; a folder not
/// made yet holds nothing.
fn snapshot_of(folder: &Path) -> Option<Snapshot> {
    let Ok(base) = folder.canonicalize() else { return Some(Snapshot::default()) };
    let mut files = HashMap::new();
    let whole = find::each_below(&base, |path, _, meta| {
        if meta.is_file() {
            files.insert(path.to_string(), Stamp { size: meta.len(), written: meta.modified().ok() });
        }
    });
    whole.then_some(Snapshot { files })
}

/// The names of a folder's own files written while a work ran, a second's leeway on each side for the disk's clock.
fn written_while(folder: &Path, output: &Output) -> Vec<String> {
    const LEEWAY: u64 = 1000;
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter(|entry| {
            let written = entry.metadata().ok().filter(|meta| meta.len() > 0);
            let changed = written.and_then(|meta| meta.modified().ok());
            let at =
                changed.and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|at| at.as_millis() as u64);
            at.is_some_and(|at| at + LEEWAY >= output.from && at <= output.to + LEEWAY)
        })
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| !name.starts_with('.'))
        .collect()
}

/// The home's documents folder, as people read its name.
const DOCUMENTS: &str = "Documents";
/// The first lines a file's sheet shows, at most.
const GLANCE_LINES: usize = 3;
const GLANCE_LINE: usize = 80;

/// A text file's first lines, for its sheet (§8 of docs/plans/landing-chat-tasks.md); none for other files.
fn first_lines(path: &Path, name: &str) -> Vec<String> {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    if !matches!(extension.as_str(), "txt" | "md" | "markdown" | "csv" | "log") {
        return Vec::new();
    }
    let Ok(file) = std::fs::File::open(path) else { return Vec::new() };
    let mut head = Vec::new();
    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(file, 4096), &mut head);
    String::from_utf8_lossy(&head)
        .lines()
        .map(|line| line.trim().trim_start_matches('#').trim())
        .filter(|line| !line.is_empty())
        .take(GLANCE_LINES)
        .map(|line| line.chars().take(GLANCE_LINE).collect())
        .collect()
}

/// A file's folder as people read it: «Works/dw-1a2b3c4d», «Agent», «Projects/Ремонт».
fn folder_shown(address: &str) -> String {
    let rest = address.strip_prefix("files/").unwrap_or(address);
    let folder = rest.rsplit_once('/').map(|(folder, _)| folder).unwrap_or_default();
    match folder.split_once('/') {
        Some(("home", rest)) => rest.to_string(),
        Some(("project", rest)) => format!("{PROJECTS}/{rest}"),
        Some(("work", rest)) => format!("Works/{rest}"),
        _ => folder.to_string(),
    }
}

/// The folder a chat's files go to: a project's `Projects/<name>`, the general chat's `Chat`.
fn chat_folder(places: &Places, thread: &Thread) -> PathBuf {
    match thread.kind {
        ThreadKind::Project => {
            let named = || crate::talk::folder_names::of_project(&thread.title, &thread.id)[0].clone();
            places.projects().join(thread.folder_name().unwrap_or_else(named))
        }
        _ => places.home.join(CHAT_FOLDER),
    }
}

/// A held id: `a-` and twelve hex digits; nothing else names a folder of the holding place.
fn valid_id(id: &str) -> bool {
    id.len() == 14 && id.starts_with("a-") && id[2..].chars().all(|c| c.is_ascii_hexdigit())
}

/// A file's own name, safe for any disk: no folders in it, no control characters; «file» when nothing is left.
pub(super) fn file_name(name: &str) -> String {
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
    crate::files::clone::copy(from, to)?;
    std::fs::remove_file(from)
}

/// Where a path lies in the home folder, as people read it (`Projects/Ремонт/смета.csv`); none outside it.
pub(crate) fn home_place(places: &Places, path: &Path) -> Option<String> {
    let home = places.home.canonicalize().unwrap_or_else(|_| places.home.clone());
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let rest = real.strip_prefix(&home).ok()?;
    let parts: Vec<String> = rest.components().map(|part| part.as_os_str().to_string_lossy().to_string()).collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The bus address of a place in the home folder: a project's `files/project/<name>/…`, else `files/home/…`.
pub(crate) fn address_of(place: &str) -> String {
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
        return Content::Unread(crate::tr!(plugins::old_excel_format));
    }
    if sight_of(name) == Sight::Film {
        return Content::Film;
    }
    if !text::readable(name) {
        return Content::Other;
    }
    match text::text_of(path) {
        Ok(text) => Content::Text(text),
        Err(why) if lower.ends_with(".pdf") && why == crate::tr!(plugins::this_pdf_has) => Content::Scan,
        Err(why) => Content::Unread(why),
    }
}

/// Where the pictures made small are kept, a film's frames among them.
fn previews(places: &Places) -> PathBuf {
    places.files.parent().map(Path::to_path_buf).unwrap_or_default().join("folder-previews")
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

/// The disk has no room for a file: said with what there is, in GB.
fn no_room(room: u64) -> ApiError {
    let free = format!("{:.1}", room as f64 / 1024.0 / 1024.0 / 1024.0);
    ApiError::new(StatusCode::INSUFFICIENT_STORAGE, crate::tr!(plugins::no_room_for_file, free = free))
}

fn not_a_guest(principal: &Principal) -> Result<(), ApiError> {
    match principal.role {
        Some(Role::Guest) => Err(ApiError::forbidden(crate::tr!(plugins::guest_cannot_add))),
        _ => Ok(()),
    }
}

/// The system's window to pick files: the desktop app's, set once at its start. Its title in; the files picked out,
/// none when the person closed the window.
pub type FilesPicker = Arc<dyn Fn(String) -> futures::future::BoxFuture<'static, Vec<PathBuf>> + Send + Sync>;

static PICKER: OnceLock<FilesPicker> = OnceLock::new();

/// The desktop app gives its window to pick files.
pub fn set_files_picker(picker: FilesPicker) {
    let _ = PICKER.set(picker);
}

crate::route_needs!(Arc<Chat>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/talk/files", get(list).post(upload).layer(DefaultBodyLimit::disable()))
        .route("/api/v1/talk/files/begin", axum::routing::post(begin))
        .route("/api/v1/talk/files/{id}/piece", axum::routing::post(piece).layer(DefaultBodyLimit::max(PIECE)))
        .route("/api/v1/talk/files/{id}/frame", axum::routing::post(frame).layer(DefaultBodyLimit::max(FRAME_MOST)))
        .route("/api/v1/talk/files/room", get(room))
        .route("/api/v1/talk/files/pick", axum::routing::post(pick))
        .route("/api/v1/talk/files/{id}", axum::routing::delete(remove))
        .route("/api/v1/talk/files/{id}/preview", get(preview))
}

/// The files' floor of this gateway, and the person who may attach.
fn floor(chat: &Chat, caller: &Caller) -> Result<(Arc<dyn TalkFiles>, Principal), ApiError> {
    let principal = caller.permitted(&use_of(CapabilityName::Chat))?.clone();
    let files = chat.files().ok_or_else(|| ApiError::conflict(crate::tr!(plugins::files_cannot_be)))?;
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
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Held> {
    let (files, principal) = floor(&chat, &caller)?;
    not_a_guest(&principal)?;
    let name = query.name.unwrap_or_default();
    let length = headers.get(header::CONTENT_LENGTH).and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
    if let Some(room) = files.room().filter(|room| length.is_some_and(|length| length > *room)) {
        return Err(no_room(room));
    }
    let received = files.receiving()?;
    let held = match receive(&*files, body, &received).await {
        Ok(()) => {
            let (files, received) = (files.clone(), received.clone());
            tokio::task::spawn_blocking(move || files.hold(&principal, &name, &received))
                .await
                .unwrap_or_else(|error| Err(ApiError::internal(error.to_string())))
        }
        Err(error) => Err(error),
    };
    // A part of a file nobody sends any more.
    if let (Err(_), Some(dir)) = (&held, received.parent()) {
        let _ = std::fs::remove_dir_all(dir);
    }
    held.map(ok)
}

#[derive(Debug, Deserialize)]
struct BeginBody {
    #[serde(default)]
    name: String,
    size: u64,
}

async fn begin(
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Said(body): Said<BeginBody>,
) -> ApiResult<serde_json::Value> {
    let (files, principal) = floor(&chat, &caller)?;
    let begun = tokio::task::spawn_blocking(move || files.begin(&principal, &body.name, body.size));
    let id = begun.await.map_err(|error| ApiError::internal(error.to_string()))??;
    Ok(ok(serde_json::json!({ "id": id, "piece": PIECE })))
}

#[derive(Debug, Deserialize)]
struct PieceQuery {
    at: u64,
}

async fn piece(
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
    Query(query): Query<PieceQuery>,
    bytes: Bytes,
) -> ApiResult<Received> {
    let (files, principal) = floor(&chat, &caller)?;
    let put = tokio::task::spawn_blocking(move || files.piece(&principal, &id, query.at, &bytes));
    put.await.map_err(|error| ApiError::internal(error.to_string()))?.map(ok)
}

#[derive(Debug, Deserialize)]
struct FrameQuery {
    at: f64,
}

async fn frame(
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
    Query(query): Query<FrameQuery>,
    picture: Bytes,
) -> ApiResult<serde_json::Value> {
    let (files, principal) = floor(&chat, &caller)?;
    let put = tokio::task::spawn_blocking(move || files.frame(&principal, &id, query.at, &picture));
    let kept = put.await.map_err(|error| ApiError::internal(error.to_string()))??;
    Ok(ok(serde_json::json!({ "kept": kept })))
}

/// The bytes of an upload go to the disk as they come. It stops when the disk has no more room.
async fn receive(files: &dyn TalkFiles, body: Body, to: &Path) -> Result<(), ApiError> {
    use futures::StreamExt;
    use tokio::io::AsyncWriteExt;
    let broken = |error: std::io::Error| ApiError::internal(error.to_string());
    let mut file = tokio::fs::File::create(to).await.map_err(broken)?;
    let mut parts = body.into_data_stream();
    let mut since = 0;
    while let Some(part) = parts.next().await {
        let part = part.map_err(|error| ApiError::bad_request(error.to_string()))?;
        file.write_all(&part).await.map_err(broken)?;
        since += part.len();
        if since > LOOK_EVERY {
            since = 0;
            if files.room() == Some(0) {
                return Err(no_room(0));
            }
        }
    }
    file.flush().await.map_err(broken)
}

/// What a panel knows before it takes a file.
#[derive(Debug, Serialize)]
struct RoomView {
    /// The biggest file there is room for, in bytes; none — the hub does not know.
    room: Option<u64>,
    /// This computer's app shows the system's window to pick files.
    pick: bool,
}

async fn room(Uses(chat): Uses<Arc<Chat>>, caller: Caller) -> ApiResult<RoomView> {
    let (files, _) = floor(&chat, &caller)?;
    Ok(ok(RoomView { room: files.room(), pick: PICKER.get().is_some() && caller.zone == Zone::Local }))
}

/// Files picked in the system's window on this computer: taken by their paths, with no upload.
async fn pick(Uses(chat): Uses<Arc<Chat>>, caller: Caller) -> ApiResult<HeldPaths> {
    let (files, principal) = floor(&chat, &caller)?;
    not_a_guest(&principal)?;
    caller.zone_at_least(Zone::Local)?;
    let picker = PICKER.get().cloned().ok_or_else(|| ApiError::conflict(crate::tr!(plugins::files_cannot_be)))?;
    let picked = picker(crate::tr!(plugins::add_files_to_chat)).await;
    let taken = tokio::task::spawn_blocking(move || files.hold_paths(&picked));
    taken.await.map(ok).map_err(|error| ApiError::internal(error.to_string()))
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

    /// A file a work made (docs/plans/landing-chat-tasks.md §8): its sheet's look, the files new in the work's folder
    /// (not a card's pictures), and «Сохранить в Документы» as a copy under a free name.
    #[test]
    fn a_works_file_is_glanced_found_and_kept_in_documents() {
        let dir = tempfile::tempdir().unwrap();
        let (bus, _) = crate::bus::tests::bus();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        let files = Arc::new(crate::bus::providers::files::Files::new(places.clone(), Arc::new(|_| 64)));
        bus.set_files(files);
        let talk = HomeTalkFiles::new(bus, Arc::new(|| false));
        let work = places.work("dw-1a2b3c4d").unwrap();
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("созвон.md"), "# Созвон 10 декабря\n\nСроки сдвигаем на пятницу\nМакеты к среде\nЕщё")
            .unwrap();
        std::fs::write(work.join("постер.jpg"), [0xff, 0xd8]).unwrap();
        let address = "files/work/dw-1a2b3c4d/созвон.md";
        assert_eq!(talk.made_in("dw-1a2b3c4d", None), [(address.to_string(), "созвон.md".to_string())]);
        let glance = talk.glance(address).unwrap();
        assert_eq!((glance.name.as_str(), glance.folder.as_str()), ("созвон.md", "Works/dw-1a2b3c4d"));
        assert_eq!(glance.lines, ["Созвон 10 декабря", "Сроки сдвигаем на пятницу", "Макеты к среде"]);
        assert!(talk.glance("files/work/dw-1a2b3c4d/нет.md").is_none());

        let owner = crate::core::identity::principal::user_principal("u-1", "Аня", Role::Admin, None);
        assert_eq!(talk.keep(&owner, address, false).unwrap(), "Документы/созвон.md");
        assert_eq!(talk.keep(&owner, address, false).unwrap(), "Документы/созвон (2).md", "a taken name gets a number");
        let kept = std::fs::read_to_string(places.home.join("Documents/созвон.md")).unwrap();
        assert!(kept.starts_with("# Созвон"));
        let guest = crate::core::identity::principal::user_principal("u-2", "Гость", Role::Guest, None);
        assert!(talk.keep(&guest, address, false).is_err());
    }

    fn home() -> (tempfile::TempDir, Arc<HomeTalkFiles>, Places, Principal) {
        let dir = tempfile::tempdir().unwrap();
        let (bus, _) = crate::bus::tests::bus();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        bus.set_files(Arc::new(crate::bus::providers::files::Files::new(places.clone(), Arc::new(|_| 64))));
        let owner = crate::core::identity::principal::user_principal("u-1", "Аня", Role::Admin, None);
        (dir, HomeTalkFiles::new(bus, Arc::new(|| true)), places, owner)
    }

    /// Section 9 of docs/plans/chat-attach.md: a big file comes in pieces. One sent twice stands once, one that does not
    /// follow is refused with what is here, nobody else adds to it, and the last one makes it a held file.
    #[test]
    fn a_big_file_comes_in_pieces_and_a_lost_one_is_sent_again() {
        let (_dir, talk, _, owner) = home();
        let other = crate::core::identity::principal::user_principal("u-2", "Петя", Role::Admin, None);
        let id = talk.begin(&owner, "отпуск.mp4", 10).unwrap();
        assert!(talk.held(&owner, std::slice::from_ref(&id)).is_empty(), "not a file yet");
        assert_eq!(talk.piece(&owner, &id, 0, b"0123").unwrap(), Received { received: 4, held: None });
        assert_eq!(talk.piece(&owner, &id, 0, b"0123").unwrap().received, 4, "sent again");
        assert_eq!(talk.piece(&owner, &id, 4, b"45").unwrap().received, 6);
        assert_eq!(talk.piece(&owner, &id, 0, b"0123").unwrap().received, 4, "late: what came after it stays");
        assert_eq!(talk.piece(&owner, &id, 6, b"67").unwrap().received, 8);
        assert_eq!(talk.piece(&owner, &id, u64::MAX, b"4").unwrap_err().status, StatusCode::CONFLICT);
        assert_eq!(talk.piece(&owner, &id, 9, b"9").unwrap_err().status, StatusCode::CONFLICT, "a gap before it");
        assert_eq!(talk.piece(&owner, &id, 4, b"456789-").unwrap_err().status, StatusCode::CONFLICT, "too long");
        assert_eq!(talk.piece(&other, &id, 4, b"456789").unwrap_err().status, StatusCode::NOT_FOUND);
        let held = talk.piece(&owner, &id, 4, b"456789").unwrap().held.expect("all of it");
        assert_eq!((held.id.as_str(), held.name.as_str(), held.size), (id.as_str(), "отпуск.mp4", 10));
        assert_eq!(talk.held_bytes(&owner, &id).unwrap(), b"0123456789");
        let again = talk.piece(&owner, &id, 4, b"456789").unwrap().held.expect("its answer was lost: the same file");
        assert_eq!(again.id, id);
        assert!(
            talk.piece(&owner, &id, 0, b"0123").is_err() && talk.piece(&owner, &id, 10, b"").is_err(),
            "it is over"
        );

        // A cross on a file still coming, and one the disk has no room for.
        let id = talk.begin(&owner, "ещё.mp4", 10).unwrap();
        talk.forget(&owner, &id).unwrap();
        assert!(talk.piece(&owner, &id, 0, b"0").is_err());
        assert_eq!(talk.begin(&owner, "всё.mov", 1 << 60).unwrap_err().status, StatusCode::INSUFFICIENT_STORAGE);
        let guest = crate::core::identity::principal::user_principal("u-3", "Гость", Role::Guest, None);
        assert!(talk.begin(&guest, "a.txt", 1).is_err());
    }

    /// The hand check of 25.12: a film over 25 MB dropped on the window did not come, with no word about it.
    #[test]
    fn a_dropped_film_comes_whatever_its_size() {
        let (dir, talk, places, owner) = home();
        let film = dir.path().join("ролик.mp4");
        std::fs::File::create(&film).unwrap().set_len(300 * 1024 * 1024).unwrap();
        let taken = talk.hold_paths(&[film, dir.path().join("нет.mp4")]);
        assert!(!taken.no_room);
        assert_eq!(taken.held.iter().map(|held| held.size).collect::<Vec<_>>(), [300 * 1024 * 1024]);
        assert!(talk.held_bytes(&owner, &taken.held[0].id).is_err(), "never whole in memory");
        assert!(HomeTalkFiles::holding(&places).join(&taken.held[0].id).join(BYTES).is_file());
    }

    /// Where the computer cannot cut a film, the screen gives its frames, at the seconds asked and no others.
    #[test]
    fn a_screen_gives_the_frames_of_a_film() {
        let (_dir, talk, places, owner) = home();
        let received = talk.receiving().unwrap();
        std::fs::write(&received, b"no film a computer knows").unwrap();
        let held = talk.hold(&owner, "отпуск.webm", &received).unwrap();
        if !frames::cuts("отпуск.webm") {
            assert_eq!(held.frames, [0.0, 1.0, 3.0], "its length is not known");
        }
        let mut picture = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(64, 32, image::Rgb([20, 120, 200]))
            .write_to(&mut picture, image::ImageFormat::Png)
            .unwrap();
        let picture = picture.into_inner();
        assert!(talk.frame(&owner, &held.id, 1.0, &picture).unwrap());
        assert!(!talk.frame(&owner, &held.id, 7.5, &picture).unwrap(), "nobody asked for it");
        assert!(!talk.frame(&owner, &held.id, 3.0, b"no picture").unwrap());
        let file = HomeTalkFiles::holding(&places).join(&held.id).join(BYTES);
        let film = talk.film(&file, &[1.0], 8);
        assert_eq!(film.frames.len(), 1);
    }

    /// A project's folder is kept as `Projects/<name>`, and `Projects` was put before it once more.
    #[test]
    fn a_file_given_in_a_projects_chat_lies_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        let db = crate::storage::Db::memory();
        let project = |folder| crate::talk::threads::create_project(&db, "u-1", "Поездка", folder, 1).unwrap();
        assert_eq!(
            chat_folder(&places, &project(Some("Projects/poezdka_a1b2c3"))),
            places.projects().join("poezdka_a1b2c3")
        );
        let nameless = chat_folder(&places, &project(None));
        assert!(nameless.parent() == Some(places.projects().as_path()));
    }

    /// The hand check of 11.12, N34, again: what a project's work made is a record, not a guess from the clock. The
    /// project's folder as the work found it is compared with the folder at its end: a new file in a subfolder and a
    /// file changed while it ran are the work's, `output`'s too; a file there before and left alone is not, though it
    /// was written a moment before the start; a hidden one is not. A work with no start to compare with (a restart
    /// since) keeps the earlier rule: `output` alone, by the time its files were written.
    #[test]
    fn a_projects_work_made_what_is_new_or_changed_in_its_folder_since_its_start() {
        let dir = tempfile::tempdir().unwrap();
        let (bus, _) = crate::bus::tests::bus();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        let files = Arc::new(crate::bus::providers::files::Files::new(places.clone(), Arc::new(|_| 64)));
        bus.set_files(files);
        let talk = HomeTalkFiles::new(bus, Arc::new(|| false));
        let at = |project: &str| Place::Project(project.to_string());
        assert_eq!(
            talk.snapshot(&at("Новый проект")),
            Some(Snapshot::default()),
            "a folder not made yet holds nothing"
        );
        let output = places.output("Проверка доски").unwrap();
        let project = output.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&output).unwrap();
        std::fs::create_dir_all(project.join("черновики")).unwrap();
        let old = project.join("Уборка перед сдачей.md");
        std::fs::write(&old, "старое").unwrap();
        let long_ago = SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(long_ago).unwrap();
        std::fs::write(project.join("план.md"), "# План").unwrap();
        std::fs::write(project.join("смета.csv"), "a;b").unwrap();
        let before = talk.snapshot(&at("Проверка доски")).expect("the folder seen whole");
        assert_eq!(before.files.len(), 3, "{before:?}");

        let from = crate::utils::time::now_ms();
        std::fs::write(project.join("черновики/коробки.md"), "# Коробки").unwrap();
        std::fs::write(output.join("постер.png"), [0x89]).unwrap();
        std::fs::write(project.join("смета.csv"), "a;b;c").unwrap();
        std::fs::write(project.join(".DS_Store"), "").unwrap();
        std::fs::write(project.join("игроки.json"), "").unwrap();
        std::fs::create_dir_all(project.join(".git")).unwrap();
        std::fs::write(project.join(".git/HEAD"), "ref: main").unwrap();
        let ran = Output {
            place: at("Проверка доски"), from, to: crate::utils::time::now_ms(), before: Some(before)
        };
        let made = |path: &str| {
            let name = path.rsplit('/').next().unwrap().to_string();
            (format!("files/project/Проверка доски/{path}"), name)
        };
        assert_eq!(
            talk.made_in("dw-1a2b3c4d", Some(&ran)),
            [made("output/постер.png"), made("смета.csv"), made("черновики/коробки.md")]
        );
        // The results open the file where it lies, in its subfolder.
        let glance = talk.glance("files/project/Проверка доски/черновики/коробки.md").unwrap();
        assert_eq!((glance.name.as_str(), glance.lines.as_slice()), ("коробки.md", ["Коробки".to_string()].as_slice()));

        let restarted = Output { before: None, ..ran };
        assert_eq!(talk.made_in("dw-1a2b3c4d", Some(&restarted)), [made("output/постер.png")]);

        // A task's own folder in `Agent`, not made yet when its run began: what it holds at the end.
        let own = Place::Task("trip_w7".into());
        let before = talk.snapshot(&own);
        assert_eq!(before, Some(Snapshot::default()));
        std::fs::create_dir_all(places.home.join("Agent/trip_w7/img")).unwrap();
        std::fs::write(places.home.join("Agent/trip_w7/trip.html"), "<p>").unwrap();
        std::fs::write(places.home.join("Agent/trip_w7/img/a.svg"), "<svg>").unwrap();
        let ran = Output { place: own, from, to: crate::utils::time::now_ms(), before };
        let found = |talk: &HomeTalkFiles, ran: &Output| -> Vec<String> {
            talk.made_in("7", Some(ran)).into_iter().map(|(address, _)| address).collect()
        };
        assert_eq!(found(&talk, &ran), ["files/home/Agent/trip_w7/img/a.svg", "files/home/Agent/trip_w7/trip.html"]);
        assert_eq!(found(&talk, &Output { before: None, ..ran }), ["files/home/Agent/trip_w7/trip.html"]);
    }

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
