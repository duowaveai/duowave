//! `/api/v1/folders`: the home folder for the panel (docs/plans/shared-folders.md, «Пульт — «Папки»»). A person sees
//! the folders their role sees; the admin also where each is and changes their ticks. Attaching a folder of the disk —
//! picked in the system's window, typed, or dropped on the app's window — is the admin's, from this computer only:
//! only it knows its disk. A drive offered is opened by anyone of the family (a press here, or «да» to the station).
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use axum::extract::{Path as UrlPath, Query};
use axum::routing::{delete, get, post, put};
use axum::Router;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::drives::Offer;
use super::path;
use super::places::{Kind, ATTACHED, CONTENT_FOLDERS, PROJECTS};
use super::rules::{Change, Folders, How, Rule};
use super::Files;
use crate::bus::address::Address;
use crate::bus::BusFolders;
use crate::bus::{Bus, BusError, Level};
use crate::core::identity::permissions::{use_of, PLUGINS_MANAGE};
use crate::core::identity::principal::Principal;
use crate::core::identity::roles::Role;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::plugins::PluginHost;
use crate::skills::capabilities::CapabilityName;

/// The system's window to pick a folder: the desktop app's (tauri-plugin-dialog), set once at its start. Its title
/// in; the folder picked out, none when the person closed the window.
pub type Picker = Arc<dyn Fn(String) -> BoxFuture<'static, Option<PathBuf>> + Send + Sync>;

static PICKER: OnceLock<Picker> = OnceLock::new();

/// The desktop app gives its window to pick a folder.
pub fn set_picker(picker: Picker) {
    let _ = PICKER.set(picker);
}

pub fn routes<S: crate::bus::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/folders", get(view))
        .route("/api/v1/folders/attach", post(attach))
        .route("/api/v1/folders/pick", post(pick))
        .route("/api/v1/folders/offers/{id}/look", post(look))
        .route("/api/v1/folders/offers/{id}/skip", post(skip))
        .route("/api/v1/folders/attached/{name}", delete(detach))
        .route("/api/v1/folders/rules", put(change))
        .route("/api/v1/folders/reveal", post(reveal))
        .route("/api/v1/folders/browse", get(browse))
        .route("/api/v1/folders/preview", get(preview))
        .route("/api/v1/folders/size", get(size))
}

/// The person's own place on the bus: what the panel reads, it reads as them — their role, their home or not.
fn person_letter(caller: &Caller) -> Result<(crate::bus::Trail, Address), ApiError> {
    let principal = caller.permitted(&use_of(CapabilityName::Plugins))?.clone();
    let from = Address::new(crate::bus::address::PERSON, &principal.id).map_err(ApiError::bad_request)?;
    let trail = crate::bus::Trail::principal(&principal).from_afar(caller.zone == Zone::Remote);
    Ok((trail, from))
}

fn bus_error(error: BusError) -> ApiError {
    match error {
        BusError::NotFound(why) => ApiError::not_found(why),
        BusError::Denied(why) => ApiError::forbidden(why),
        other => ApiError::bad_request(other.to_string()),
    }
}

#[derive(Deserialize)]
struct BrowseQuery {
    address: String,
    #[serde(default)]
    from: Option<u64>,
    #[serde(default)]
    limit: Option<u64>,
}

/// A folder's list for the panel, a page at a time, read as the person.
async fn browse(Uses(bus): Uses<Arc<Bus>>, caller: Caller, Query(query): Query<BrowseQuery>) -> ApiResult<Value> {
    let (trail, from) = person_letter(&caller)?;
    let to = Address::parse(&query.address).map_err(ApiError::bad_request)?;
    let input = json!({ "from": query.from, "limit": query.limit });
    bus.call(trail, from, to, "list", input, vec![]).await.map(ok).map_err(bus_error)
}

#[derive(Deserialize)]
struct PreviewQuery {
    address: String,
    #[serde(default)]
    size: Option<u32>,
}

/// A picture of a folder made small, for the panel's own view of the folder (as the person).
async fn preview(
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Query(query): Query<PreviewQuery>,
) -> Result<axum::response::Response, ApiError> {
    let (trail, from) = person_letter(&caller)?;
    let to = Address::parse(&query.address).map_err(ApiError::bad_request)?;
    let input = json!({ "size": query.size.unwrap_or(super::preview::SIDE) });
    let shown = bus.call(trail, from, to, "preview", input, vec![]).await.map_err(bus_error)?;
    jpeg(&shown)
}

