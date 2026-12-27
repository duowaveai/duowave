//! A file's bytes in a second place. Where the disk can (APFS, Btrfs, XFS) it is a clone: it takes no room and no time,
//! whatever the size, and the two go apart with the first change. Elsewhere it is a copy.

use std::fs::Metadata;
use std::io::{Error, ErrorKind, Read, Result};
use std::path::Path;
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

use crate::utils::ids::random_hex;

/// Whether the disk shares the bytes of these two places: tried with the file itself. `to` must not be there yet. An
/// error of any other sort is the file's own.
pub fn clone(from: &Path, to: &Path) -> Result<bool> {
    match cloned(from, to) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Err(error),
        Err(_) => {
            let _ = std::fs::remove_file(to);
            Ok(false)
        }
    }
}

#[cfg(target_os = "macos")]
fn cloned(from: &Path, to: &Path) -> Result<()> {
    let (from, to) = (c_path(from)?, c_path(to)?);
    // SAFETY: two NUL-terminated paths that live through the call.
    match unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) } {
        0 => Ok(()),
        _ => Err(Error::last_os_error()),
    }
}

/// FICLONE copies nothing or refuses.
#[cfg(target_os = "linux")]
fn cloned(from: &Path, to: &Path) -> Result<()> {
    use std::os::fd::AsRawFd;
    let from = std::fs::File::open(from)?;
    let to = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    // SAFETY: two open files of ours.
    match unsafe { libc::ioctl(to.as_raw_fd(), libc::FICLONE as _, from.as_raw_fd()) } {
        0 => Ok(()),
        _ => Err(Error::last_os_error()),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn cloned(_from: &Path, _to: &Path) -> Result<()> {
    Err(Error::from(ErrorKind::Unsupported))
}

#[cfg(target_os = "macos")]
fn c_path(path: &Path) -> Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| Error::from(ErrorKind::InvalidInput))
}

/// A clone, else a copy.
pub fn copy(from: &Path, to: &Path) -> Result<()> {
    if !clone(from, to)? {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// The file at `to` becomes what `from` holds, by one rename: nobody ever sees half of it, and there is no moment
/// without a file. What the old one had for its folder stays on it: its rights and its tags.
pub fn put_over(from: &Path, to: &Path) -> Result<()> {
    let new = to.with_file_name(format!(".duowave-{}", random_hex(4)));
    let written = copy(from, &new).and_then(|()| {
        // A kept copy may be read-only, as the file it was taken of.
        if to.exists() {
            like(to, &new);
        }
        let file = std::fs::File::open(&new)?;
        let _ = file.sync_all();
        drop(file);
        std::fs::rename(&new, to)
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    written
}

/// The rights and the tags of one file on another. What cannot be carried over is left: the content matters more.
fn like(old: &Path, new: &Path) {
    #[cfg(target_os = "macos")]
    if let (Ok(old), Ok(new)) = (c_path(old), c_path(new)) {
        let what = libc::COPYFILE_ACL | libc::COPYFILE_XATTR;
        // SAFETY: two NUL-terminated paths; no state is asked for.
        unsafe { libc::copyfile(old.as_ptr(), new.as_ptr(), std::ptr::null_mut(), what) };
    }
    if let Ok(meta) = std::fs::metadata(old) {
        let _ = std::fs::set_permissions(new, meta.permissions());
    }
}

/// When a file was last written, in nanoseconds.
pub fn written(meta: &Metadata) -> u128 {
    let at = meta.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    at.map(|at| at.as_nanos()).unwrap_or_default()
}

/// The disk's own number of a file, with the time it was made: a number alone may be given to another file once the
/// first is gone. None where the system does not tell.
#[cfg(unix)]
pub fn disk_number(meta: &Metadata) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let made = meta.created().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("{}:{}:{}", meta.dev(), meta.ino(), made.as_millis()))
}

#[cfg(not(unix))]
pub fn disk_number(_meta: &Metadata) -> Option<String> {
    None
}

/// Several files as one stamp: the sizes and the times of all of them, and their names; a file alone is the same under
/// any name. None when one is not there.
pub fn stamp_of(files: &[(std::path::PathBuf, String)]) -> Option<(String, u64)> {
    let mut bytes = 0;
    let mut each = Vec::new();
    for (file, name) in files {
        let meta = std::fs::metadata(file).ok()?;
        bytes += meta.len();
        let name = if files.len() == 1 { "" } else { name };
        each.push(format!("{name}:{}:{}", meta.len(), written(&meta)));
    }
    each.sort();
    let hash = Sha256::digest(each.join("\n").as_bytes());
    Some((format!("{}:{bytes}:{}", files.len(), hex::encode(&hash[..8])), bytes))
}

/// Whether two files hold the same, read piece by piece: a film is never held whole.
pub fn same_bytes(one: &Path, two: &Path) -> bool {
    let size = |file: &Path| std::fs::metadata(file).ok().map(|meta| meta.len());
    if size(one).is_none() || size(one) != size(two) {
        return false;
    }
    let (Ok(mut one), Ok(mut two)) = (std::fs::File::open(one), std::fs::File::open(two)) else { return false };
    let (mut first, mut second) = (vec![0; 256 * 1024], vec![0; 256 * 1024]);
    loop {
        let (Ok(read), Ok(also)) = (filled(&mut one, &mut first), filled(&mut two, &mut second)) else { return false };
        if read != also || first[..read] != second[..also] {
            return false;
        }
        if read == 0 {
            return true;
        }
    }
}

fn filled(file: &mut std::fs::File, into: &mut [u8]) -> Result<usize> {
    let mut at = 0;
    while at < into.len() {
        match file.read(&mut into[at..]) {
            Ok(0) => break,
            Ok(read) => at += read,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(at)
}
