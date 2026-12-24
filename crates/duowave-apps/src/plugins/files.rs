//! The plugins' pictures (docs/plans/plugin-schedules.md, stage 10): a plugin with the right `files` keeps pictures it
//! downloaded (`host.files.download`), the panel shows them with its own key (`useFile`), and they go when the plugin
//! does. The gateway downloads them itself into the plugin's folder, never through the plugin's memory, and checks the
//! type by the file's first bytes, not by the link.
//!
//! Only pictures — PNG, JPEG, WebP, GIF. On a computer a picture is up to 10 MB, all of a plugin's within its
//! `budget.storageMb`. On the station room is short (`/data` some 45 MB free, measured 11.11.2026), so it has a limit
//! of its own, the owner's decision 10 (12.11.2026): a picture up to 1 MB, all the plugins' pictures together up to
//! 5 MB. A plugin with `prefer: home` keeps its pictures on the computer: its calls run there.
//!
//! **Media to its window** (docs/plans/feed.md, «Один движок показа»): the app's window plays video and sound of the
//! app's own folder — a 70 MB episode with seeking — by the one engine of the gateway (gateway/media): the panel asks
//! it for a key to the file as that app (`POST /api/v1/media/links`, `files/app/<id>/<path>`) and the window gets
//! `/media/v/<key>`, with Range, never whole into memory, nothing a browser would run.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::person::PEOPLE;

const MB: u64 = 1024 * 1024;
/// A picture at most, on a computer.
pub const FILE_MAX: u64 = 10 * MB;
/// On the station: a picture, and all the plugins' pictures together (the owner's decision 10).
pub const STATION_FILE_MAX: u64 = MB;
pub const STATION_ALL_MAX: u64 = 5 * MB;
const NAME_MAX: usize = 64;

/// A picture's type by its first bytes: its extension and media type.
pub fn picture_kind(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(("png", "image/png"))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpg", "image/jpeg"))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

fn media_type(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    }
}

/// A plugin's name for a picture, safe on any disk: lower-case Latin letters, digits, `-`, `_` and `.`, no path, with
/// the extension of its type.
pub fn picture_name(name: &str, extension: &str) -> Result<String, String> {
    let name = name.trim().to_ascii_lowercase();
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
    let stem = if stem.is_empty() { "picture" } else { stem };
    let safe = stem.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'));
    if !safe || stem.starts_with('-') || stem.len() + extension.len() + 1 > NAME_MAX {
        return Err(crate::tr!(plugins::name_name_latin, name = name, max = NAME_MAX));
    }
    Ok(format!("{stem}.{extension}"))
}

/// The folder of the plugins' pictures: DATA_DIR/plugin-files, data/plugin-files without it.
pub fn root_of(data_dir: &Option<PathBuf>) -> PathBuf {
    match data_dir {
        Some(root) => root.join("plugin-files"),
        None => PathBuf::from("data/plugin-files"),
    }
}