/// A preview's answer as the picture itself: the panel's `<img>` takes it as a blob.
pub fn jpeg(shown: &Value) -> Result<axum::response::Response, ApiError> {
    use axum::http::{header, HeaderValue};
    use axum::response::IntoResponse;
    use base64::Engine as _;
    let data = shown.get("base64").and_then(Value::as_str).unwrap_or_default();
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(ApiError::internal)?;
    let mut response = bytes.into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"));
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=300"));
    Ok(response)
}

#[derive(Deserialize)]
struct SizeQuery {
    address: String,
}

/// How many files a folder holds and how big it is — counted up to 50 000 entries and 5 seconds. Of the music, whose
/// folder besides this one plays (`also`): the window «Музыка» says where songs are looked for.
async fn size(Uses(bus): Uses<Arc<Bus>>, caller: Caller, Query(query): Query<SizeQuery>) -> ApiResult<Value> {
    caller.permitted(PLUGINS_MANAGE)?;
    let files = files(&bus)?;
    let address = Address::parse(&query.address).map_err(ApiError::bad_request)?;
    let spot = files.places().spot(&address).ok_or_else(|| ApiError::not_found(crate::tr!(plugins::no_such_folder)))?;
    let root =
        path::existing(&spot.root, &spot.rest).map_err(|_| ApiError::not_found(crate::tr!(plugins::this_folder_is)))?;
    let counted = tokio::task::spawn_blocking(move || count(&root)).await.map_err(ApiError::internal)?;
    let also = (address.as_str() == super::MUSIC_FOLDER).then(|| files.music_turbo()).flatten();
    Ok(ok(json!({ "files": counted.0, "bytes": counted.1, "partial": counted.2, "also": also })))
}

/// Files and bytes below a folder, links not followed; stops at its limits (`partial`).
fn count(root: &std::path::Path) -> (u64, u64, bool) {
    let began = std::time::Instant::now();
    let (mut files, mut bytes) = (0u64, 0u64);
    let mut queue = vec![root.to_path_buf()];
    while let Some(dir) = queue.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if files >= 50_000 || began.elapsed() > std::time::Duration::from_secs(5) {
                return (files, bytes, true);
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if path::hidden(&name) {
                continue;
            }
            match entry.path().symlink_metadata() {
                Ok(meta) if meta.is_dir() => queue.push(entry.path()),
                Ok(meta) if meta.is_file() => {
                    files += 1;
                    bytes += meta.len();
                }
                _ => {}
            }
        }
    }
    (files, bytes, false)
}

fn files(bus: &Bus) -> Result<Arc<Files>, ApiError> {
    bus.files().ok_or_else(|| ApiError::unavailable(crate::tr!(plugins::there_are_no)))
}

fn folders(files: &Files) -> Result<Arc<Folders>, ApiError> {
    files.folders().ok_or_else(|| ApiError::unavailable(crate::tr!(plugins::there_are_no)))
}

