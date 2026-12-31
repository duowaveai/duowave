//! Folders and files on the bus (`files/…`, docs/plans/bus.md, «Папки»; docs/plans/shared-folders.md). A folder is
//! an address like any other, on the same ladder: see — its list, listen — «a file came», call — read, edit — put,
//! change, remove. The rights are the bus's: this provider has none of its own, it only knows where the bytes live
//! (`places.rs`) and keeps them in bounds (`path.rs`).
//!
//! - `files/app/<id>/…` — an app's own folder: free for it, unseen by others; `tmp/` in it is cleaned by itself.
//! - `files/home/<папка>/…` — the household's, in the home folder (`~/DuoWave` in the app): Photos, Documents, Videos,
//!   Downloads, Pictures, Chat (the general chat's attached files); Music and Stories are the household's own music
//!   and tales (CONTENT_DIR), read only.
//! - `files/home/Connected/<имя>/…` — what a person attached: a drive, a folder dropped on the desk or picked.
//! - `files/person/<id>/…` — a person's: personal, open only to a link made for it.
//! - `files/project/<id>/…` — a project's, in the home folder's Projects.
//! - `files/work/<id>/…` — a work's: the pictures and files DuoWave took for an agent's card (mcp/agent_media.rs).
//!   Read only; every person who sees the chat reads it as their own, no app or agent sees it.
//!
//! Removing a file of the household's, a person's or a project's puts it in the bin for a week.

pub mod document;
pub mod drives;
pub mod find;
pub mod path;
pub mod places;
/// Pictures shown small: the base floor's (utils/preview.rs), the station's media shows them too.
pub use crate::utils::preview;
pub mod routes;
pub mod rules;
pub mod text;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use futures::future::BoxFuture;
use serde::Serialize;
use serde_json::{json, Value};

use crate::bus::address::{self, Address};
use crate::bus::provider::{BusError, Handle, Letter, Participant, Provider};
use crate::bus::trail::Authority;
use crate::bus::{Bus, Level};
use crate::core::identity::permissions::use_of;
use crate::core::identity::roles::Role;
use crate::gateway::media::{self, kind::Kind as MediaKind, Grant, MediaEngine};
use crate::skills::capabilities::CapabilityName;
use crate::skills::media::media_types::MediaItem;
use crate::skills::media::sources::FolderLibrary;
use drives::Drives;
use rules::{Folders, Rule};

pub use places::{
    work_id, AttachedPlace, Kind, Places, Spot, ATTACHED, BIN_TTL, CONTENT_FOLDERS, HOME_FOLDERS, OUTPUT, PROJECTS,
    TMP_TTL, WORKS,
};

/// A file read or written through a letter at most: JSON carries it, the app's memory holds it.
pub const COMPUTER_FILE_MAX: u64 = 8 * 1024 * 1024;
pub const STATION_FILE_MAX: u64 = 1024 * 1024;
/// On the station all the files together, apps' and the household's: its disk is small (decision 6).
pub const STATION_ALL_MAX: u64 = 5 * 1024 * 1024;
/// An app's own folder on a computer when its manifest names no other.
pub const APP_FOLDER_MB: u64 = 64;
/// The built-in app that walks the home folder by voice (packages/folders): it asks about a drive plugged in.
pub const FOLDERS_APP: &str = "p-e99d4491bc27";
/// A folder's page: the base floor's words (core/folders.rs), the station's media takes as many names.
pub use crate::core::folders::{PAGE, PAGE_MOST};
/// How long a link for the station's player to one file of a folder holds: the engine's key.
pub const PLAY_FOR: Duration = media::engine::KEY_LIFE;

/// What a folder's address takes: an unknown verb is answered with these.
const VERBS: &[&str] =
    &["list", "find", "stat", "read", "text", "preview", "play", "media", "write", "mkdir", "remove", "move", "copy"];

/// Names in the order people expect: «2» before «10», case aside.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(text: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in text.to_lowercase().chars() {
            let digit = c.is_ascii_digit();
            match out.last_mut() {
                Some((was, chunk)) if *was == digit => chunk.push(c),
                _ => out.push((digit, c.to_string())),
            }
        }
        out
    }
    let (left, right) = (chunks(a), chunks(b));
    for ((a_digit, a_chunk), (b_digit, b_chunk)) in left.iter().zip(right.iter()) {
        let order = if *a_digit && *b_digit {
            let (a_trim, b_trim) = (a_chunk.trim_start_matches('0'), b_chunk.trim_start_matches('0'));
            a_trim.len().cmp(&b_trim.len()).then_with(|| a_trim.cmp(b_trim))
        } else {
            a_chunk.cmp(b_chunk)
        };
        if order != std::cmp::Ordering::Equal {
            return order;
        }
    }
    left.len().cmp(&right.len()).then_with(|| a.cmp(b))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    name: String,
    address: String,
    folder: bool,
    /// What it is, for a list read aloud or drawn: `folder`, `image`, `text`, `pdf`, `doc`, `audio`, `video`,
    /// `other`.
    kind: &'static str,
    size: u64,
    modified: Option<String>,
}

/// What a file is, by its name.
pub fn kind_of(name: &str, folder: bool) -> &'static str {
    if folder {
        return "folder";
    }
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "heic" | "heif" | "bmp" | "tif" | "tiff" => "image",
        "txt" | "md" | "markdown" | "csv" | "log" | "json" | "rtf" => "text",
        "pdf" => "pdf",
        "doc" | "docx" | "odt" | "pages" | "xls" | "xlsx" | "ppt" | "pptx" => "doc",
        "mp3" | "ogg" | "opus" | "m4a" | "aac" | "flac" | "wav" => "audio",
        "mp4" | "mov" | "m4v" | "mkv" | "avi" | "webm" => "video",
        "glb" | "3mf" | "stl" | "step" | "stp" | "obj" => "model",
        _ => "other",
    }
}

fn item(address: &Address, path: &Path) -> Option<Item> {
    let meta = std::fs::metadata(path).ok()?;
    let name = address.segments().last().map(str::to_string).unwrap_or_default();
    Some(Item {
        kind: kind_of(&name, meta.is_dir()),
        name,
        address: address.to_string(),
        folder: meta.is_dir(),
        size: if meta.is_dir() { 0 } else { meta.len() },
        modified: meta.modified().ok().map(|time| crate::utils::time::iso(chrono::DateTime::<chrono::Utc>::from(time))),
    })
}

/// Where the pictures made small and the videos' covers are kept: DATA_DIR/folder-previews.
fn previews_of(places: &Places) -> PathBuf {
    places.files.parent().map(|data| data.join("folder-previews")).unwrap_or_else(|| PathBuf::from("folder-previews"))
}

/// A project's title by its folder's name.
pub type ProjectTitle = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The folders' provider.
pub struct Files {
    places: Places,
    bus: OnceLock<Weak<Bus>>,
    /// An app's own folder in MB (its manifest's `budget.filesMb`).
    quota: Arc<dyn Fn(&str) -> u64 + Send + Sync>,
    /// The household's word on its folders and what is attached (rules.rs).
    folders: OnceLock<Arc<Folders>>,
    /// Drives and dropped folders offered (drives.rs): a computer's gateway only.
    drives: OnceLock<Arc<Drives>>,
    /// Whether the station says our answers in our own voice (not Yandex's): then it may name the files.
    own_voice: OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    /// Whether the model of «Мозг» is in the cloud: then what it reads leaves the house.
    cloud_model: OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    /// The Турбо whose folders are the home's too, by name (docs/plans/turbo-devices.md, «Папки Турбо»).
    turbo: OnceLock<Arc<dyn Fn() -> Option<String> + Send + Sync>>,
    /// The Турбо whose music plays as the home's too, by name.
    music_turbo: OnceLock<Arc<dyn Fn() -> Option<String> + Send + Sync>>,
    /// A project's title by its folder's name, which is for the disk (`talk::folder_names`).
    projects: OnceLock<ProjectTitle>,
    /// The folders' walks for «найди».
    finder: find::Finder,
    /// The one engine that shows and plays (gateway/media): the keys to one file each — for the station's player, the
    /// computer's screen, the panel's viewer, an app's window — and the pictures made of them. Shared: the station's
    /// `/media/v/<key>` serves by it too (`gateway::media::FolderMedia`).
    media: Arc<MediaEngine>,
}

impl Files {
    pub fn new(places: Places, quota: Arc<dyn Fn(&str) -> u64 + Send + Sync>) -> Files {
        let previews = previews_of(&places);
        let media = Arc::new(MediaEngine::new(previews, places.station));
        Files {
            places,
            bus: OnceLock::new(),
            quota,
            folders: OnceLock::new(),
            drives: OnceLock::new(),
            own_voice: OnceLock::new(),
            cloud_model: OnceLock::new(),
            turbo: OnceLock::new(),
            music_turbo: OnceLock::new(),
            projects: OnceLock::new(),
            finder: find::Finder::default(),
            media,
        }
    }

    /// The engine that shows and plays: its keys and pictures.
    pub fn media(&self) -> &MediaEngine {
        &self.media
    }

    /// The same engine, shared (`gateway::media::FolderMedia`).
    pub fn media_shared(&self) -> Arc<MediaEngine> {
        self.media.clone()
    }

    /// The file an engine's key opens, while it holds (`/media/v/<key>`, older `/media/folder/<key>`).
    pub fn played(&self, token: &str) -> Option<PathBuf> {
        self.media.ticket(token).map(|ticket| ticket.path)
    }