/// Where the plugins' pictures live, and the limits of where this gateway runs.
pub struct PluginFiles {
    root: PathBuf,
    /// This gateway runs on the station: its limits.
    on_station: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl PluginFiles {
    pub fn new(root: PathBuf, on_station: Arc<dyn Fn() -> bool + Send + Sync>) -> PluginFiles {
        PluginFiles { root, on_station }
    }

    fn folder(&self, plugin: &str) -> PathBuf {
        self.root.join(plugin)
    }

    /// A path inside an app's own folder: parts without a dot in front, none `..`. Nothing is made.
    pub fn inside(&self, plugin: &str, path: &str) -> Result<PathBuf, String> {
        let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        let plain = !parts.is_empty()
            && parts.iter().all(|part| !part.starts_with('.') && !part.contains('\\') && part.len() <= 120);
        if !plain {
            return Err(format!("«{path}»: путь внутри своей папки, например voice/01.wav"));
        }
        Ok(parts.iter().fold(self.folder(plugin), |path, part| path.join(part)))
    }

    /// A path inside an app's own folder for a file it writes; the folders on the way are made.
    pub fn place(&self, plugin: &str, path: &str) -> Result<PathBuf, String> {
        let file = self.inside(plugin, path)?;
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        Ok(file)
    }

    /// A plugin's pictures — the pictures at the top of its own folder (`files/app/<id>`, src/bus/providers/files.rs);
    /// its other files and folders are its own business: name, size, when written.
    fn files(&self, plugin: &str) -> Vec<(String, u64, i64)> {
        let Ok(entries) = std::fs::read_dir(self.folder(plugin)) else { return Vec::new() };
        let mut files: Vec<(String, u64, i64)> = entries
            .flatten()
            .filter_map(|entry| {
                let meta = entry.metadata().ok().filter(|meta| meta.is_file())?;
                let name = entry.file_name().to_string_lossy().into_owned();
                let lower = name.to_ascii_lowercase();
                if ![".png", ".jpg", ".jpeg", ".webp", ".gif"].iter().any(|extension| lower.ends_with(extension)) {
                    return None;
                }
                let written = meta
                    .modified()
                    .ok()
                    .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |at| at.as_millis() as i64);
                (!name.starts_with('.')).then_some((name, meta.len(), written))
            })
            .collect();
        files.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
        files
    }