/// The role a person sees folders with: a key and the gateway see what the admin sees.
fn role_of(principal: &Principal) -> Role {
    principal.role.unwrap_or(Role::Admin)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppReach {
    id: String,
    title: String,
    level: Level,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FolderView {
    address: Address,
    name: String,
    /// `home`, `content` (music, tales), `attached`, `project`.
    kind: &'static str,
    here: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    rule: Rule,
    /// The apps that reach it and how far (the admin's view).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    apps: Vec<AppReach>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct View {
    /// Where the home folder is (the admin's view).
    #[serde(skip_serializing_if = "Option::is_none")]
    home: Option<String>,
    /// The home folder is a person's own folder, seen in Finder.
    visible: bool,
    /// The Турбо whose folders are the home's too: a folder's list here shows its files beside these (step 11 check,
    /// finding 12: on a station's hub the Mac's `~/DuoWave` was nowhere to be seen).
    #[serde(skip_serializing_if = "Option::is_none")]
    turbo: Option<String>,
    /// Something may be attached here (a computer's gateway with FOLDERS on).
    attach: bool,
    /// The system's window to pick a folder is here (the desktop app).
    pick: bool,
    /// The request comes from this computer: «Показать в Finder» and attaching work.
    local: bool,
    /// What leaves the house now: Yandex's voice says our answers; the model of «Мозг» is in the cloud.
    yandex_voice: bool,
    cloud_model: bool,
    folders: Vec<FolderView>,
    offers: Vec<Offer>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
}

/// The apps that reach a folder: each installed app's reach on the bus, links and older rights both.
fn reach(plugins: &PluginHost, bus: &Bus, folder: &Address) -> Vec<AppReach> {
    plugins
        .installed_all()
        .iter()
        .filter_map(|package| {
            let id = package.manifest.id.clone();
            let level = bus.reach(&Address::app(&id), folder);
            (level > Level::None).then(|| AppReach { id, title: package.manifest.title.clone(), level })
        })
        .collect()
}

/// Every folder of the home folder a person of `role` sees: the household's (those made at the start and any a
/// person made in Finder), the music and tales, what is attached, the projects.
fn folder_views(plugins: &PluginHost, bus: &Bus, files: &Files, role: Role, admin: bool) -> Vec<FolderView> {
    let places = files.places();
    let Some(folders) = files.folders() else { return Vec::new() };
    let mut views = Vec::new();
    let mut add = |address: Address, kind: &'static str| {
        let Some(spot) = places.spot(&address) else { return };
        let rule = folders.rule(&spot.folder);
        if !rule.sees(role) {
            return;
        }
        let here = path::root(&spot.root).is_ok();
        let path = admin.then(|| spot.root.to_string_lossy().to_string());
        let rule = if admin { rule } else { Rule { path: None, volume: None, ..rule } };
        let apps = if admin { reach(plugins, bus, &spot.folder) } else { Vec::new() };
        let name = if kind == "project" { files.project_title(&rule.name()) } else { rule.name() };
        views.push(FolderView { name, address: spot.folder, kind, here, path, rule, apps });
    };
    let mut names: Vec<String> = std::fs::read_dir(&places.home)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| {
            !path::hidden(name)
                && name != ATTACHED
                && name != PROJECTS
                && !CONTENT_FOLDERS.iter().any(|(title, _)| title == name)
        })
        .collect();
    names.sort();
    for name in names {
        if let Ok(address) = Address::parse(&format!("files/home/{name}")) {
            add(address, "home");
        }
    }
    for (title, _) in CONTENT_FOLDERS {
        if let Ok(address) = Address::parse(&format!("files/home/{title}")) {
            add(address, "content");
        }
    }
    for rule in folders.attached() {
        add(rule.address.clone(), "attached");
    }
    let mut projects: Vec<String> = std::fs::read_dir(places.projects())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| !path::hidden(name))
        .collect();
    projects.sort();
    for name in projects {
        if let Ok(address) = Address::parse(&format!("files/project/{name}")) {
            add(address, "project");
        }
    }
    views
}

async fn view(Uses(bus): Uses<Arc<Bus>>, Uses(plugins): Uses<Arc<PluginHost>>, caller: Caller) -> ApiResult<View> {
    let principal = caller.permitted(&use_of(CapabilityName::Plugins))?.clone();
    let files = files(&bus)?;
    let admin = crate::core::identity::can(Some(&principal), PLUGINS_MANAGE);
    let local = caller.zone == Zone::Local;
    let remote = caller.zone == Zone::Remote;
    let mut folders = folder_views(&plugins, &bus, &files, role_of(&principal), admin);
    if remote {
        folders.retain(|folder| folder.rule.remote);
    }
    let (yandex_voice, cloud_model) = files.leaving();
    Ok(ok(View {
        yandex_voice,
        cloud_model,
        home: admin.then(|| files.places().home.to_string_lossy().to_string()),
        visible: files.places().visible(),
        turbo: files.turbo(),
        attach: files.drives().is_some(),
        pick: PICKER.get().is_some() && local,
        local,
        folders,
        offers: if remote { Vec::new() } else { files.drives().map(|drives| drives.offers()).unwrap_or_default() },
        notes: if admin { files.places().notes() } else { Vec::new() },
    }))
}