    /// Where the pictures made small are kept.
    pub fn previews(&self) -> PathBuf {
        previews_of(&self.places)
    }

    /// A picture of a folder's file, for the apps (`preview`) and the panel's older route: a photo made small, a
    /// video's cover frame — the engine's.
    pub fn preview_of(&self, path: &Path, side: u32) -> Result<Vec<u8>, BusError> {
        let name = path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        // A document of «Результаты» (docs/plans/projects-board.md, §8): its first page, by a Mac's Quick Look.
        if preview::document(&name) {
            return preview::document_preview(path, side, self.media.previews()).map_err(BusError::Failed);
        }
        let sniffed = media::engine::sniff_file(path)
            .ok_or_else(|| BusError::Failed(crate::tr!(plugins::name_is_not, name = name)))?;
        media::engine::picture_now(path, sniffed, side, self.media.previews()).map_err(BusError::Failed)
    }

    /// A key of the engine to one file of a folder, for whoever the letter is from: an app's — its; a folder the
    /// household keeps at home (no «и вне дома») opens on the home network only, an app's or a person's own anywhere,
    /// and a work's wherever the chat opens.
    fn link(&self, spot: &Spot, letter: &Letter, file: &Path, probe: bool) -> Result<Value, String> {
        let app = (letter.from.kind() == address::APP).then(|| letter.from.name().unwrap_or_default().to_string());
        let home_only = !matches!(spot.kind, Kind::App | Kind::Person | Kind::Work) && !self.rule(&spot.folder).remote;
        let mut link = self.media.give(file, Grant { app, home_only })?;
        if probe && link.kind != MediaKind::Image {
            link.duration = media::probe::duration(file, link.sniffed());
        }
        let mut answer = json!(link);
        // The key is the file a station's player and the computer's screen keep, as before.
        answer["file"] = json!(link.key);
        Ok(answer)
    }

    /// What leaves the house is the gateway's to know: the station's voice and the model's place.
    pub fn set_leaving(
        &self,
        own_voice: Arc<dyn Fn() -> bool + Send + Sync>,
        cloud_model: Arc<dyn Fn() -> bool + Send + Sync>,
    ) {
        let _ = self.own_voice.set(own_voice);
        let _ = self.cloud_model.set(cloud_model);
    }

    /// Where else the home's folders are: the home's Турбо that gives its folders (its name), told by the house.
    pub fn set_turbo(&self, turbo: Arc<dyn Fn() -> Option<String> + Send + Sync>) {
        let _ = self.turbo.set(turbo);
    }

    /// The Турбо whose folders are the home's too, now: its name. None — this gateway's folders alone.
    pub fn turbo(&self) -> Option<String> {
        self.turbo.get().and_then(|turbo| turbo())
    }

    /// Whose folder «Музыка» plays besides this gateway's own, told by the house.
    pub fn set_music_turbo(&self, turbo: Arc<dyn Fn() -> Option<String> + Send + Sync>) {
        let _ = self.music_turbo.set(turbo);
    }

    /// The Турбо whose music plays as the home's too, now: its name.
    pub fn music_turbo(&self) -> Option<String> {
        self.music_turbo.get().and_then(|turbo| turbo())
    }

    /// What leaves the house now, for the panel's amber: (the voice is Yandex's, the model is in the cloud).
    pub fn leaving(&self) -> (bool, bool) {
        let yandex_voice = !self.own_voice.get().is_some_and(|own| own());
        let cloud_model = self.cloud_model.get().is_some_and(|cloud| cloud());
        (yandex_voice, cloud_model)
    }

    /// The household's word on a folder: its row, or the defaults.
    pub fn rule(&self, folder: &Address) -> Rule {
        self.folders().map(|folders| folders.rule(folder)).unwrap_or_else(|| Rule::defaults(folder.clone()))
    }

    /// Whether the voice may name this folder's files: our own voice says them, or the household ticked it though
    /// Yandex's voice says them.
    pub fn may_speak(&self, folder: &Address) -> bool {
        self.rule(folder).speak || self.own_voice.get().is_some_and(|own| own())
    }

    /// Whether the model may read this folder: our own model reads it at home, or the household ticked it though the
    /// model is in the cloud.
    pub fn may_model(&self, folder: &Address) -> bool {
        self.rule(folder).model || self.cloud_model.get().is_none_or(|cloud| !cloud())
    }

    /// The folders' table, its attached folders put in their places.
    pub fn set_folders(&self, folders: Arc<Folders>) {
        folders.apply();
        let _ = self.folders.set(folders);
    }

    pub fn folders(&self) -> Option<Arc<Folders>> {
        self.folders.get().cloned()
    }

    /// How a project's title is found by its folder's name.
    pub fn set_project_titles(&self, titles: ProjectTitle) {
        let _ = self.projects.set(titles);
    }

    /// A project's folder for people: the project's title; the folder's name where no project has it any more.
    pub fn project_title(&self, folder: &str) -> String {
        self.projects.get().and_then(|titles| titles(folder)).unwrap_or_else(|| folder.to_string())
    }

    /// The drives' watcher, where something may be attached.
    pub fn set_drives(&self, drives: Arc<Drives>) {
        let _ = self.drives.set(drives);
    }

    pub fn drives(&self) -> Option<Arc<Drives>> {
        self.drives.get().cloned()
    }

    /// The bus it tells its news on and checks a move's destination with.
    pub fn set_bus(&self, bus: Weak<Bus>) {
        let _ = self.bus.set(bus);
    }

    pub fn places(&self) -> &Places {
        &self.places
    }

    fn bus(&self) -> Option<Arc<Bus>> {
        self.bus.get().and_then(Weak::upgrade)
    }

    fn max_file(&self) -> u64 {
        if self.places.station {
            STATION_FILE_MAX
        } else {
            COMPUTER_FILE_MAX
        }
    }

    /// Whether `bytes` more fit where the spot is: the app's own folder within its quota, the station's files within
    /// its total.
    fn room(&self, spot: &Spot, bytes: u64) -> Result<(), BusError> {
        if self.places.station {
            let used = Places::size_of(&self.places.files);
            if used + bytes > STATION_ALL_MAX {
                return Err(BusError::Failed(crate::tr!(
                    plugins::no_room_for,
                    used = used / 1024,
                    max = STATION_ALL_MAX / 1024
                )));
            }
        }
        if let Some(app) = spot.owner.as_ref().filter(|owner| owner.kind() == address::APP).and_then(Address::name) {
            let quota = (self.quota)(app) * 1024 * 1024;
            let used = Places::size_of(&spot.root);
            if used + bytes > quota {
                return Err(BusError::Failed(crate::tr!(
                    plugins::its_own_folder,
                    used = used / 1024,
                    max = quota / 1024
                )));
            }
        }
        Ok(())
    }

    /// The folder's news to whoever listens to it: never of a person's part of an app's folder, whose names are theirs.
    fn tell(&self, letter: &Letter, folder: &Address, event: &str, file: &Address) {
        if self.places.spot(file).is_some_and(|spot| person_of(&spot).is_some()) {
            return;
        }
        if let Some(bus) = self.bus() {
            bus.tell(letter.trail.clone(), folder.clone(), event, json!({ "file": file.to_string() }));
        }
    }

    /// The folder's root made where the gateway owns it (an app's, a person's, a project's, the household's); what a
    /// person attached is never made: when it is not there, it is not there.
    fn made(&self, spot: &Spot) -> Result<(), BusError> {
        if spot.kind == Kind::Attached || spot.kind == Kind::Content || spot.kind == Kind::AttachedList {
            return Ok(());
        }
        std::fs::create_dir_all(&spot.root).map_err(|error| BusError::Failed(error.to_string()))
    }

    /// Why a path was not given, in words: an attached folder that is gone says so («Флешки сейчас нет»), anything
    /// else not found reads as no such address.
    fn refused(&self, spot: &Spot, letter: &Letter, why: path::Refused) -> BusError {
        match why {
            path::Refused::Missing if spot.kind == Kind::Attached => {
                BusError::NotFound(crate::tr!(plugins::folder_name_is, name = self.title(&spot.folder)))
            }
            _ => BusError::NotFound(letter.to.to_string()),
        }
    }

    /// The folder's title for people.
    fn title(&self, folder: &Address) -> String {
        match folder.segments().collect::<Vec<_>>().as_slice() {
            ["app", id] => self.bus().map(|bus| bus.title_of(&Address::app(id))).unwrap_or_else(|| id.to_string()),
            ["home", name] => places::label(name).unwrap_or_else(|| name.to_string()),
            ["home", _, item] => item.to_string(),
            ["person", id] => crate::tr!(plugins::personal_id, id = id),
            ["project", name] => crate::tr!(plugins::project_id, id = self.project_title(name)),
            [WORKS, id] => crate::tr!(plugins::work_id, id = id),
            _ => folder.to_string(),
        }
    }

    /// An address no folder holds, with the shapes that do: an error says what to pass, not only what was wrong (the
    /// hand check of 11.12, finding 13).
    fn unknown(&self, to: &Address) -> BusError {
        BusError::NotFound(crate::tr!(plugins::to_folders_addresses, to = to))
    }

