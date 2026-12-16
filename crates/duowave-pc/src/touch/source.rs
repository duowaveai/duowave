//! Dexter's sources (docs/plans/touch.md, «Установка»): the server and the MCP «Управление экраном» runs, from Steelman
//! Labs' repository at a pinned commit (tag v0.1.2, Apache-2.0). They come as GitHub's archive of that commit, and the
//! unpacked files are checked by their tree hash: GitHub does not promise the archive's bytes, so the bytes are not
//! pinned, the files are.
//!
//! The tree hash is SHA-256 over the lines `<sha256 of the file>  <path>\n` of every file, sorted by path, the same as
//! `find . -type f | sed 's|^\./||' | LC_ALL=C sort | tr '\n' '\0' | xargs -0 shasum -a 256 | shasum -a 256` in the
//! unpacked folder. Only regular files and folders are unpacked: a link, a device or a path that leaves the folder is
//! refused, and the whole archive with it.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

/// The commit the sources are taken from: tag v0.1.2 of github.com/Steelman-Labs/dexter (15.12.2026; v0.1.0, the
/// first pin, was 92e4d53e). The server is `src/server`, the MCP the workspace's package `dexter-mcp`. A new pin is
/// checked against mcp_launcher.py too: `MacAdapter(hidden_app_pid=None)` in dexter_adapter_mac/adapter.py and the
/// words of `find_application` in capture.py («so its windows cannot be hidden», session.rs `NOT_HIDDEN`).
pub const COMMIT: &str = "ea80ceb79aeb5815b3e1f7d556d64b18dbd65609";
/// The tree hash of that commit's files.
pub const TREE_SHA256: &str = "9d4a3ce76b6166ecb32da641426ddbac4505fad61dac0c3a3807e3e2f5ab9e94";
/// The archive is about 0.6 MB packed and 2.5 MB unpacked: anything far bigger is not it.
const ARCHIVE_MAX: u64 = 32 * 1024 * 1024;
const UNPACKED_MAX: u64 = 64 * 1024 * 1024;

/// Where the archive of the commit is fetched from.
pub fn url() -> String {
    format!("https://github.com/Steelman-Labs/dexter/archive/{COMMIT}.tar.gz")
}

/// The folder of the commit's sources inside «Управление экраном»'s folder.
pub fn dir(touch_dir: &Path) -> PathBuf {
    touch_dir.join("source").join(&COMMIT[..12])
}

/// Whether the sources are in place and are the pinned ones.
pub fn present(touch_dir: &Path) -> bool {
    tree_hash(&dir(touch_dir)).is_ok_and(|hash| hash == TREE_SHA256)
}

/// The tree hash of a folder (see the module's note).
pub fn tree_hash(root: &Path) -> std::io::Result<String> {
    let mut files = Vec::new();
    collect(root, root, &mut files)?;
    files.sort();
    let mut whole = Sha256::new();
    for path in files {
        let mut file = std::fs::File::open(root.join(&path))?;
        let mut hash = Sha256::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let read = std::io::Read::read(&mut file, &mut chunk)?;
            if read == 0 {
                break;
            }
            hash.update(&chunk[..read]);
        }
        whole.update(format!("{}  {path}\n", hex::encode(hash.finalize())));
    }
    Ok(hex::encode(whole.finalize()))
}

/// Every regular file under `dir`, as a path from `root` with `/` between its parts.
fn collect(root: &Path, dir: &Path, files: &mut Vec<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            collect(root, &path, files)?;
        } else if kind.is_file() {
            let relative = path.strip_prefix(root).map_err(std::io::Error::other)?;
            let parts: Vec<String> =
                relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
            files.push(parts.join("/"));
        } else {
            return Err(std::io::Error::other(format!("not a file or a folder: {}", path.display())));
        }
    }
    Ok(())
}

