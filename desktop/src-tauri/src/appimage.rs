//! The working folder inside an AppImage (Linux).
//!
//! Tauri's AppImage carries WebKitGTK's helper programs (WebKitNetworkProcess, WebKitWebProcess, the injected bundle)
//! and rewrites the library's path to them, /usr/lib/<triple>/webkit2gtk-4.1, into a relative one,
//! ././/lib/<triple>/webkit2gtk-4.1 (tauri-apps/tauri#2940): the image's AppRun starts the app in $APPDIR/usr, and from
//! there the path leads to the copies inside. WebKit follows it from whatever the working folder is when it starts a
//! helper — at the first window and at every one after. The engine finds the app's resources (clone-server/,
//! tts-server/, assets/) in its working folder (main.rs, enter_working_folder), and from the resources' own folder the
//! relative path led nowhere: the app stopped at its first window with «Unable to spawn a new child process …
//! WebKitNetworkProcess» (a tester on Arch, 16.12.2026; any distribution alike).
//!
//! So inside an AppImage the working folder is one of links, made at each start in the app's cache: the entries of
//! $APPDIR/usr (lib/, share/, bin/) for WebKit, the resources' entries for the engine. The image is mounted at another
//! place each run, so last run's links are replaced; anything else in the folder stays.

use std::path::{Path, PathBuf};

/// The folder's name in the app's cache.
pub const FOLDER: &str = "appimage-cwd";

/// $APPDIR/usr when the app runs from an AppImage whose folder holds these resources; None elsewhere (a deb, an rpm,
/// a working copy), where the resources are the working folder as they are. Tauri gives the resources' folder
/// canonicalized (usr/bin/../lib/<name>) or under APPDIR as it is set: either counts.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn usr(resources: &Path) -> Option<PathBuf> {
    let given = PathBuf::from(std::env::var_os("APPDIR")?);
    let appdir = std::fs::canonicalize(&given).ok()?;
    (resources.starts_with(&given) || resources.starts_with(&appdir)).then(|| appdir.join("usr"))
}

/// The links in `folder`: every entry of `usr`, then every entry of `resources` whose name is still free — WebKit's
/// lib/ wins, without it no window opens (no resource has such a name).
pub fn links(usr: &Path, resources: &Path, folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_symlink() {
            std::fs::remove_file(entry.path())?;
        }
    }
    for source in [usr, resources] {
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            let link = folder.join(entry.file_name());
            if std::fs::symlink_metadata(&link).is_err() {
                std::os::unix::fs::symlink(entry.path(), &link)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image's usr/ as Tauri's bundler lays it out: WebKit's helper under lib/<triple>, the resources under
    /// lib/DuoWave.
    fn image(root: &Path) -> (PathBuf, PathBuf) {
        let usr = root.join("mount").join("usr");
        let helpers = usr.join("lib").join("x86_64-linux-gnu").join("webkit2gtk-4.1");
        std::fs::create_dir_all(&helpers).unwrap();
        std::fs::write(helpers.join("WebKitNetworkProcess"), "").unwrap();
        std::fs::create_dir_all(usr.join("share")).unwrap();
        let resources = usr.join("lib").join("DuoWave");
        std::fs::create_dir_all(resources.join("clone-server")).unwrap();
        std::fs::write(resources.join("clone-server").join("server.py"), "").unwrap();
        (usr, resources)
    }

    #[test]
    fn webkit_and_the_engine_both_find_theirs() {
        let root = tempfile::tempdir().unwrap();
        let (usr, resources) = image(root.path());
        let folder = root.path().join("cache").join(FOLDER);
        links(&usr, &resources, &folder).unwrap();
        // WebKit's own path, as the bundler rewrote it, from the folder.
        assert!(folder
            .join("././/lib/x86_64-linux-gnu/webkit2gtk-4.1/WebKitNetworkProcess")
            .is_file());
        assert!(folder.join("share").is_dir());
        // The engine's, as it asks for its files.
        assert!(folder.join("clone-server").join("server.py").is_file());
    }

    #[test]
    fn last_runs_links_give_way_and_the_rest_stays() {
        let root = tempfile::tempdir().unwrap();
        let (usr, resources) = image(root.path());
        let folder = root.path().join("cache").join(FOLDER);
        std::fs::create_dir_all(&folder).unwrap();
        // Last run's image, mounted elsewhere and gone.
        std::os::unix::fs::symlink(root.path().join("gone").join("usr").join("lib"), folder.join("lib")).unwrap();
        std::os::unix::fs::symlink(root.path().join("gone").join("bin"), folder.join("bin")).unwrap();
        std::fs::write(folder.join("note.txt"), "kept").unwrap();
        links(&usr, &resources, &folder).unwrap();
        assert_eq!(std::fs::read_link(folder.join("lib")).unwrap(), usr.join("lib"));
        assert!(std::fs::symlink_metadata(folder.join("bin")).is_err());
        assert_eq!(std::fs::read_to_string(folder.join("note.txt")).unwrap(), "kept");
    }

    #[test]
    fn webkit_keeps_lib_when_a_resource_has_the_name() {
        let root = tempfile::tempdir().unwrap();
        let (usr, resources) = image(root.path());
        std::fs::create_dir_all(resources.join("lib")).unwrap();
        let folder = root.path().join("cache").join(FOLDER);
        links(&usr, &resources, &folder).unwrap();
        assert_eq!(std::fs::read_link(folder.join("lib")).unwrap(), usr.join("lib"));
    }
}