    /// The address a file takes where `to` names a folder: inside it; in the home folder, a name that is no folder
    /// there goes inside one of its folders (`files/home/notes.txt` is a folder of the home folder, not a file).
    fn file_shape(&self, spot: &Spot, to: &Address) -> String {
        if spot.kind == Kind::Home && spot.rest.is_empty() && !spot.root.is_dir() {
            return crate::tr!(plugins::files_home_folder, folders = HOME_FOLDERS.join(", "));
        }
        crate::tr!(plugins::folder_file_name, folder = to)
    }

    /// Puts a file or a folder in the spot's bin, or removes it at once where there is none.
    fn discard(&self, spot: &Spot, entry: &Path) -> Result<bool, BusError> {
        let failed = |error: std::io::Error| BusError::Failed(error.to_string());
        match &spot.bin {
            Some(bin) => {
                let into = bin.join(crate::utils::ids::random_hex(6));
                std::fs::create_dir_all(&into).map_err(failed)?;
                let name = entry.file_name().map(|name| name.to_os_string()).unwrap_or_default();
                path::move_any(entry, &into.join(name)).map_err(failed)?;
                Ok(true)
            }
            None => path::remove_any(entry).map(|()| false).map_err(failed),
        }
    }

    /// What is attached, as the list of Connected.
    fn attached_list(&self) -> Value {
        let items: Vec<Value> = self
            .places
            .attached()
            .into_iter()
            .filter_map(|attached| {
                let address = Address::parse(&format!("files/home/{ATTACHED}/{}", attached.name)).ok()?;
                let here = attached.path.is_dir();
                Some(json!({ "name": attached.name, "address": address, "folder": true, "size": 0, "here": here }))
            })
            .collect();
        json!({ "items": items })
    }

    /// «Посмотреть» or «не надо» to a drive offered, said to the app «Папки»: a person's own word — the chain a person
    /// started (their voice, their press), never an app on its own or a guest. A folder of the disk is attached by the
    /// admin's press only (routes.rs).
    fn answer_offer(&self, letter: &Letter) -> Result<Value, BusError> {
        let person = letter.trail.authority() == Authority::Person
            && letter.trail.root.principal().is_some_and(|principal| principal.role != Some(Role::Guest));
        if !person {
            return Err(BusError::Denied(crate::tr!(plugins::flash_drive_can)));
        }
        let drives = self.drives().ok_or_else(|| BusError::Failed(crate::tr!(plugins::flash_drives_are)))?;
        let id = match letter.input.get("offer").and_then(Value::as_str) {
            Some(id) => id.to_string(),
            None => drives
                .offers()
                .into_iter()
                .rev()
                .find(|offer| offer.kind == drives::OfferKind::Drive)
                .map(|offer| offer.id)
                .ok_or_else(|| BusError::NotFound(crate::tr!(plugins::there_is_no)))?,
        };
        let offer = drives.offer(&id).ok_or_else(|| BusError::NotFound(crate::tr!(plugins::this_offer_is)))?;
        if offer.kind != drives::OfferKind::Drive {
            return Err(BusError::Denied(crate::tr!(plugins::folder_from_disk)));
        }
        let by = letter.trail.root.principal().map(|principal| principal.id.clone());
        if letter.handle == "skip" {
            drives.skip(&id).map_err(BusError::Failed)?;
            return Ok(json!({ "skipped": id }));
        }
        let rule = drives.look(&id, by.as_deref()).map_err(BusError::Failed)?;
        Ok(json!({ "address": rule.address, "name": rule.name() }))
    }

    /// The household's word stands before any letter: outside the home a folder opens only with «и вне дома»; a
    /// chain through a model in the cloud reads nothing of a folder without «Читать файлы и отвечать по ним» — neither
    /// names nor files (the owner's decision 3, 13.11).
    /// What leaves the house, as the household ticked it: a folder kept at home is not there for a chain from afar, and
    /// a model in the cloud reads only a folder ticked for it. Asked for the home's folders at its Турбо too
    /// (`home::turbo_devices::files`).
    pub fn word(&self, spot: &Spot, letter: &Letter) -> Result<(), BusError> {
        // An app's, a person's and a work's folders are no household's folder: no ticks of «Папки» for them.
        if matches!(spot.kind, Kind::App | Kind::Person | Kind::Work) {
            return Ok(());
        }
        let rule = self.rule(&spot.folder);
        if letter.trail.remote && !rule.remote {
            return Err(BusError::NotFound(letter.to.to_string()));
        }
        let reads =
            matches!(letter.handle.as_str(), "list" | "stat" | "read" | "copy" | "find" | "text" | "preview" | "media");
        if reads && letter.trail.through_cloud() && !rule.model {
            return Err(BusError::Denied(crate::tr!(plugins::home_s_model, name = self.title(&spot.folder))));
        }
        Ok(())
    }

    /// `people/<id>` in an app's own folder is that person's alone (plugins/person.rs): a letter there goes in their
    /// own chain or in the app's own. Anyone else is told there is no such folder, its names neither.
    fn theirs(&self, spot: &Spot, letter: &Letter) -> Result<(), BusError> {
        let refused = match person_of(spot) {
            Some(person) => !sees_as(person, spot, letter),
            // The app's whole folder copied out would take everybody's part of it along.
            None => {
                let whole = spot.kind == Kind::App && spot.rest.is_empty() && letter.handle == "copy";
                whole && spot.root.join(crate::plugins::person::PEOPLE).exists() && !sees_as("", spot, letter)
            }
        };
        if refused {
            return Err(BusError::NotFound(letter.to.to_string()));
        }
        Ok(())
    }

    /// The household's music this gateway keeps, for a letter to its folder; no other folder is asked so.
    fn music_library(&self, letter: &Letter) -> Result<FolderLibrary, BusError> {
        let spot = self.places.spot(&letter.to).ok_or_else(|| self.unknown(&letter.to))?;
        self.word(&spot, letter)?;
        if spot.root != self.places.content.join("music") || !spot.rest.is_empty() {
            return Err(BusError::NotFound(letter.to.to_string()));
        }
        Ok(FolderLibrary::new(self.places.content.clone(), "music", "Track"))
    }