/// Fetches the archive, unpacks it beside the sources' folder, checks its tree hash and puts it in place. Nothing is
/// done when the right sources are there already.
pub async fn fetch(http: &reqwest::Client, touch_dir: &Path, cancel: &CancellationToken) -> Result<(), String> {
    if present(touch_dir) {
        return Ok(());
    }
    let address = url();
    let packed = tokio::select! {
        packed = download(http, &address) => packed?,
        _ = cancel.cancelled() => return Err(crate::tr!("остановлено")),
    };
    let target = dir(touch_dir);
    let parent = target.parent().ok_or_else(|| "no folder for the sources".to_string())?.to_path_buf();
    let fresh = parent.join(format!(".unpacking-{}", std::process::id()));
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        std::fs::create_dir_all(&parent).map_err(|error| error.to_string())?;
        let _ = std::fs::remove_dir_all(&fresh);
        let checked = unpack(&packed, &fresh).and_then(|()| {
            let hash = tree_hash(&fresh).map_err(|error| error.to_string())?;
            if hash == TREE_SHA256 {
                Ok(())
            } else {
                Err(crate::tr!("Исходники Dexter не совпали с закреплёнными: архив изменился."))
            }
        });
        if let Err(why) = checked {
            let _ = std::fs::remove_dir_all(&fresh);
            return Err(why);
        }
        let _ = std::fs::remove_dir_all(&target);
        std::fs::rename(&fresh, &target).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The archive's bytes: at most [`ARCHIVE_MAX`].
async fn download(http: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let failed = |error: &dyn std::fmt::Display| crate::tr!("Исходники Dexter не скачались: {error}", error = error);
    let mut response = http.get(url).send().await.map_err(|error| failed(&error))?;
    if !response.status().is_success() {
        return Err(failed(&response.status()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| failed(&error))? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > ARCHIVE_MAX {
            return Err(failed(&"the archive is too big"));
        }
    }
    Ok(bytes)
}

/// Unpacks a `.tar.gz` into `into`, its first folder left out (GitHub's `dexter-<commit>/`). Only regular files and
/// folders; anything else, or a path that would leave `into`, refuses the whole archive.
pub fn unpack(packed: &[u8], into: &Path) -> Result<(), String> {
    let refused = |why: String| crate::tr!("Архив Dexter не годится: {why}", why = why);
    std::fs::create_dir_all(into).map_err(|error| error.to_string())?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(packed));
    let mut written = 0u64;
    for entry in archive.entries().map_err(|error| refused(error.to_string()))? {
        let mut entry = entry.map_err(|error| refused(error.to_string()))?;
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions() || kind.is_pax_local_extensions() {
            continue;
        }
        let path = entry.path().map_err(|error| refused(error.to_string()))?.into_owned();
        let Some(inside) = inside_path(&path) else {
            return Err(refused(format!("{} leaves the folder", path.display())));
        };
        let Some(inside) = inside else { continue };
        let place = into.join(&inside);
        if kind.is_dir() {
            std::fs::create_dir_all(&place).map_err(|error| error.to_string())?;
        } else if kind.is_file() {
            written += entry.header().size().map_err(|error| refused(error.to_string()))?;
            if written > UNPACKED_MAX {
                return Err(refused("too big".into()));
            }
            if let Some(parent) = place.parent() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|error| refused(error.to_string()))?;
            std::fs::write(&place, bytes).map_err(|error| error.to_string())?;
        } else {
            return Err(refused(format!("{} is not a file or a folder", path.display())));
        }
    }
    Ok(())
}

/// A path of the archive inside the unpacked folder: its first part left out. None — it leaves the folder;
/// Some(None) — the first folder itself.
fn inside_path(path: &Path) -> Option<Option<PathBuf>> {
    let mut parts = path.components();
    match parts.next() {
        Some(Component::Normal(_)) => {}
        _ => return None,
    }
    let mut inside = PathBuf::new();
    for part in parts {
        match part {
            Component::Normal(name) => inside.push(name),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some((!inside.as_os_str().is_empty()).then_some(inside))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(entries: &[(&str, tar::EntryType, &[u8])]) -> Vec<u8> {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (path, kind, bytes) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(*kind);
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            if *kind == tar::EntryType::Symlink {
                header.set_link_name("/etc/passwd").unwrap();
            }
            // Written by hand, so a test can name a path the builder would refuse.
            let name = path.as_bytes();
            header.as_old_mut().name[..name.len()].copy_from_slice(name);
            header.set_cksum();
            builder.append(&header, *bytes).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn the_tree_hash_is_shasums_of_the_sorted_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("b")).unwrap();
        std::fs::write(dir.path().join("b/x.txt"), "x\n").unwrap();
        std::fs::write(dir.path().join("a.txt"), "a\n").unwrap();
        // `printf 'a\n' > a.txt; mkdir b; printf 'x\n' > b/x.txt;` then the command in the module's note.
        let lines = format!(
            "{}  a.txt\n{}  b/x.txt\n",
            hex::encode(Sha256::digest(b"a\n")),
            hex::encode(Sha256::digest(b"x\n"))
        );
        assert_eq!(tree_hash(dir.path()).unwrap(), hex::encode(Sha256::digest(lines.as_bytes())));
    }

    #[test]
    fn the_archive_is_unpacked_without_its_first_folder() {
        let dir = tempfile::tempdir().unwrap();
        let packed = archive(&[
            ("dexter-abc/", tar::EntryType::Directory, b""),
            ("dexter-abc/mcp/pyproject.toml", tar::EntryType::Regular, b"[project]\n"),
            ("dexter-abc/LICENSE", tar::EntryType::Regular, b"Apache\n"),
        ]);
        unpack(&packed, dir.path()).unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join("mcp/pyproject.toml")).unwrap(), "[project]\n");
        assert_eq!(std::fs::read_to_string(dir.path().join("LICENSE")).unwrap(), "Apache\n");
    }

    #[test]
    fn a_link_or_a_path_out_of_the_folder_refuses_the_archive() {
        let dir = tempfile::tempdir().unwrap();
        let linked = archive(&[("dexter-abc/evil", tar::EntryType::Symlink, b"")]);
        assert!(unpack(&linked, &dir.path().join("one")).is_err());
        let escaping = archive(&[("dexter-abc/../../evil", tar::EntryType::Regular, b"x")]);
        assert!(unpack(&escaping, &dir.path().join("two")).is_err());
        assert!(!dir.path().join("evil").exists());
    }

    #[test]
    fn the_pins_are_a_full_commit_and_a_sha256() {
        assert_eq!(COMMIT.len(), 40);
        assert_eq!(TREE_SHA256.len(), 64);
        assert!(url().ends_with(&format!("{COMMIT}.tar.gz")));
        assert!(dir(Path::new("/t")).ends_with("source/ea80ceb79aeb"));
    }
}
