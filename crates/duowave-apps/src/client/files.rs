//! A card's file, the part `file` (bus/cards.rs; docs/plans/own-agent/result-cards.md, «New card parts»): what the
//! panel asks of it, and its two buttons. A file of the home's folders by its bus address, the works' place
//! `files/work/<id>` among them (what DuoWave took for an agent's card), never of an app's or a person's own folder.
//!
//! The routes (the chat's right, `use:chat`, as the chat that shows the card):
//! - `GET /api/v1/cards/file?address=files/…` → `{name, size, open, here}`: the file as it is now, whether its own
//!   program opens it for this caller, and whether they are at this computer;
//! - `POST /api/v1/cards/file/open {address}` → `{opened, shown}`: «Открыть», the computer opens it with its own
//!   program. From this computer only, and a thing to read, look at or listen to only (`OPENED`): a file that may run is
//!   never handed over, it is shown in its folder, and so is one the computer has no program for (`shown`);
//! - `GET /api/v1/cards/file/bytes?address=…` → the file itself, to keep: on another device, that device's own programs
//!   open it (the owner's word of 24.12: DuoWave shows what is worth showing, the rest is the device's);
//! - `POST /api/v1/cards/file/save {address}` → `{address, name}`: «Сохранить в «Документы»», a copy in the home
//!   folder's `Documents`, « (2)» before the extension when its name is taken there.
//!
//! A folder the household closed to the person's role is closed here too, and one kept at home is closed to a person
//! outside it; a work's folder is the chat's and opens wherever the chat does (bus/providers/files/places.rs). A
//! station's gateway keeps no such files and says so in words.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{Query, Request};
use axum::http::{header, HeaderValue};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};

use super::attach::free_name;
use crate::bus::address::Address;
use crate::bus::providers::files::{path, places::Spot, routes::show_in_files, Files, Kind};
use crate::bus::{Bus, BusFolders, Trail};
use crate::core::identity::permissions::use_of;
use crate::core::identity::{Principal, Role};
use crate::gateway::media::engine;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::skills::capabilities::CapabilityName;

/// Where «Сохранить в «Документы»» puts its copy: the home folder's documents.
const DOCUMENTS: &str = "files/home/Documents";
/// What «Открыть» hands to the computer's program: documents, pictures, sound, films and plain data
/// (docs/plans/own-agent/result-cards.md, «Pictures and files»). Anything else, a script, an app, a page with code, a
/// shortcut, is only shown in its folder: a card must not run a thing on the computer by a press.
const OPENED: &[&str] = &[
    "pdf", "jpg", "jpeg", "png", "webp", "gif", "heic", "tiff", "csv", "tsv", "xlsx", "xls", "ods", "numbers", "docx",
    "doc", "odt", "rtf", "pages", "pptx", "ppt", "odp", "key", "epub", "txt", "md", "log", "json", "geojson", "xml",
    "yaml", "yml", "toml", "gpx", "srt", "mp3", "m4a", "wav", "ogg", "flac", "mp4", "mov", "webm",
];
/// How long the computer's program is given to say that it cannot open a file.
const OPEN_WAIT: Duration = Duration::from_secs(2);

crate::route_needs!(Arc<Bus>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/cards/file", get(about))
        .route("/api/v1/cards/file/open", post(open))
        .route("/api/v1/cards/file/bytes", get(bytes))
        .route("/api/v1/cards/file/save", post(save))
}

#[derive(Debug, Deserialize)]
struct FileAsked {
    address: String,
}

/// The person who asks, by the chat's right; a station's gateway keeps no such files.
pub(super) fn asker(caller: &Caller) -> Result<Principal, ApiError> {
    let principal = caller.permitted(&use_of(CapabilityName::Chat))?.clone();
    if cfg!(feature = "station") {
        return Err(ApiError::conflict(crate::tr!(plugins::on_speaker_files)));
    }
    Ok(principal)
}

pub(super) fn files_of(bus: &Bus) -> Result<Arc<Files>, ApiError> {
    bus.files().ok_or_else(|| ApiError::conflict(crate::tr!(plugins::home_folder_is)))
}