    fn act(&self, letter: &Letter) -> Result<Value, BusError> {
        let spot = self.places.spot(&letter.to).ok_or_else(|| self.unknown(&letter.to))?;
        self.word(&spot, letter)?;
        self.theirs(&spot, letter)?;
        // A move and a copy put into another folder: into another person's neither.
        if let Some(to) = letter.input.get("to").and_then(Value::as_str).and_then(|to| Address::parse(to).ok()) {
            if let Some(target) = self.places.spot(&to) {
                self.theirs(&target, letter)?;
            }
        }
        // A change in a folder: its walk for «найди» is made again.
        if matches!(letter.handle.as_str(), "write" | "remove" | "move" | "mkdir" | "copy") {
            self.finder.forget(&spot.root);
            if let Some(target) = letter.input.get("to").and_then(Value::as_str).and_then(|to| Address::parse(to).ok())
            {
                if let Some(target) = self.places.spot(&target) {
                    self.finder.forget(&target.root);
                }
            }
        }
        let input = &letter.input;
        let failed = |error: std::io::Error| BusError::Failed(error.to_string());
        let writes = matches!(letter.handle.as_str(), "write" | "remove" | "move" | "mkdir");
        // A copy puts into its destination only: the source may be read only (a drive, the music).
        if writes && spot.read_only {
            return Err(BusError::Denied(crate::tr!(plugins::name_is_read, name = self.title(&spot.folder))));
        }
        if spot.kind == Kind::AttachedList {
            return match letter.handle.as_str() {
                "list" => Ok(self.attached_list()),
                "stat" => Ok(json!({ "name": ATTACHED, "address": spot.folder, "folder": true, "size": 0 })),
                "offers" => Ok(json!({ "offers": self.drives().map(|drives| drives.offers()).unwrap_or_default() })),
                "look" | "skip" => self.answer_offer(letter),
                other => Err(BusError::NotFound(crate::tr!(
                    plugins::to_no_action,
                    to = letter.to,
                    verbs = "list, stat, offers, look, skip",
                    verb = other
                ))),
            };
        }
        // A write names a file: one to a folder itself is answered with the address to pass before anything is made
        // (it left an empty folder named as the file in the home folder: the hand check of 11.12, finding 13).
        if letter.handle == "write" && spot.rest.is_empty() {
            return Err(BusError::Failed(crate::tr!(
                plugins::write_to_is,
                to = letter.to,
                shape = self.file_shape(&spot, &letter.to)
            )));
        }
        // A root the gateway owns is made when something is put there; an app's own folder whenever it is used.
        if writes || spot.kind == Kind::App {
            self.made(&spot)?;
        }
        let refused = |why| self.refused(&spot, letter, why);
        match letter.handle.as_str() {
            "list" => {
                let dir = path::existing(&spot.root, &spot.rest).map_err(refused)?;
                let base = path::root(&spot.root).map_err(refused)?;
                let entries = std::fs::read_dir(&dir).map_err(|_| BusError::NotFound(letter.to.to_string()))?;
                let mut items: Vec<Item> = entries
                    .flatten()
                    .filter(|entry| path::shown(&base, &entry.path()))
                    .filter_map(|entry| {
                        let name = entry.file_name().to_string_lossy().to_string();
                        item(&letter.to.join(&name).ok()?, &entry.path())
                    })
                    .collect();
                // Folders first, then names as people count: «2» before «10».
                items.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| natural(&a.name, &b.name)));
                let total = items.len();
                let from = input.get("from").and_then(Value::as_u64).unwrap_or(0) as usize;
                let limit = input.get("limit").and_then(Value::as_u64).map(|limit| limit as usize).unwrap_or(PAGE);
                let page: Vec<Item> = items.into_iter().skip(from).take(limit.clamp(1, PAGE_MOST)).collect();
                let next = (from + page.len() < total).then_some(from + page.len());
                Ok(json!({ "items": page, "total": total, "next": next }))
            }
            "find" => {
                let query = input.get("query").and_then(Value::as_str).unwrap_or_default().trim().to_string();
                if query.is_empty() {
                    return Err(BusError::Failed(crate::tr!(plugins::find_query_what)));
                }
                let dir = path::existing(&spot.root, &spot.rest).map_err(refused)?;
                let limit = input.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
                let (hits, partial) = self.finder.find(&dir, &query, limit).map_err(refused)?;
                let hits: Vec<Value> = hits
                    .into_iter()
                    .filter_map(|hit| {
                        let address = letter.to.join(&hit.path).ok()?;
                        // Found below an app's folder, in a person's own part of it: theirs to find.
                        self.theirs(&self.places.spot(&address)?, letter).ok()?;
                        let kind = kind_of(&hit.name, hit.folder);
                        Some(json!({ "address": address, "name": hit.name, "folder": hit.folder, "kind": kind, "score": hit.score }))
                    })
                    .collect();
                Ok(json!({ "items": hits, "partial": partial }))
            }
            "text" => {
                let (_, found) = path::open(&spot.root, &spot.rest).map_err(refused)?;
                let text = text::text_of(&found).map_err(BusError::Failed)?;
                let part = input.get("part").and_then(Value::as_u64).unwrap_or(0) as usize;
                let (piece, parts) = text::part(&text, part);
                Ok(json!({ "text": piece, "part": part, "parts": parts }))
            }
            // A picture of a file: a photo made small, a video's cover frame (the engine's), as base64 JPEG.
            "preview" => {
                let (_, found) = path::open(&spot.root, &spot.rest).map_err(refused)?;
                let side = input.get("size").and_then(Value::as_u64).unwrap_or(preview::SIDE as u64) as u32;
                let bytes = self.preview_of(&found, side)?;
                Ok(json!({ "base64": B64.encode(&bytes), "type": "image/jpeg", "size": bytes.len() }))
            }
            // A sound for the station's player: the engine's key, on the home network only.
            "play" => {
                let (_, found) = path::open(&spot.root, &spot.rest).map_err(refused)?;
                let audio = media::engine::sniff_file(&found).is_some_and(|sniffed| sniffed.kind == MediaKind::Audio);
                if !audio {
                    return Err(BusError::Failed(crate::tr!(plugins::this_is_not)));
                }
                let app =
                    (letter.from.kind() == address::APP).then(|| letter.from.name().unwrap_or_default().to_string());
                let link = self.media.give(&found, Grant { app, home_only: true }).map_err(BusError::Failed)?;
                Ok(json!({ "id": format!("folder-{}", &link.key[..12]), "title": link.title, "file": link.key }))
            }
            // A link to show or play (the engine's, gateway/media): the panel's viewer and «Папки», an app's window
            // and cards, the computer's screen (src/screen). A file — its link; a folder with `names` — a link for
            // each of them, in one letter. `probe` — how long each plays too.
            "media" => {
                let probe = input.get("probe").and_then(Value::as_bool).unwrap_or(false);
                if let Some(names) = input.get("names").and_then(Value::as_array) {
                    let dir = path::existing(&spot.root, &spot.rest).map_err(refused)?;
                    if !dir.is_dir() {
                        return Err(BusError::Failed(crate::tr!(plugins::names_to_is, to = letter.to)));
                    }
                    let links: Vec<Value> = names
                        .iter()
                        .take(PAGE_MOST)
                        .map(|name| {
                            let name = name.as_str().unwrap_or_default();
                            let plain = !name.is_empty() && !name.contains(['/', '\\']) && !path::hidden(name);
                            let mut rest = spot.rest.clone();
                            rest.push(name.to_string());
                            let found = plain
                                .then(|| path::open(&spot.root, &rest).ok())
                                .flatten()
                                .map(|(_, found)| found)
                                .ok_or_else(|| crate::tr!(plugins::there_is_no_such));
                            match found.and_then(|found| self.link(&spot, letter, &found, probe)) {
                                Ok(mut link) => {
                                    link["name"] = json!(name);
                                    link
                                }
                                Err(error) => json!({ "name": name, "error": error }),
                            }
                        })
                        .collect();
                    return Ok(json!({ "links": links }));
                }
                let (_, found) = path::open(&spot.root, &spot.rest).map_err(refused)?;
                self.link(&spot, letter, &found, probe).map_err(BusError::Failed)
            }
            "stat" => {
                let found = path::existing(&spot.root, &spot.rest).map_err(refused)?;
                let mut stat = item(&letter.to, &found)
                    .map(|item| json!(item))
                    .ok_or_else(|| BusError::NotFound(letter.to.to_string()))?;
                // What leaves the house, as the gateway counts it: the app says names aloud only with `speak`.
                stat["speak"] = json!(self.may_speak(&spot.folder));
                stat["model"] = json!(self.may_model(&spot.folder));
                Ok(stat)
            }
            "read" => {
                let (mut file, _) = path::open(&spot.root, &spot.rest).map_err(refused)?;
                let meta = file.metadata().map_err(failed)?;
                if meta.is_dir() {
                    return Err(BusError::Failed(crate::tr!(plugins::this_is_folder)));
                }
                if meta.len() > self.max_file() {
                    return Err(BusError::Failed(crate::tr!(
                        plugins::file_is_larger,
                        max = self.max_file() / 1024 / 1024
                    )));
                }
                let mut bytes = Vec::with_capacity(meta.len() as usize);
                file.read_to_end(&mut bytes).map_err(failed)?;
                let as_text = input.get("as").and_then(Value::as_str) == Some("text");
                Ok(match (as_text, String::from_utf8(bytes.clone())) {
                    (true, Ok(text)) => json!({ "text": text, "size": bytes.len() }),
                    (true, Err(_)) => return Err(BusError::Failed(crate::tr!(plugins::file_is_not))),
                    (false, _) => json!({ "base64": B64.encode(&bytes), "size": bytes.len() }),
                })
            }
            "write" => {
                let bytes =
                    match (input.get("text").and_then(Value::as_str), input.get("base64").and_then(Value::as_str)) {
                        (Some(text), _) => text.as_bytes().to_vec(),
                        (None, Some(data)) => B64
                            .decode(data.split_once(',').map(|(_, data)| data).unwrap_or(data))
                            .map_err(|_| BusError::Failed(crate::tr!(plugins::base64_cannot_be)))?,
                        (None, None) => return Err(BusError::Failed(crate::tr!(plugins::write_text_or))),
                    };
                if bytes.len() as u64 > self.max_file() {
                    return Err(BusError::Failed(crate::tr!(
                        plugins::file_is_larger_than,
                        max = self.max_file() / 1024 / 1024
                    )));
                }
                let target = path::writable(&spot.root, &spot.rest).map_err(refused)?;
                let before = target.symlink_metadata().ok().filter(|meta| meta.is_file()).map(|meta| meta.len());
                // A file of the household's replaced: its old self waits in the bin for a week, as a removed one.
                if before.is_some() {
                    if let Some(bin) = &spot.bin {
                        let into = bin.join(crate::utils::ids::random_hex(6));
                        let name = target.file_name().map(|name| name.to_os_string()).unwrap_or_default();
                        std::fs::create_dir_all(&into)
                            .and_then(|()| path::copy_any(&target, &into.join(name)))
                            .map_err(failed)?;
                    }
                }
                self.room(&spot, (bytes.len() as u64).saturating_sub(before.unwrap_or(0)))?;
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(failed)?;
                }
                // A temporary file renamed into place: a half-written file is never seen.
                let temp = target.with_file_name(format!(".part-{}", crate::utils::ids::random_hex(4)));
                std::fs::write(&temp, &bytes).map_err(failed)?;
                std::fs::rename(&temp, &target).map_err(|error| {
                    let _ = std::fs::remove_file(&temp);
                    failed(error)
                })?;
                self.tell(
                    letter,
                    &spot.folder,
                    if before.is_none() { "file.added" } else { "file.changed" },
                    &letter.to,
                );
                Ok(json!({ "address": letter.to.to_string(), "size": bytes.len() }))
            }
            "mkdir" => {
                if spot.rest.is_empty() {
                    return Ok(json!({ "address": letter.to.to_string() }));
                }
                let target = path::writable(&spot.root, &spot.rest).map_err(refused)?;
                std::fs::create_dir_all(&target).map_err(failed)?;
                Ok(json!({ "address": letter.to.to_string() }))
            }
            "remove" => {
                if spot.rest.is_empty() {
                    return Err(BusError::Denied(crate::tr!(plugins::folder_itself_cannot)));
                }
                // The entry itself — a link is taken away as a link, never followed to what it points at.
                let entry = path::entry(&spot.root, &spot.rest).map_err(refused)?;
                let binned = self.discard(&spot, &entry)?;
                self.tell(letter, &spot.folder, "file.removed", &letter.to);
                Ok(json!({ "removed": letter.to.to_string(), "bin": binned }))
            }
            "move" => {
                let to = input
                    .get("to")
                    .and_then(Value::as_str)
                    .and_then(|to| Address::parse(to).ok())
                    .ok_or_else(|| BusError::Failed(crate::tr!(plugins::move_to_address)))?;
                let target = self.places.spot(&to).ok_or_else(|| self.unknown(&to))?;
                if target.read_only || target.kind == Kind::AttachedList {
                    return Err(BusError::Denied(crate::tr!(
                        plugins::nothing_can_be,
                        name = self.title(&target.folder)
                    )));
                }
                if target.rest.is_empty() {
                    return Err(BusError::Failed(crate::tr!(
                        plugins::to_to_is,
                        to = to,
                        shape = self.file_shape(&target, &to)
                    )));
                }
                if spot.rest.is_empty() {
                    return Err(BusError::Denied(crate::tr!(plugins::folder_itself_cannot_be)));
                }
                let from = path::entry(&spot.root, &spot.rest).map_err(refused)?;
                self.made(&target)?;
                let destination =
                    path::writable(&target.root, &target.rest).map_err(|why| self.refused(&target, letter, why))?;
                if destination.symlink_metadata().is_ok() {
                    return Err(BusError::Failed(crate::tr!(plugins::to_already_has, to = to)));
                }
                if target.root != spot.root {
                    let size = Places::size_of(&from).max(from.symlink_metadata().map(|meta| meta.len()).unwrap_or(0));
                    self.room(&target, size)?;
                }
                if let Some(parent) = destination.parent() {
                    std::fs::create_dir_all(parent).map_err(failed)?;
                }
                path::move_any(&from, &destination).map_err(failed)?;
                self.tell(letter, &spot.folder, "file.removed", &letter.to);
                self.tell(letter, &target.folder, "file.added", &to);
                Ok(json!({ "address": to.to_string() }))
            }
            "copy" => {
                let to = input
                    .get("to")
                    .and_then(Value::as_str)
                    .and_then(|to| Address::parse(to).ok())
                    .ok_or_else(|| BusError::Failed(crate::tr!(plugins::copy_to_address)))?;
                let target = self.places.spot(&to).ok_or_else(|| self.unknown(&to))?;
                if target.read_only || target.kind == Kind::AttachedList {
                    return Err(BusError::Denied(crate::tr!(
                        plugins::nothing_can_be,
                        name = self.title(&target.folder)
                    )));
                }
                if target.rest.is_empty() {
                    return Err(BusError::Failed(crate::tr!(
                        plugins::to_to_is,
                        to = to,
                        shape = self.file_shape(&target, &to)
                    )));
                }
                let from = path::existing(&spot.root, &spot.rest).map_err(refused)?;
                self.made(&target)?;
                let wanted =
                    path::writable(&target.root, &target.rest).map_err(|why| self.refused(&target, letter, why))?;
                let destination = path::free(&wanted);
                let size = Places::size_of(&from).max(std::fs::metadata(&from).map(|meta| meta.len()).unwrap_or(0));
                if size > self.max_file() && !from.is_dir() {
                    return Err(BusError::Failed(crate::tr!(
                        plugins::file_is_larger_than,
                        max = self.max_file() / 1024 / 1024
                    )));
                }
                self.room(&target, size)?;
                if let Some(parent) = destination.parent() {
                    std::fs::create_dir_all(parent).map_err(failed)?;
                }
                path::copy_any(&from, &destination).map_err(failed)?;
                let mut parts = target.rest.clone();
                if let (Some(last), Some(name)) = (parts.last_mut(), destination.file_name()) {
                    *last = name.to_string_lossy().to_string();
                }
                let copied = target.folder.join(&parts.join("/")).map_err(BusError::Failed)?;
                self.tell(letter, &target.folder, "file.added", &copied);
                Ok(json!({ "address": copied.to_string() }))
            }
            other => Err(BusError::NotFound(crate::tr!(
                plugins::to_no_action,
                to = letter.to,
                verbs = VERBS.join(", "),
                verb = other
            ))),
        }
    }
}