    /// The bytes of one plugin's pictures, or of all the plugins'.
    pub fn usage(&self, plugin: Option<&str>) -> u64 {
        match plugin {
            Some(plugin) => self.files(plugin).iter().map(|(_, size, _)| size).sum(),
            None => std::fs::read_dir(&self.root)
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|entry| entry.path().is_dir())
                        .map(|entry| self.usage(Some(&entry.file_name().to_string_lossy())))
                        .sum()
                })
                .unwrap_or(0),
        }
    }

    /// A downloaded picture kept for the plugin: checked, within the limits, written whole or not at all.
    pub fn put(&self, plugin: &str, name: &str, bytes: &[u8], storage_mb: u64) -> Result<Value, String> {
        let (extension, kind) = picture_kind(bytes).ok_or_else(|| crate::tr!(plugins::this_is_not_picture))?;
        let name = picture_name(name, extension)?;
        let size = bytes.len() as u64;
        let replaced = self.files(plugin).iter().find(|(known, _, _)| *known == name).map_or(0, |(_, size, _)| *size);
        if (self.on_station)() {
            if size > STATION_FILE_MAX {
                return Err(crate::tr!(plugins::no_room_for_picture));
            }
            if self.usage(None) - replaced + size > STATION_ALL_MAX {
                return Err(crate::tr!(plugins::no_room_for_pictures));
            }
        } else if size > FILE_MAX {
            return Err(crate::tr!(plugins::picture_is_larger));
        }
        if self.usage(Some(plugin)) - replaced + size > storage_mb * MB {
            return Err(crate::tr!(plugins::app_s_room, mb = storage_mb));
        }
        let folder = self.folder(plugin);
        std::fs::create_dir_all(&folder).map_err(|error| crate::tr!(plugins::pictures_folder_error, error = error))?;
        let part = folder.join(format!(".{name}.part"));
        std::fs::write(&part, bytes).map_err(|error| crate::tr!(plugins::picture_was_not, error = error))?;
        std::fs::rename(&part, folder.join(&name))
            .map_err(|error| crate::tr!(plugins::picture_was_not, error = error))?;
        Ok(json!({ "name": name, "size": size, "type": kind }))
    }

    /// `host.files.list()`: the newest first.
    pub fn list(&self, plugin: &str) -> Vec<Value> {
        self.files(plugin)
            .into_iter()
            .map(|(name, size, written)| json!({ "name": name, "size": size, "type": media_type(&name), "written": written }))
            .collect()
    }

    /// `host.files.delete(name)`: whether there was one.
    pub fn delete(&self, plugin: &str, name: &str) -> bool {
        self.files(plugin).iter().any(|(known, _, _)| known == name)
            && std::fs::remove_file(self.folder(plugin).join(name)).is_ok()
    }

    /// A picture for the panel: its bytes and media type.
    pub fn read(&self, plugin: &str, name: &str) -> Option<(Vec<u8>, &'static str)> {
        std::fs::read(self.picture(plugin, name)?).ok().map(|bytes| (bytes, media_type(name)))
    }

    /// Where one of a plugin's pictures is: only a picture at the top of its folder, by its listed name.
    pub fn picture(&self, plugin: &str, name: &str) -> Option<PathBuf> {
        self.files(plugin).iter().any(|(known, _, _)| known == name).then(|| self.folder(plugin).join(name))
    }

    /// Where a picture of one person's is, in an app that keeps each person's own (person.rs): only at the top of
    /// `people/<person>` in its folder, by its name there. Another person's is not there for them.
    pub fn picture_of(&self, plugin: &str, person: &str, name: &str) -> Option<PathBuf> {
        let folder = self.inside(plugin, &format!("{PEOPLE}/{person}")).ok()?;
        // One plain segment each: a person or a name with a path in it is nobody's.
        let plain = |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains(['/', '\\']);
        let path = folder.join(name);
        (plain(person) && plain(name) && path.is_file()).then_some(path)
    }

    /// The plugin's pictures replaced whole by those the history kept (history/data.rs): within the station's limits,
    /// written beside the old ones first and swapped in, so a failure leaves the old ones as they were.
    pub fn replace(&self, plugin: &str, pictures: &[(String, Vec<u8>)]) -> Result<(), String> {
        let plain = |name: &str| {
            !name.is_empty() && !name.starts_with('.') && name.len() <= NAME_MAX + 5 && !name.contains(['/', '\\'])
        };
        if let Some((name, _)) = pictures.iter().find(|(name, _)| !plain(name)) {
            return Err(crate::tr!(plugins::picture_name_name, name = name));
        }
        let total: u64 = pictures.iter().map(|(_, bytes)| bytes.len() as u64).sum();
        if (self.on_station)() {
            if let Some((name, _)) = pictures.iter().find(|(_, bytes)| bytes.len() as u64 > STATION_FILE_MAX) {
                return Err(crate::tr!(plugins::picture_name_is, name = name));
            }
            let others = self.usage(None).saturating_sub(self.usage(Some(plugin)));
            if others + total > STATION_ALL_MAX {
                return Err(crate::tr!(plugins::pictures_do_not, mb = STATION_ALL_MAX / MB));
            }
        }
        let folder = self.folder(plugin);
        if !folder.starts_with(&self.root) || folder == self.root {
            return Err(crate::tr!(plugins::wrong_folder));
        }
        // The pictures only: the rest of the app's own folder — its `tmp/`, its other files — stays as it is.
        std::fs::create_dir_all(&folder).map_err(|error| crate::tr!(plugins::pictures_were_not, error = error))?;
        for (name, bytes) in pictures {
            let part = folder.join(format!(".{name}.part"));
            std::fs::write(&part, bytes)
                .and_then(|()| std::fs::rename(&part, folder.join(name)))
                .map_err(|error| crate::tr!(plugins::picture_name_was, name = name, error = error))?;
        }
        for (name, _, _) in self.files(plugin) {
            if !pictures.iter().any(|(kept, _)| *kept == name) {
                let _ = std::fs::remove_file(folder.join(&name));
            }
        }
        if std::fs::read_dir(&folder).is_ok_and(|mut entries| entries.next().is_none()) {
            let _ = std::fs::remove_dir(&folder);
        }
        Ok(())
    }

    /// The plugin went: its pictures go with it.
    pub fn forget(&self, plugin: &str) {
        let folder = self.folder(plugin);
        if folder.starts_with(&self.root) && folder != self.root {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    /// For the plugin's card: its pictures, their bytes, and the limit they count against here.
    pub fn view(&self, plugin: &str, storage_mb: u64) -> Value {
        let on_station = (self.on_station)();
        json!({
            "files": self.list(plugin),
            "bytes": self.usage(Some(plugin)),
            "limitBytes": if on_station { STATION_ALL_MAX } else { storage_mb * MB },
            "onStation": on_station,
        })
    }

    /// For «Ресурсы колонки»: every plugin's pictures together, and the station's limit.
    pub fn summary(&self) -> Value {
        let on_station = (self.on_station)();
        json!({ "bytes": self.usage(None), "limitBytes": on_station.then_some(STATION_ALL_MAX), "onStation": on_station })
    }

    /// The root, for the move (placement/transfer.rs).
    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];

    fn png(size: usize) -> Vec<u8> {
        let mut bytes = PNG.to_vec();
        bytes.resize(size, 0);
        bytes
    }

    #[test]
    fn knows_a_picture_by_its_bytes_and_keeps_names_safe() {
        assert_eq!(picture_kind(PNG), Some(("png", "image/png")));
        assert_eq!(picture_kind(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(("jpg", "image/jpeg")));
        assert_eq!(picture_kind(b"GIF89a...."), Some(("gif", "image/gif")));
        assert_eq!(picture_kind(b"RIFF\0\0\0\0WEBPVP8 "), Some(("webp", "image/webp")));
        assert_eq!(picture_kind(b"<html>"), None);
        assert_eq!(picture_name("Day.PNG", "png").unwrap(), "day.png");
        assert_eq!(picture_name("day", "jpg").unwrap(), "day.jpg", "the extension of its type");
        assert_eq!(picture_name("", "gif").unwrap(), "picture.gif");
        assert!(picture_name("../etc/passwd", "png").is_err());
        assert!(picture_name("кот", "png").is_err());
    }

    #[test]
    fn keeps_a_plugins_pictures_within_the_limits_of_where_it_runs() {
        let dir = tempfile::tempdir().unwrap();
        let station = Arc::new(AtomicBool::new(false));
        let on_station = station.clone();
        let files =
            PluginFiles::new(dir.path().join("plugin-files"), Arc::new(move || on_station.load(Ordering::Relaxed)));
        // A computer: up to 10 MB a picture, within the plugin's room.
        assert_eq!(files.put("day", "today", &png(2 * MB as usize), 4).unwrap()["name"], "today.png");
        assert!(files.put("day", "huge", &png(11 * MB as usize), 64).unwrap_err().contains("больше 10 МБ"));
        assert!(files.put("day", "more", &png(3 * MB as usize), 4).unwrap_err().contains("памяти приложения (4 МБ)"));
        // The same name replaces: its own size does not count twice.
        files.put("day", "today", &png(3 * MB as usize), 4).unwrap();
        assert_eq!(files.usage(Some("day")), 3 * MB);
        assert!(files.put("day", "text", b"<html>", 4).unwrap_err().contains("это не картинка"));
        // The station: 1 MB a picture, 5 MB for all plugins together.
        station.store(true, Ordering::Relaxed);
        assert!(files.put("cats", "big", &png(2 * MB as usize), 64).unwrap_err().contains("до 1 МБ на картинку"));
        files.put("cats", "one", &png(MB as usize), 64).unwrap();
        files.put("cats", "two", &png(MB as usize), 64).unwrap();
        assert!(
            files.put("cats", "three", &png(MB as usize), 64).unwrap_err().contains("до 5 МБ"),
            "3 + 1 + 1 + 1 > 5"
        );
        assert_eq!(files.view("cats", 64)["limitBytes"], STATION_ALL_MAX);
        // Listed newest first, read for the panel, deleted, forgotten with the plugin.
        assert_eq!(files.list("day")[0]["name"], "today.png");
        assert_eq!(files.read("day", "today.png").unwrap().1, "image/png");
        assert!(files.read("day", "../cats/one.png").is_none());
        assert!(files.delete("cats", "one.png") && !files.delete("cats", "one.png"));
        files.forget("day");
        assert_eq!(files.usage(None), MB, "only «cats» two.png is left");
    }
}