/// The admin, from this computer: only it knows its disk.
fn admin_here(caller: &Caller) -> Result<Principal, ApiError> {
    let principal = caller.permitted(PLUGINS_MANAGE)?.clone();
    caller.zone_at_least(Zone::Local)?;
    Ok(principal)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachBody {
    path: String,
    #[serde(default)]
    name: Option<String>,
}

async fn attach(Uses(bus): Uses<Arc<Bus>>, caller: Caller, Body(body): Body<AttachBody>) -> ApiResult<Rule> {
    let principal = admin_here(&caller)?;
    let files = files(&bus)?;
    files.drives().ok_or_else(|| ApiError::forbidden(crate::tr!(plugins::nothing_can_be_connected)))?;
    let folders = folders(&files)?;
    let path = PathBuf::from(body.path.trim());
    folders
        .attach(&path, body.name.as_deref(), How::Picked, None, Some(&principal.id))
        .map(ok)
        .map_err(ApiError::bad_request)
}

async fn pick(Uses(bus): Uses<Arc<Bus>>, caller: Caller) -> ApiResult<Value> {
    let principal = admin_here(&caller)?;
    let files = files(&bus)?;
    files.drives().ok_or_else(|| ApiError::forbidden(crate::tr!(plugins::nothing_can_be_connected)))?;
    let picker = PICKER.get().cloned().ok_or_else(|| ApiError::conflict(crate::tr!(plugins::there_is_no_picker)))?;
    let Some(path) = picker(crate::tr!(plugins::connect_folder_to)).await else {
        return Ok(ok(json!({ "cancelled": true })));
    };
    let rule =
        folders(&files)?.attach(&path, None, How::Picked, None, Some(&principal.id)).map_err(ApiError::bad_request)?;
    Ok(ok(json!({ "rule": rule })))
}

/// Who may answer an offer: a drive — anyone of the family at home; a folder of the disk — the admin here.
fn may_answer(caller: &Caller, offer: &Offer) -> Result<Principal, ApiError> {
    match offer.kind {
        super::drives::OfferKind::Drive => {
            let principal = caller.permitted(&use_of(CapabilityName::Plugins))?.clone();
            caller.zone_at_least(Zone::Home)?;
            if principal.role == Some(Role::Guest) {
                return Err(ApiError::forbidden(crate::tr!(plugins::guest_cannot_open)));
            }
            Ok(principal)
        }
        super::drives::OfferKind::Dropped => admin_here(caller),
    }
}

async fn look(Uses(bus): Uses<Arc<Bus>>, caller: Caller, UrlPath(id): UrlPath<String>) -> ApiResult<Rule> {
    let drives = files(&bus)?.drives().ok_or_else(|| ApiError::not_found(crate::tr!(plugins::there_are_no_offers)))?;
    let offer = drives.offer(&id).ok_or_else(|| ApiError::not_found(crate::tr!(plugins::this_offer_is)))?;
    let principal = may_answer(&caller, &offer)?;
    drives.look(&id, Some(&principal.id)).map(ok).map_err(ApiError::bad_request)
}

async fn skip(Uses(bus): Uses<Arc<Bus>>, caller: Caller, UrlPath(id): UrlPath<String>) -> ApiResult<Value> {
    let drives = files(&bus)?.drives().ok_or_else(|| ApiError::not_found(crate::tr!(plugins::there_are_no_offers)))?;
    let offer = drives.offer(&id).ok_or_else(|| ApiError::not_found(crate::tr!(plugins::this_offer_is)))?;
    may_answer(&caller, &offer)?;
    drives.skip(&id).map_err(ApiError::bad_request)?;
    Ok(ok(json!({ "skipped": id })))
}

async fn detach(Uses(bus): Uses<Arc<Bus>>, caller: Caller, UrlPath(name): UrlPath<String>) -> ApiResult<Value> {
    caller.permitted(PLUGINS_MANAGE)?;
    caller.zone_at_least(Zone::Home)?;
    folders(&*files(&bus)?)?.detach(&name).map_err(ApiError::bad_request)?;
    Ok(ok(json!({ "detached": name })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangeBody {
    address: String,
    #[serde(flatten)]
    change: Change,
}

async fn change(Uses(bus): Uses<Arc<Bus>>, caller: Caller, Body(body): Body<ChangeBody>) -> ApiResult<Rule> {
    caller.permitted(PLUGINS_MANAGE)?;
    caller.zone_at_least(Zone::Home)?;
    let address = Address::parse(&body.address).map_err(ApiError::bad_request)?;
    folders(&*files(&bus)?)?.change(&address, &body.change).map(ok).map_err(ApiError::bad_request)
}

#[derive(Deserialize)]
struct RevealBody {
    address: String,
}

/// «Показать в Finder», «Показать в папке»: the folder opens in the system's file manager on this computer, a file is
/// shown in the folder it lies in.
async fn reveal(Uses(bus): Uses<Arc<Bus>>, caller: Caller, Body(body): Body<RevealBody>) -> ApiResult<Value> {
    let principal = caller.permitted(&use_of(CapabilityName::Plugins))?.clone();
    caller.zone_at_least(Zone::Local)?;
    let files = files(&bus)?;
    let address = Address::parse(&body.address).map_err(ApiError::bad_request)?;
    let shown = shown_to(&files, &principal, &address)?;
    show_in_files(&shown).map_err(|error| ApiError::internal(crate::tr!(plugins::did_not_open, error = error)))?;
    Ok(ok(json!({ "shown": address })))
}

/// The place on the disk that may be shown to this person in the file manager: a home's folder their role sees, or
/// what lies in one. A work's folder (the pictures and files of an agent's card) is not shown: the card opens its file
/// itself, and only of the kinds a card takes (`/api/v1/cards/file/open`, client/files.rs).
pub(crate) fn shown_to(files: &Files, principal: &Principal, address: &Address) -> Result<PathBuf, ApiError> {
    let none = || ApiError::not_found(crate::tr!(plugins::no_such_folder));
    let spot = files.places().spot(address).ok_or_else(none)?;
    if matches!(spot.kind, Kind::App | Kind::Person | Kind::Work) {
        return Err(ApiError::forbidden(crate::tr!(plugins::this_folder_cannot)));
    }
    if files.folders().is_some_and(|folders| !folders.rule(&spot.folder).sees(role_of(principal))) {
        return Err(none());
    }
    path::existing(&spot.root, &spot.rest).map_err(|_| ApiError::not_found(crate::tr!(plugins::this_folder_is)))
}

/// Shows a place in the system's file manager: Finder, Explorer, the desktop's own on Linux.
pub(crate) fn show_in_files(path: &std::path::Path) -> std::io::Result<()> {
    let path = crate::utils::files::plain(path.to_path_buf());
    let (program, words) = file_manager(std::env::consts::OS, &path, path.is_dir());
    let mut command = crate::utils::process::quiet_std(program);
    #[cfg(windows)]
    for word in words {
        use std::os::windows::process::CommandExt;
        command.raw_arg(word);
    }
    #[cfg(not(windows))]
    command.args(words);
    command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    command.spawn().map(|_| ())
}

/// The file manager's program and its words for a place. A file is shown in its folder and never handed over itself:
/// `open` and `xdg-open` would start it, a script too, past the kinds «Открыть в…» takes (client/files.rs,
/// `openable`). On a Mac a folder with an extension may be a program (`.app`, `.workflow`), so it is shown the same way.
fn file_manager(os: &str, path: &std::path::Path, folder: bool) -> (&'static str, Vec<OsString>) {
    let itself = || path.as_os_str().to_owned();
    match os {
        "macos" if folder && path.extension().is_none() => ("open", vec![itself()]),
        "macos" => ("open", vec!["-R".into(), itself()]),
        // Explorer reads its line by itself, so the place is quoted here; a name on Windows has no quotes in it.
        "windows" if folder => ("explorer", vec![format!("\"{}\"", path.display()).into()]),
        "windows" => ("explorer", vec![format!("/select,\"{}\"", path.display()).into()]),
        _ if folder => ("xdg-open", vec![itself()]),
        _ => ("xdg-open", vec![path.parent().unwrap_or(path).as_os_str().to_owned()]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Found in the checks of 23.12: «Показать в папке» gave the file itself to `open`, so a script in a project's
    /// folder would have started.
    #[test]
    fn a_file_is_shown_in_its_folder_and_never_started() {
        let words = |os: &str, path: &str, folder: bool| {
            let (program, words) = file_manager(os, std::path::Path::new(path), folder);
            let words: Vec<String> = words.iter().map(|word| word.to_string_lossy().into_owned()).collect();
            format!("{program} {}", words.join(" "))
        };
        assert_eq!(words("macos", "/data/trip/run.command", false), "open -R /data/trip/run.command");
        assert_eq!(words("macos", "/data/trip", true), "open /data/trip");
        assert_eq!(
            words("macos", "/data/trip/Map.app", true),
            "open -R /data/trip/Map.app",
            "a program is a folder too"
        );
        assert_eq!(words("windows", "C:\\my trip\\run.bat", false), "explorer /select,\"C:\\my trip\\run.bat\"");
        assert_eq!(words("windows", "C:\\my trip", true), "explorer \"C:\\my trip\"");
        assert_eq!(words("linux", "/data/trip", true), "xdg-open /data/trip");
        #[cfg(unix)]
        assert_eq!(words("linux", "/data/trip/run.sh", false), "xdg-open /data/trip");
    }
}