impl Provider for Files {
    fn kind(&self) -> &'static str {
        address::FILES
    }

    fn participants(&self) -> Vec<Participant> {
        let mut folders = Vec::new();
        let mut add = |path: &str| {
            if let Ok(address) = Address::parse(&format!("files/{path}")) {
                if let Some(participant) = self.participant(&address) {
                    folders.push(participant);
                }
            }
        };
        for name in HOME_FOLDERS {
            add(&format!("home/{name}"));
        }
        // A folder a person made in the home folder in Finder («Рецепты») is the household's too.
        for entry in std::fs::read_dir(&self.places.home).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let reserved = name == ATTACHED
                || name == PROJECTS
                || HOME_FOLDERS.contains(&name.as_str())
                || CONTENT_FOLDERS.iter().any(|(title, _)| *title == name);
            if !reserved && !path::hidden(&name) && entry.path().is_dir() {
                add(&format!("home/{name}"));
            }
        }
        for (name, _) in CONTENT_FOLDERS {
            add(&format!("home/{name}"));
        }
        add(&format!("home/{ATTACHED}"));
        for attached in self.places.attached() {
            add(&format!("home/{ATTACHED}/{}", attached.name));
        }
        for entry in std::fs::read_dir(self.places.files.join("person")).into_iter().flatten().flatten() {
            add(&format!("person/{}", entry.file_name().to_string_lossy()));
        }
        for entry in std::fs::read_dir(self.places.projects()).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !path::hidden(&name) && entry.path().is_dir() {
                add(&format!("project/{name}"));
            }
        }
        folders
    }

    fn participant(&self, address: &Address) -> Option<Participant> {
        let spot = self.places.spot(address)?;
        // A name the questions put in quotes: «менять файлы в папке «Документы»».
        let title = self.title(&spot.folder);
        Some(Participant { address: spot.folder.clone(), title, private: spot.private, owner: spot.owner.clone() })
    }

    fn handles(&self, address: &Address) -> Vec<Handle> {
        let Some(spot) = self.places.spot(address) else { return Vec::new() };
        // A folder of the home folder is open to the roles the household ticked (an app's and a person's are theirs, a
        // work's is the chat's).
        let roles =
            (!matches!(spot.kind, Kind::App | Kind::Person | Kind::Work)).then(|| self.rule(&spot.folder).roles);
        handles_of(&spot).into_iter().map(|handle| handle.for_roles(roles.clone())).collect()
    }

    /// An app owns its folder; a person their own folder. A work's folder is the chat's, and the chat is every
    /// person's who holds its right: each of them reads it as their own (its handles need the chat's right), while an
    /// app or an agent, never its owner, finds nothing there.
    fn owns(&self, from: &Address, to: &Address) -> bool {
        match self.places.spot(to) {
            Some(spot) if spot.kind == Kind::Work => from.kind() == address::PERSON,
            Some(spot) => spot.owner.is_some_and(|owner| &owner == from),
            None => false,
        }
    }

    fn call(&self, letter: Letter) -> BoxFuture<'static, Result<Value, BusError>> {
        // A move and a copy put into another folder too: the bus checks that destination for the same caller and chain.
        if letter.handle == "move" || letter.handle == "copy" {
            let to = letter.input.get("to").and_then(Value::as_str).and_then(|to| Address::parse(to).ok());
            if let (Some(to), Some(bus)) = (to, self.bus()) {
                match bus.decide(&letter.trail, &letter.from, &to, "write") {
                    Ok(decision) if decision.verdict == crate::bus::policy::Verdict::Allow => {}
                    Ok(_) | Err(_) => {
                        let to = to.to_string();
                        return Box::pin(async move {
                            Err(BusError::Denied(crate::tr!(plugins::nothing_can_be_put, to = to)))
                        });
                    }
                }
            }
        }
        // What the home's hub asks a Турбо for «Своя музыка» (home::turbo_devices): the music here, found and titled as
        // this gateway finds its own. No verb of the folder for apps: `handles` does not name it.
        if letter.handle == MUSIC_ASKED {
            let library = self.music_library(&letter);
            return Box::pin(async move {
                let input = &letter.input;
                let query = input.get("query").and_then(Value::as_str).filter(|query| !query.trim().is_empty());
                let limit = input.get("limit").and_then(Value::as_u64).unwrap_or(100).min(PAGE_MOST as u64) as usize;
                let found = library?.look(query.map(str::to_string), limit, has_address).await;
                Ok(json!({ "items": found.iter().map(track_of).collect::<Vec<_>>() }))
            });
        }
        let result = self.act(&letter);
        Box::pin(async move { result })
    }
}

/// The home folder of music, at every place of the home.
pub const MUSIC_FOLDER: &str = "files/home/Music";
/// The hub's letter to that folder of its Турбо.
pub const MUSIC_ASKED: &str = "music";

/// Whether a track under CONTENT_DIR has an address in the home folder of music. A name no address takes («P!nk - F**kin'
/// Perfect.mp3») could be found and never fetched.
pub fn has_address(content: &str) -> bool {
    content.strip_prefix("music/").is_some_and(|path| Address::parse(&format!("{MUSIC_FOLDER}/{path}")).is_ok())
}

/// A file of the household's music as an app's item (`system/content`): its place under CONTENT_DIR, the link is made
/// by the gateway that plays it.
pub fn track_of(item: &MediaItem) -> Value {
    json!({
        "id": item.id,
        "content": item.id,
        "title": item.title,
        "subtitle": item.subtitle,
        "type": item.r#type,
        "codec": item.codec,
        "durationMs": item.duration_ms,
    })
}