/// A person's role; a key without one stands as the admin, as for the folders' own routes.
fn role_of(principal: &Principal) -> Role {
    principal.role.unwrap_or(Role::Admin)
}

fn joined(error: tokio::task::JoinError) -> ApiError {
    ApiError::internal(error.to_string())
}

/// Why a file of a place does not go to a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Closed {
    /// An app's own folder, or a person's.
    Own,
    /// Its folder is closed to the person's role.
    Role,
    /// Its folder is kept at home, and the person is not there.
    Away,
}

/// Whether a file of this place goes to this person where they are, as the household said of its folder; true: on the
/// home network only. A work's folder is the chat's and opens wherever the chat does.
pub(super) fn let_out(files: &Files, principal: &Principal, zone: Zone, spot: &Spot) -> Result<bool, Closed> {
    match spot.kind {
        Kind::App | Kind::Person => Err(Closed::Own),
        Kind::Work => Ok(false),
        _ => {
            let rule = files.rule(&spot.folder);
            if !rule.sees(role_of(principal)) {
                Err(Closed::Role)
            } else if zone == Zone::Remote && !rule.remote {
                Err(Closed::Away)
            } else {
                Ok(!rule.remote)
            }
        }
    }
}

/// The file of a card as this person may have it: its address and its place on the disk, every link resolved. A file
/// of a home's folder the person's role sees, and for a person outside the home one the household opened there; a
/// work's file for whoever holds the chat's right. A file not there and a file not theirs read the same.
pub(super) fn card_file(
    files: &Files,
    principal: &Principal,
    zone: Zone,
    address: &str,
) -> Result<(Address, PathBuf), ApiError> {
    let gone = || ApiError::not_found(crate::tr!(plugins::this_file_is));
    let address = Address::parse(address).map_err(ApiError::bad_request)?;
    let spot = files.places().spot(&address).ok_or_else(gone)?;
    let_out(files, principal, zone, &spot).map_err(|closed| match closed {
        Closed::Own => ApiError::forbidden(crate::tr!(plugins::this_file_is_not)),
        Closed::Role | Closed::Away => gone(),
    })?;
    let real = path::existing(&spot.root, &spot.rest).map_err(|_| gone())?;
    if spot.rest.is_empty() || !real.is_file() {
        return Err(gone());
    }
    Ok((address, real))
}

/// Whether «Открыть» may hand this file to the computer's program: its real name ends in one of `OPENED`, it is a
/// file that may not be run, and on a Mac it names no program of its own (the mark
/// `com.apple.LaunchServices.OpenWith` sends even a PDF wherever it says).
pub(super) fn openable(real: &Path) -> bool {
    let extension = real.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    OPENED.contains(&extension.as_str()) && real.is_file() && !runs(real) && !own_program(real)
}

#[cfg(unix)]
fn runs(real: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(real).map(|meta| (meta.permissions().mode() & 0o111) != 0).unwrap_or(true)
}

#[cfg(not(unix))]
fn runs(_: &Path) -> bool {
    false
}

/// The mark by which a Mac opens one file with a program of its own choosing.
#[cfg(target_os = "macos")]
const OPEN_WITH: &str = "com.apple.LaunchServices.OpenWith";

#[cfg(target_os = "macos")]
fn own_program(real: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let (Ok(path), Ok(name)) = (std::ffi::CString::new(real.as_os_str().as_bytes()), std::ffi::CString::new(OPEN_WITH))
    else {
        return true;
    };
    // SAFETY: both strings end in NUL and live through the call; a null buffer of size 0 only asks for the mark's
    // size, nothing is written.
    let size =
        unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), std::ptr::null_mut(), 0, 0, libc::XATTR_NOFOLLOW) };
    size >= 0
}

#[cfg(not(target_os = "macos"))]
fn own_program(_: &Path) -> bool {
    false
}