/// Whose part of an app's own folder a place is (`people/<id>/…`, plugins/person.rs); none for the rest of it and for
/// every other folder.
fn person_of(spot: &Spot) -> Option<&str> {
    (spot.kind == Kind::App).then(|| crate::plugins::person::whose(spot.rest.iter().map(String::as_str))).flatten()
}

/// Whether a letter's chain may see a person's part of an app's own folder: the chain is that person's, or the app's on
/// its own. Another app in the chain sees none of it, whoever opened that one and whatever folders it was given.
/// `person` empty is the list of the people who have something there: the app's alone.
fn sees_as(person: &str, spot: &Spot, letter: &Letter) -> bool {
    use crate::core::identity::PrincipalKind;
    let owners = |app: &String| spot.owner.as_ref().is_some_and(|owner| owner == &Address::app(app));
    if !letter.trail.chain.iter().all(owners) {
        return false;
    }
    match &*letter.trail.root {
        crate::bus::trail::Root::App(id) => owners(id),
        crate::bus::trail::Root::Principal(principal) => {
            principal.kind == PrincipalKind::User && !person.is_empty() && principal.id == person
        }
    }
}

/// What a folder can do, on the ladder (a Турбо's flash drive at the centre too: `home::turbo_devices::files`).
pub fn handles_of(spot: &Spot) -> Vec<Handle> {
    let mut handles = vec![
        Handle::new("list", Level::See).titled(&crate::tr!(plugins::list)),
        Handle::new("stat", Level::See).titled(&crate::tr!(plugins::size_and_time)),
    ];
    if spot.kind == Kind::AttachedList {
        handles.push(Handle::new("offers", Level::See).titled(&crate::tr!(plugins::what_can_be)));
        handles.push(Handle::new("look", Level::Call).titled(&crate::tr!(plugins::open_flash_drive)));
        handles.push(Handle::new("skip", Level::Call).titled(&crate::tr!(plugins::do_not_open)));
        return handles;
    }
    // A work's folder (an agent's card): read, shown in the chat, copied into a folder of the home. Only by the chat's
    // right of the person who started the chain.
    if spot.kind == Kind::Work {
        let chat = Some(use_of(CapabilityName::Chat));
        handles.push(Handle::new("read", Level::Call).titled(&crate::tr!(plugins::read)));
        handles.push(Handle::new("text", Level::Call).titled(&crate::tr!(plugins::read_document_s)));
        handles.push(Handle::new("preview", Level::Call).titled(&crate::tr!(plugins::show_picture)));
        handles.push(Handle::new("media", Level::Call).titled(&crate::tr!(plugins::show_and_play)));
        handles.push(Handle::new("copy", Level::Call).titled(&crate::tr!(plugins::copy_to_home)));
        return handles.into_iter().map(|handle| handle.needs(chat.clone())).collect();
    }
    handles.push(Handle::new("find", Level::See).titled(&crate::tr!(plugins::search_by_names)));
    handles.push(Handle::new("read", Level::Call).titled(&crate::tr!(plugins::read)));
    handles.push(Handle::new("text", Level::Call).titled(&crate::tr!(plugins::read_document_s)));
    handles.push(Handle::new("preview", Level::Call).titled(&crate::tr!(plugins::show_picture)));
    handles.push(Handle::new("play", Level::Call).titled(&crate::tr!(plugins::play_on_speaker)));
    handles.push(Handle::new("media", Level::Call).titled(&crate::tr!(plugins::show_and_play)));
    handles.push(Handle::new("copy", Level::Call).titled(&crate::tr!(plugins::copy_to_home)));
    if !spot.read_only {
        handles.push(Handle::new("write", Level::Edit).titled(&crate::tr!(plugins::put_and_change)));
        handles.push(Handle::new("mkdir", Level::Edit).titled(&crate::tr!(plugins::create_folders)));
        handles.push(Handle::new("move", Level::Edit).titled(&crate::tr!(plugins::move_text)));
        handles.push(Handle::new("remove", Level::Edit).titled(&crate::tr!(plugins::delete)));
    }
    for news in ["file.added", "file.changed", "file.removed"] {
        handles.push(Handle::new(news, Level::Listen).titled(&crate::tr!(plugins::folder_news)));
    }
    handles
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(station: bool) -> (Files, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), station);
        std::fs::create_dir_all(dir.path().join("content/music")).unwrap();
        places.prepare();
        (Files::new(places, Arc::new(|_| 1)), dir)
    }

    fn letter(to: &str, handle: &str, input: Value) -> Letter {
        Letter {
            id: 1,
            from: Address::app("paint"),
            to: Address::parse(to).unwrap(),
            handle: handle.into(),
            input,
            files: vec![],
            trail: crate::bus::Trail::app("paint"),
        }
    }

    async fn run(files: &Files, to: &str, handle: &str, input: Value) -> Result<Value, BusError> {
        files.call(letter(to, handle, input)).await
    }

    #[test]
    fn places_name_where_each_address_lives() {
        let (files, _dir) = made(false);
        let spot = files.places.spot(&Address::parse("files/home/Pictures/лето.png").unwrap()).unwrap();
        assert_eq!(spot.folder.as_str(), "files/home/Pictures");
        assert!(spot.path().ends_with("files/home/Pictures/лето.png"));
        let music = files.places.spot(&Address::parse("files/home/Music/a.mp3").unwrap()).unwrap();
        assert!(music.read_only && music.path().ends_with("content/music/a.mp3"));
        let person = files.places.spot(&Address::parse("files/person/u1/diary.txt").unwrap()).unwrap();
        assert!(person.private);
        assert_eq!(person.owner.unwrap().as_str(), "person/u1");
        assert!(files.places.spot(&Address::parse("files/home").unwrap()).is_none());
        assert!(files.owns(&Address::app("paint"), &Address::parse("files/app/paint/tmp/a.png").unwrap()));
        assert!(!files.owns(&Address::app("other"), &Address::parse("files/app/paint/a.png").unwrap()));
    }

    #[tokio::test]
    async fn an_app_writes_reads_lists_moves_and_removes_in_its_own_folder() {
        let (files, _dir) = made(false);
        run(&files, "files/app/paint/tmp/a.txt", "write", json!({"text": "привет"})).await.unwrap();
        let read = run(&files, "files/app/paint/tmp/a.txt", "read", json!({"as": "text"})).await.unwrap();
        assert_eq!(read["text"], "привет");
        let list = run(&files, "files/app/paint/tmp", "list", json!({})).await.unwrap();
        assert_eq!(list["items"][0]["name"], "a.txt");
        assert_eq!(list["items"].as_array().unwrap().len(), 1, "no half-written file is seen: {list}");
        run(&files, "files/app/paint/tmp/a.txt", "move", json!({"to": "files/app/paint/done/a.txt"})).await.unwrap();
        assert!(run(&files, "files/app/paint/tmp/a.txt", "read", json!({})).await.is_err());
        let removed = run(&files, "files/app/paint/done/a.txt", "remove", json!({})).await.unwrap();
        assert_eq!(removed["bin"], false);
        // Music is the household's own and read only here.
        assert!(matches!(
            run(&files, "files/home/Music/x.mp3", "write", json!({"text": "x"})).await,
            Err(BusError::Denied(_))
        ));
    }

    /// `people/<id>` in an app's own folder (plugins/person.rs): the app on its own and that very person are given it.
    /// Another person, the admin, the voice of the house and a key are told there is nothing, whatever the verb; so is
    /// another app, even opened by that person.
    #[tokio::test]
    async fn a_persons_part_of_an_apps_folder_is_for_them_and_the_app() {
        use crate::bus::Trail;
        use crate::core::identity::principal::{household_principal, user_principal};
        use crate::core::identity::{Principal, PrincipalKind, Role};
        let (files, _dir) = made(false);
        let letter_of = "files/app/paint/people/anna-id/letter.txt";
        run(&files, letter_of, "write", json!({"text": "ключ под ковриком"})).await.unwrap();
        run(&files, "files/app/paint/common.txt", "write", json!({"text": "ключ от краски"})).await.unwrap();
        let by = |trail: &Trail, to: &str, handle: &str, input: Value| {
            files.call(Letter { trail: trail.clone(), ..letter(to, handle, input) })
        };
        let anna = user_principal("anna-id", "Анна", Role::Member, None);
        let read = json!({"as": "text"});
        for hers in [Trail::principal(&anna), Trail::principal(&anna).entering("paint").unwrap(), Trail::app("paint")] {
            let text = by(&hers, letter_of, "read", read.clone()).await.unwrap();
            assert_eq!(text["text"], "ключ под ковриком");
        }
        let people = by(&Trail::app("paint"), "files/app/paint/people", "list", json!({})).await.unwrap();
        assert_eq!(people["items"][0]["name"], "anna-id", "the app itself knows for whom it keeps something");

        let key = Principal { kind: PrincipalKind::ApiKey, ..anna.clone() };
        let others = [
            ("another person", Trail::principal(&user_principal("boris-id", "Борис", Role::Admin, None))),
            ("the voice of the house", Trail::principal(&household_principal(Role::Member, None))),
            ("her key", Trail::principal(&key)),
            ("another app she opened", Trail::principal(&anna).entering("other").unwrap()),
            ("the app opened from another app", Trail::app("other").entering("paint").unwrap()),
        ];
        let documents = json!({"to": "files/home/Documents/mine.txt"});
        for (who, trail) in &others {
            for (to, handle, input) in [
                (letter_of, "read", read.clone()),
                ("files/app/paint/People/anna-id/letter.txt", "read", read.clone()),
                ("files/app/paint/people/anna-id", "list", json!({})),
                ("files/app/paint/people", "list", json!({})),
                (letter_of, "copy", documents.clone()),
                (letter_of, "move", documents.clone()),
                (letter_of, "remove", json!({})),
                (letter_of, "write", json!({"text": "чужое"})),
                ("files/app/paint/common.txt", "copy", json!({"to": "files/app/paint/people/anna-id/x.txt"})),
                ("files/app/paint", "copy", json!({"to": "files/home/Documents/all"})),
            ] {
                let answer = by(trail, to, handle, input).await;
                assert!(matches!(answer, Err(BusError::NotFound(_))), "{who}: {handle} {to}: {answer:?}");
            }
            // A search of the app's folder brings its common files alone.
            let found = by(trail, "files/app/paint", "find", json!({"query": "letter"})).await.unwrap();
            assert_eq!(found["items"], json!([]), "{who}");
            let found = by(trail, "files/app/paint", "find", json!({"query": "common"})).await.unwrap();
            assert_eq!(found["items"][0]["name"], "common.txt", "{who}");
        }
        let hers = by(&Trail::principal(&anna), "files/app/paint", "find", json!({"query": "letter"})).await.unwrap();
        assert_eq!(hers["items"][0]["address"], letter_of);
        assert!(!files.places.home.join("Documents/mine.txt").exists());
        assert!(!files.places.home.join("Documents/all").exists());
        assert_eq!(run(&files, letter_of, "read", read).await.unwrap()["text"], "ключ под ковриком", "as it was");
    }

    #[tokio::test]
    async fn the_quota_and_the_stations_room_hold_and_the_households_files_go_to_the_bin() {
        let (files, _dir) = made(false);
        let big = B64.encode(vec![0u8; 1024 * 1024 + 10]);
        let over = run(&files, "files/app/paint/big.bin", "write", json!({"base64": big})).await;
        assert!(matches!(over, Err(BusError::Failed(ref why)) if why.contains("своя папка полна")), "{over:?}");
        run(&files, "files/home/Documents/a.txt", "write", json!({"text": "x"})).await.unwrap();
        let removed = run(&files, "files/home/Documents/a.txt", "remove", json!({})).await.unwrap();
        assert_eq!(removed["bin"], true);
        assert_eq!(Places::size_of(&files.places.home_bin()), 1, "it waits in the home folder's bin");
        let (station, _dir) = made(true);
        let chunk = B64.encode(vec![0u8; 900 * 1024]);
        let mut refused = None;
        for index in 0..7 {
            let at = format!("files/home/Photos/{index}.bin");
            if let Err(error) = run(&station, &at, "write", json!({"base64": chunk})).await {
                refused = Some((index, error));
                break;
            }
        }
        let (index, error) = refused.expect("the station's room holds");
        assert_eq!(index, 5);
        assert!(matches!(error, BusError::Failed(ref why) if why.contains("на колонке")), "{error:?}");
    }

    #[tokio::test]
    async fn a_visible_home_folder_is_where_the_households_files_are() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("DuoWave");
        let places =
            Places::new(&dir.path().join("data"), &dir.path().join("content"), false).with_home(Some(home.clone()));
        places.prepare();
        let files = Files::new(places, Arc::new(|_| 64));
        // A file a person put in Finder is the bus's at once.
        std::fs::write(home.join("Photos/лето.jpg"), "jpeg").unwrap();
        let list = run(&files, "files/home/Photos", "list", json!({})).await.unwrap();
        assert_eq!(list["items"][0]["address"], "files/home/Photos/лето.jpg");
        run(&files, "files/project/сайт/index.html", "write", json!({"text": "<p>"})).await.unwrap();
        assert!(home.join("Projects/сайт/index.html").is_file());
        #[cfg(unix)]
        {
            // A link out of «Фото» — into «Документы» or to the disk — is no file for the bus.
            std::fs::write(home.join("Documents/паспорт.txt"), "secret").unwrap();
            std::os::unix::fs::symlink(home.join("Documents"), home.join("Photos/туда")).unwrap();
            assert!(matches!(
                run(&files, "files/home/Photos/туда/паспорт.txt", "read", json!({})).await,
                Err(BusError::NotFound(_))
            ));
            let list = run(&files, "files/home/Photos", "list", json!({})).await.unwrap();
            assert_eq!(list["items"].as_array().unwrap().len(), 1, "the link is not listed: {list}");
            // Removing a link takes the link away, never what it points at.
            let removed = run(&files, "files/home/Photos/туда", "remove", json!({})).await;
            assert!(removed.is_err(), "a link out of the folder is not there to remove: {removed:?}");
            assert!(home.join("Documents/паспорт.txt").is_file());
        }
        assert!(matches!(
            run(&files, "files/home/Photos/.hidden", "write", json!({"text": "x"})).await,
            Err(BusError::NotFound(_))
        ));
    }

    /// The hand check of 11.12, finding 13: a file written to `files/home/<name>` failed with «нужно имя файла в
    /// папке», and the face could not tell what to pass. An error for an input of the wrong shape says the shape that
    /// is right: a file's address inside the folder, the home's folders for a name that is none of them, the verbs,
    /// the folders' addresses.
    #[tokio::test]
    async fn an_input_of_the_wrong_shape_is_answered_with_the_shape_to_pass() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        places.prepare();
        let files = Files::new(places, Arc::new(|_| 64));
        let said = |result: Result<Value, BusError>| match result {
            Err(error) => error.to_string(),
            Ok(value) => panic!("went through: {value}"),
        };
        // A name in the home folder is a folder of it, not a file: a file goes inside one of its folders.
        let text = json!({ "text": "заметки" });
        let home = said(run(&files, "files/home/Заметки встречи.txt", "write", text.clone()).await);
        assert!(home.contains("files/home/<папка>/<имя файла>") && home.contains("Documents"), "{home}");
        assert!(!files.places.home.join("Заметки встречи.txt").exists(), "no folder is made for it");
        let folder = said(run(&files, "files/home/Documents", "write", text.clone()).await);
        assert!(folder.contains("files/home/Documents/<имя файла>"), "{folder}");
        run(&files, "files/home/Documents/Заметки встречи.txt", "write", text).await.expect("the shape it named");
        // Into a folder itself.
        let moved =
            run(&files, "files/home/Documents/Заметки встречи.txt", "move", json!({ "to": "files/home/Photos" }));
        assert!(said(moved.await).contains("files/home/Photos/<имя файла>"));
        // `names` with a file.
        let names = run(&files, "files/home/Documents/Заметки встречи.txt", "media", json!({ "names": ["a.jpg"] }));
        assert!(said(names.await).contains("names передают с адресом папки"));
        // No such verb, no such place.
        let verb = said(run(&files, "files/home/Documents", "save", json!({})).await);
        assert!(verb.contains("нет действия «save»") && verb.contains("write") && verb.contains("list"), "{verb}");
        let nowhere = said(run(&files, "files/Заметки.txt", "write", json!({ "text": "x" })).await);
        assert!(nowhere.contains("files/home/<папка>/…") && nowhere.contains("files/project/<id>/…"), "{nowhere}");
    }

    #[tokio::test]
    async fn what_is_attached_is_listed_and_read_only_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let usb = dir.path().join("usb");
        std::fs::create_dir_all(usb.join("DCIM")).unwrap();
        std::fs::write(usb.join("DCIM/1.jpg"), "jpeg").unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        places.prepare();
        places.set_attached(vec![AttachedPlace { name: "Флешка".into(), path: usb.clone(), write: false }]);
        let files = Files::new(places, Arc::new(|_| 64));
        let list = run(&files, "files/home/Connected", "list", json!({})).await.unwrap();
        assert_eq!(list["items"][0]["name"], "Флешка");
        assert_eq!(list["items"][0]["here"], true);
        let read = run(&files, "files/home/Connected/Флешка/DCIM/1.jpg", "read", json!({"as": "text"})).await.unwrap();
        assert_eq!(read["text"], "jpeg");
        assert!(matches!(
            run(&files, "files/home/Connected/Флешка/new.txt", "write", json!({"text": "x"})).await,
            Err(BusError::Denied(_))
        ));
        std::fs::remove_dir_all(&usb).unwrap();
        let gone = run(&files, "files/home/Connected/Флешка", "list", json!({})).await;
        assert!(matches!(gone, Err(BusError::NotFound(ref why)) if why.contains("сейчас нет")), "{gone:?}");
    }

    #[tokio::test]
    async fn a_folder_lists_by_pages_finds_reads_shows_and_plays() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        places.prepare();
        let files = Files::new(places.clone(), Arc::new(|_| 64));
        let docs = places.home.join("Documents");
        for n in [10, 2, 1] {
            std::fs::write(docs.join(format!("{n}.txt")), "x").unwrap();
        }
        std::fs::create_dir_all(docs.join("Рецепты")).unwrap();
        std::fs::write(docs.join("Рецепты/Борщ.txt"), "Свёкла\n\nКапуста").unwrap();
        let names = |list: &Value| -> Vec<String> {
            list["items"].as_array().unwrap().iter().map(|item| item["name"].as_str().unwrap().to_string()).collect()
        };
        let first = run(&files, "files/home/Documents", "list", json!({"limit": 2})).await.unwrap();
        assert_eq!(names(&first), ["Рецепты", "1.txt"], "folders first, then as people count");
        assert_eq!((&first["total"], &first["next"]), (&json!(4), &json!(2)));
        assert_eq!(first["items"][0]["kind"], "folder");
        let rest = run(&files, "files/home/Documents", "list", json!({"from": 2})).await.unwrap();
        assert_eq!(names(&rest), ["2.txt", "10.txt"]);
        assert!(rest["next"].is_null());
        let found = run(&files, "files/home/Documents", "find", json!({"query": "борщ"})).await.unwrap();
        assert_eq!(found["items"][0]["address"], "files/home/Documents/Рецепты/Борщ.txt");
        let text = run(&files, "files/home/Documents/Рецепты/Борщ.txt", "text", json!({})).await.unwrap();
        assert_eq!((&text["text"], &text["parts"]), (&json!("Свёкла\n\nКапуста"), &json!(1)));
        // A file written through the bus is found at once: the walk is made again.
        run(&files, "files/home/Documents/Борщ зелёный.txt", "write", json!({"text": "щавель"})).await.unwrap();
        let found = run(&files, "files/home/Documents", "find", json!({"query": "борщ"})).await.unwrap();
        assert_eq!(found["items"].as_array().unwrap().len(), 2, "{found}");
        // A picture made small.
        image::RgbImage::from_pixel(800, 600, image::Rgb([10, 20, 30])).save(places.home.join("Photos/a.png")).unwrap();
        let shown = run(&files, "files/home/Photos/a.png", "preview", json!({"size": 200})).await.unwrap();
        let bytes = B64.decode(shown["base64"].as_str().unwrap()).unwrap();
        assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 200);
        // A song played on the station by a link for one file.
        std::fs::create_dir_all(places.content.join("music")).unwrap();
        std::fs::write(places.content.join("music/песня.mp3"), "mp3").unwrap();
        let played = run(&files, "files/home/Music/песня.mp3", "play", json!({})).await.unwrap();
        let token = played["file"].as_str().unwrap();
        assert!(files.played(token).unwrap().ends_with("песня.mp3"));
        assert!(files.played("0".repeat(48).as_str()).is_none());
        let kind = crate::plugins::media::kind_for(crate::skills::capabilities::CapabilityName::Music);
        let item = crate::plugins::media::media_item("folders", kind, &played, Some("http://gw:80/media")).unwrap();
        assert_eq!(item.url, format!("http://gw:80/media/v/{token}"));
        assert_eq!(item.title, "песня");
        assert!(run(&files, "files/home/Documents/1.txt", "play", json!({})).await.is_err(), "not a sound");
    }

    #[tokio::test]
    async fn gives_the_engines_keys_to_show_and_play() {
        let (files, _dir) = made(false);
        let places = files.places.clone();
        std::fs::create_dir_all(places.home.join("Photos")).unwrap();
        image::RgbImage::from_pixel(64, 48, image::Rgb([1, 2, 3])).save(places.home.join("Photos/кот.png")).unwrap();
        // 16 kHz mono 16 bit: 32 000 bytes a second, 48 000 of them.
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data".to_vec();
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.resize(wav.len() + 48_000, 0);
        std::fs::write(places.home.join("Photos/голос.wav"), &wav).unwrap();
        std::fs::write(places.home.join("Photos/список.txt"), "молоко").unwrap();
        // One file: a key for the app that asked; a folder kept at home (no «и вне дома») opens at home only.
        let one = run(&files, "files/home/Photos/кот.png", "media", json!({})).await.unwrap();
        assert_eq!((one["kind"].as_str(), one["mime"].as_str()), (Some("image"), Some("image/png")));
        let key = one["file"].as_str().unwrap();
        assert_eq!(one["url"], format!("/media/v/{key}"));
        let ticket = files.media().ticket(key).unwrap();
        assert_eq!((ticket.app.as_deref(), ticket.home_only), (Some("paint"), true));
        assert!(files.played(key).unwrap().ends_with("кот.png"));
        // A page of a folder in one letter, with how long each plays; the same file for the same asker — the same key.
        let names = json!(["кот.png", "голос.wav", "список.txt", "../кот.png", ".hidden"]);
        let page = run(&files, "files/home/Photos", "media", json!({"names": names, "probe": true})).await.unwrap();
        let links = page["links"].as_array().unwrap();
        assert_eq!(links[0]["file"], one["file"]);
        assert_eq!((links[1]["kind"].as_str(), links[1]["duration"].as_f64()), (Some("audio"), Some(1.5)));
        assert!(links[2]["error"].as_str().unwrap().contains("не фото"), "{page}");
        assert!(links[3]["error"].is_string() && links[4]["error"].is_string(), "only names in that folder");
        // An app's own folder opens wherever the panel works.
        std::fs::create_dir_all(places.apps.join("paint")).unwrap();
        std::fs::write(places.apps.join("paint/серия.wav"), &wav).unwrap();
        let own = run(&files, "files/app/paint/серия.wav", "media", json!({})).await.unwrap();
        assert!(!files.media().ticket(own["file"].as_str().unwrap()).unwrap().home_only);
        // A sound has no picture; a sound for the station's player opens at home only.
        assert!(run(&files, "files/home/Photos/голос.wav", "preview", json!({})).await.is_err());
        let played = run(&files, "files/app/paint/серия.wav", "play", json!({})).await.unwrap();
        assert!(files.media().ticket(played["file"].as_str().unwrap()).unwrap().home_only);
    }

    #[tokio::test]
    async fn a_replaced_file_of_the_household_waits_in_the_bin() {
        let (files, _dir) = made(false);
        run(&files, "files/home/Documents/a.txt", "write", json!({"text": "старое"})).await.unwrap();
        run(&files, "files/home/Documents/a.txt", "write", json!({"text": "новое"})).await.unwrap();
        let read = run(&files, "files/home/Documents/a.txt", "read", json!({"as": "text"})).await.unwrap();
        assert_eq!(read["text"], "новое");
        let bin = files.places.home_bin();
        let kept: Vec<String> = std::fs::read_dir(&bin)
            .unwrap()
            .flatten()
            .map(|dir| std::fs::read_to_string(dir.path().join("a.txt")).unwrap())
            .collect();
        assert_eq!(kept, ["старое"]);
        // An app's own folder keeps no bin.
        run(&files, "files/app/paint/b.txt", "write", json!({"text": "1"})).await.unwrap();
        run(&files, "files/app/paint/b.txt", "write", json!({"text": "2"})).await.unwrap();
        assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 1);
    }

    #[test]
    fn names_go_as_people_count() {
        let mut names = vec!["Фото 10", "фото 2", "Фото 1", "a", "B"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["a", "B", "Фото 1", "фото 2", "Фото 10"]);
    }

    #[test]
    fn the_sweep_cleans_old_tmp_files_only() {
        let (files, _dir) = made(false);
        let tmp = files.places.apps.join("paint/tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("fresh.txt"), "x").unwrap();
        assert_eq!(files.places.sweep(), 0);
        assert!(tmp.join("fresh.txt").exists());
    }

    /// A work's folder (docs/plans/own-agent/result-cards.md): the people of the chat read it by the chat's right, a
    /// guest too; no app, not even in «Свободно», and no agent sees it; nothing writes there.
    #[tokio::test]
    async fn a_works_folder_is_the_chats_people_alone_and_read_only() {
        use crate::core::identity::principal::{api_key_principal, household_principal, user_principal};
        let (bus, _) = crate::bus::tests::bus();
        let (files, _dir) = made(false);
        let folder = files.places.work("17").unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.txt"), "постер").unwrap();
        let files = Arc::new(files);
        files.set_bus(Arc::downgrade(&bus));
        bus.register(files);
        let file = Address::parse("files/work/17/a.txt").unwrap();
        let read = |trail: crate::bus::Trail, from: &str, handle: &str| {
            let (bus, file) = (bus.clone(), file.clone());
            let from = Address::parse(from).unwrap();
            let handle = handle.to_string();
            async move { bus.call(trail, from, file, &handle, json!({"as": "text"}), vec![]).await }
        };
        let member = || crate::bus::Trail::principal(&user_principal("u1", "Мама", Role::Member, None));
        let guest = || crate::bus::Trail::principal(&household_principal(Role::Guest, None));
        assert_eq!(read(member(), "person/u1", "read").await.unwrap()["text"], "постер");
        assert_eq!(read(guest(), "person/household", "read").await.unwrap()["text"], "постер");
        let written = read(member(), "person/u1", "write").await;
        assert!(written.is_err(), "{written:?}");
        // No app, even in «Свободно», and no agent: not there at all.
        bus.links.set_mode(Some(&Address::app("paint")), Some(crate::bus::links::Mode::Free), None).unwrap();
        let app = read(crate::bus::Trail::app("paint"), "app/paint", "read").await;
        assert!(matches!(app, Err(BusError::NotFound(_))), "{app:?}");
        let agent = read(member(), "agent/hermes", "read").await;
        assert!(matches!(agent, Err(BusError::NotFound(_))), "{agent:?}");
        // A key without the chat's right: refused.
        let key = crate::bus::Trail::principal(&api_key_principal("k1", "ключ", &[]));
        let refused = read(key, "person/k1", "read").await;
        assert!(matches!(refused, Err(BusError::Denied(_))), "{refused:?}");
    }
}