/// Hands a file to the computer's own program for it: `open` on a Mac, Explorer on Windows, the desktop's `xdg-open`
/// on Linux, the path one argument and no shell between. `open` says at once that no program takes the file;
/// `xdg-open` may stay with the program it started, so what still runs after `OPEN_WAIT` is waited for aside.
fn hand_over(real: &Path) -> Result<(), ApiError> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program)
        .arg(crate::utils::files::plain(real.to_path_buf()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| ApiError::internal(crate::tr!(plugins::did_not_open_error, error = error)))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            // Explorer answers 1 though it opened the file.
            Ok(Some(status)) if status.success() || cfg!(windows) => return Ok(()),
            Ok(Some(_)) => return Err(ApiError::conflict(crate::tr!(plugins::computer_did_not))),
            Ok(None) if started.elapsed() < OPEN_WAIT => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
        }
    }
}

/// Copies a file's bytes into a folder under a name not taken there, never over a file: a name taken meanwhile is
/// passed by for the next one. The bytes alone: no mark of a program to open it with, no right to run.
pub(super) fn copy_into(source: &Path, folder: &Path, name: &str) -> std::io::Result<PathBuf> {
    let mut from = std::fs::File::open(source)?;
    let mut taken = None;
    for _ in 0..3 {
        let target = free_name(folder, name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&target) {
            Ok(mut to) => {
                return match std::io::copy(&mut from, &mut to) {
                    Ok(_) => Ok(target),
                    Err(error) => {
                        drop(to);
                        let _ = std::fs::remove_file(&target);
                        Err(error)
                    }
                };
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => taken = Some(error),
            Err(error) => return Err(error),
        }
    }
    Err(taken.unwrap_or_else(|| std::io::ErrorKind::AlreadyExists.into()))
}

/// A copy of a card's file in the home folder's «Документы», under a free name: its address there and its name.
pub(crate) fn keep_copy(
    files: &Files,
    principal: &Principal,
    zone: Zone,
    address: &str,
) -> Result<(Address, String), ApiError> {
    let (_, source) = card_file(files, principal, zone, address)?;
    let name = source.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    keep_in_documents(files, principal, |folder| copy_into(&source, folder, &name))
}

/// Puts something in the home folder's «Документы»: `put` writes it there and says where. Its address and its name.
pub(super) fn keep_in_documents(
    files: &Files,
    principal: &Principal,
    put: impl FnOnce(&Path) -> std::io::Result<PathBuf>,
) -> Result<(Address, String), ApiError> {
    let documents = Address::parse(DOCUMENTS).map_err(ApiError::internal)?;
    let not_ready = || ApiError::conflict(crate::tr!(plugins::home_folder_is));
    let spot = files.places().spot(&documents).ok_or_else(not_ready)?;
    if !files.rule(&spot.folder).sees(role_of(principal)) {
        return Err(ApiError::forbidden(crate::tr!(plugins::documents_folder_is)));
    }
    let failed = |error: std::io::Error| ApiError::internal(crate::tr!(plugins::copy_could_not, error = error));
    std::fs::create_dir_all(&spot.root).map_err(failed)?;
    let folder = path::root(&spot.root).map_err(|_| not_ready())?;
    let copy = put(&folder).map_err(failed)?;
    let name = copy.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
    let saved = documents.join(&name).map_err(ApiError::internal)?;
    Ok((saved, name))
}

async fn about(Uses(bus): Uses<Arc<Bus>>, caller: Caller, Query(asked): Query<FileAsked>) -> ApiResult<Value> {
    let principal = asker(&caller)?;
    let files = files_of(&bus)?;
    let (zone, here) = (caller.zone, caller.zone_at_least(Zone::Local).is_ok());
    let facts = tokio::task::spawn_blocking(move || -> Result<Value, ApiError> {
        let (_, real) = card_file(&files, &principal, zone, &asked.address)?;
        let size = std::fs::metadata(&real).map(|meta| meta.len()).unwrap_or(0);
        let name = real.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        Ok(json!({ "name": name, "size": size, "open": here && openable(&real), "here": here }))
    })
    .await
    .map_err(joined)??;
    Ok(ok(facts))
}

async fn open(Uses(bus): Uses<Arc<Bus>>, caller: Caller, Body(asked): Body<FileAsked>) -> ApiResult<Value> {
    let principal = asker(&caller)?;
    caller.zone_at_least(Zone::Local)?;
    let files = files_of(&bus)?;
    let zone = caller.zone;
    let (opened, shown) = tokio::task::spawn_blocking(move || -> Result<(Address, bool), ApiError> {
        let (address, real) = card_file(&files, &principal, zone, &asked.address)?;
        let shown = !openable(&real) || hand_over(&real).is_err();
        if shown {
            show_in_files(&real)
                .map_err(|error| ApiError::internal(crate::tr!(plugins::did_not_open, error = error)))?;
        }
        Ok((address, shown))
    })
    .await
    .map_err(joined)??;
    Ok(ok(json!({ "opened": opened, "shown": shown })))
}

/// The file itself, for a device that keeps it and opens it with its own programs.
async fn bytes(
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Query(asked): Query<FileAsked>,
    request: Request,
) -> Result<Response, ApiError> {
    let principal = asker(&caller)?;
    let files = files_of(&bus)?;
    let zone = caller.zone;
    let (_, real) = tokio::task::spawn_blocking(move || card_file(&files, &principal, zone, &asked.address))
        .await
        .map_err(joined)??;
    let name = real.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let mut response = engine::serve_whole(&real, request).await?;
    engine::safe(response.headers_mut(), "private, no-cache");
    to_keep(&mut response, &name)?;
    Ok(response)
}

/// Says that a file is to be kept, not shown, and under what name.
pub(super) fn to_keep(response: &mut Response, name: &str) -> Result<(), ApiError> {
    let coded: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>().replace('+', "%20");
    let said = HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{coded}")).map_err(ApiError::internal)?;
    response.headers_mut().insert(header::CONTENT_DISPOSITION, said);
    Ok(())
}

async fn save(Uses(bus): Uses<Arc<Bus>>, caller: Caller, Body(asked): Body<FileAsked>) -> ApiResult<Value> {
    let principal = asker(&caller)?;
    let files = files_of(&bus)?;
    let zone = caller.zone;
    let (saved, name) = tokio::task::spawn_blocking({
        let principal = principal.clone();
        move || keep_copy(&files, &principal, zone, &asked.address)
    })
    .await
    .map_err(joined)??;
    told_kept(&bus, &principal, zone, &saved);
    Ok(ok(json!({ "address": saved, "name": name })))
}

/// «Папки» and whoever listens hear of a copy put in «Документы», as of any file put there through the bus.
pub(crate) fn told_kept(bus: &Arc<Bus>, principal: &Principal, zone: Zone, saved: &Address) {
    let Ok(documents) = Address::parse(DOCUMENTS) else { return };
    let trail = Trail::principal(principal).from_afar(zone == Zone::Remote);
    bus.tell(trail, documents, "file.added", json!({ "file": saved.to_string() }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::providers::files::Places;
    use crate::core::identity::principal::user_principal;

    fn made() -> (Files, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        places.prepare();
        (Files::new(places, Arc::new(|_| 64)), dir)
    }

    /// A work's file, where DuoWave keeps what it took for an agent's card.
    fn work_file(files: &Files, name: &str, bytes: &[u8]) -> String {
        let work = files.places().work("17").unwrap();
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join(name), bytes).unwrap();
        format!("files/work/17/{name}")
    }

    #[test]
    fn a_cards_file_is_one_of_the_homes_folders_that_the_person_sees() {
        let (files, _dir) = made();
        std::fs::write(files.places().home.join("Documents/отчёт.pdf"), "%PDF").unwrap();
        let member = user_principal("u1", "Аня", Role::Member, None);
        let guest = user_principal("u2", "Гость", Role::Guest, None);
        let (address, real) = card_file(&files, &member, Zone::Local, "files/home/Documents/отчёт.pdf").unwrap();
        assert_eq!(address.as_str(), "files/home/Documents/отчёт.pdf");
        assert!(real.ends_with("отчёт.pdf") && real.is_absolute());
        // «Документы» are closed to a guest's role, and kept at home for whoever is outside it.
        assert!(card_file(&files, &guest, Zone::Local, "files/home/Documents/отчёт.pdf").is_err());
        assert!(card_file(&files, &member, Zone::Remote, "files/home/Documents/отчёт.pdf").is_err());
        // A work's file is the chat's: a guest of the chat and a person far away have it too.
        let films = work_file(&files, "films.pdf", b"%PDF");
        assert!(card_file(&files, &guest, Zone::Remote, &films).is_ok());
        for wrong in [
            "files/app/paint/a.png",
            "files/person/u1/дневник.txt",
            "files/home/Documents",
            "files/home/Documents/нет.pdf",
            "files/work/17/../x.pdf",
            "https://example.com/a.pdf",
        ] {
            assert!(card_file(&files, &member, Zone::Local, wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn only_what_is_read_seen_or_heard_and_does_not_run_is_opened() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, "x").unwrap();
            path
        };
        for fine in ["отчёт.pdf", "кот.JPG", "смета.xlsx", "заметки.md", "список.csv", "игроки.json", "песня.mp3"]
        {
            assert!(openable(&file(fine)), "{fine}");
        }
        for wrong in
            ["install.command", "run.sh", "page.html", "README", "script.py", "a.pdf.exe", "site.webloc", "kit.zip"]
        {
            assert!(!openable(&file(wrong)), "{wrong}");
        }
        let folder = dir.path().join("альбом.pdf");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!openable(&folder), "a folder, whatever its name");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let running = file("скрипт.pdf");
            std::fs::set_permissions(&running, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(!openable(&running), "a file that may run, whatever its name");
        }
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::ffi::OsStrExt;
            let sent = file("письмо.pdf");
            let path = std::ffi::CString::new(sent.as_os_str().as_bytes()).unwrap();
            let name = std::ffi::CString::new(OPEN_WITH).unwrap();
            let value = b"bplist00";
            // SAFETY: NUL-ended strings and a buffer of the length given, all alive through the call.
            let done =
                unsafe { libc::setxattr(path.as_ptr(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0, 0) };
            assert_eq!(done, 0);
            assert!(!openable(&sent), "a file that names its own program");
        }
    }

    #[test]
    fn a_copy_goes_into_documents_under_a_free_name() {
        let (files, _dir) = made();
        let films = work_file(&files, "фильмы.pdf", b"%PDF-1");
        let member = user_principal("u1", "Аня", Role::Member, None);
        let (saved, name) = keep_copy(&files, &member, Zone::Home, &films).unwrap();
        assert_eq!((saved.as_str(), name.as_str()), ("files/home/Documents/фильмы.pdf", "фильмы.pdf"));
        let (again, name) = keep_copy(&files, &member, Zone::Home, &films).unwrap();
        assert_eq!((again.as_str(), name.as_str()), ("files/home/Documents/фильмы (2).pdf", "фильмы (2).pdf"));
        let copy = files.places().home.join("Documents/фильмы (2).pdf");
        assert_eq!(std::fs::read(&copy).unwrap(), b"%PDF-1");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let script = work_file(&files, "скрипт.txt", b"#!/bin/sh");
            let real = files.places().work("17").unwrap().join("скрипт.txt");
            std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o755)).unwrap();
            keep_copy(&files, &member, Zone::Home, &script).unwrap();
            let mode =
                std::fs::metadata(files.places().home.join("Documents/скрипт.txt")).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0, "the copy may not run");
        }
        // «Документы» are closed to a guest's role: no copy is put there.
        let guest = user_principal("u2", "Гость", Role::Guest, None);
        assert!(keep_copy(&files, &guest, Zone::Home, &films).is_err());
        assert!(!files.places().home.join("Documents/фильмы (3).pdf").exists());
    }
}
