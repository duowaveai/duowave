//! An update's archive on its way to the station (docs/plans/station-update-low-memory.md, part 2): written to a file in
//! /tmp as it arrives, and read back through a memory map. The file is memory all the same (/tmp is a tmpfs there), but
//! there is one copy of it, and it outlives the gateway that received it: the small process that puts the version in
//! (`updates::take`) finds it once the heavy one has ended.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::StationHooks;

/// Received in this folder of the station's memory; its order and the word on an update not taken are here too.
pub const DIR: &str = "/tmp/duowave-updates";
/// The largest archive a computer may send.
pub const LARGEST: u64 = 48 * 1024 * 1024;
/// What stays free beside an archive while it is received, KB.
pub const SPARE_KB: u64 = 10 * 1024;

/// An archive received: its file goes with it, unless it was handed on (`hand_on`).
pub struct Incoming {
    path: PathBuf,
    file: std::fs::File,
    size: u64,
    limit: u64,
    /// The station's apps switched off for this update: they start again when it does not go on.
    pub apps: Option<PausedApps>,
}

impl Incoming {
    /// An empty one in `dir`, which is made when it is not there.
    pub fn new(dir: &Path, limit: u64) -> Result<Incoming, String> {
        let on_disk = |error: std::io::Error| format!("{}: {error}", dir.display());
        std::fs::create_dir_all(dir).map_err(on_disk)?;
        // Two computers may send at once: each into a file of its own.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = dir.join(format!("archive-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let file =
            std::fs::File::options().read(true).write(true).create(true).truncate(true).open(&path).map_err(on_disk)?;
        Ok(Incoming { path, file, size: 0, limit, apps: None })
    }

    pub fn write(&mut self, chunk: &[u8]) -> Result<(), String> {
        self.size += chunk.len() as u64;
        if self.size > self.limit {
            return Err("download: the file is too large for an update".into());
        }
        self.file.write_all(chunk).map_err(|error| format!("{}: {error}", self.path.display()))
    }

    /// An archive that is in memory already.
    #[cfg(any(test, feature = "testing"))]
    pub fn of(dir: &Path, bytes: &[u8]) -> Incoming {
        let mut incoming = Incoming::new(dir, u64::MAX).unwrap();
        incoming.write(bytes).unwrap();
        incoming
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The archive as bytes.
    pub fn map(&self) -> Result<Mapped, String> {
        Mapped::of(&self.file).map_err(|error| format!("{}: {error}", self.path.display()))
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        // Only an empty folder goes.
        let _ = self.path.parent().map(std::fs::remove_dir);
    }
}

/// The station's apps switched off: they start again when this goes.
pub struct PausedApps {
    pub hooks: Arc<dyn StationHooks>,
    /// The memory they gave back, KB.
    pub freed_kb: u64,
}

impl Drop for PausedApps {
    fn drop(&mut self) {
        self.hooks.resume_apps();
    }
}

/// A file read as bytes without a copy of it on the heap.
pub struct Mapped {
    #[cfg(unix)]
    at: *mut libc::c_void,
    #[cfg(unix)]
    size: usize,
    #[cfg(not(unix))]
    bytes: Vec<u8>,
}

// SAFETY: the map is read-only and private to this value.
#[cfg(unix)]
unsafe impl Send for Mapped {}
#[cfg(unix)]
unsafe impl Sync for Mapped {}

impl Mapped {
    pub fn open(path: &Path) -> std::io::Result<Mapped> {
        Mapped::of(&std::fs::File::open(path)?)
    }

    #[cfg(unix)]
    pub fn of(file: &std::fs::File) -> std::io::Result<Mapped> {
        use std::os::fd::AsRawFd as _;
        let size = file.metadata()?.len() as usize;
        if size == 0 {
            // An empty map is refused by the system.
            return Ok(Mapped { at: std::ptr::null_mut(), size });
        }
        // SAFETY: a new read-only map of a file of `size` bytes. Only this gateway writes the file, before the map is made.
        let at =
            unsafe { libc::mmap(std::ptr::null_mut(), size, libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0) };
        if at == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Mapped { at, size })
    }

    #[cfg(not(unix))]
    pub fn of(file: &std::fs::File) -> std::io::Result<Mapped> {
        use std::io::{Read as _, Seek as _};
        let mut file = file;
        let mut bytes = Vec::new();
        file.rewind()?;
        file.read_to_end(&mut bytes)?;
        Ok(Mapped { bytes })
    }
}

impl std::ops::Deref for Mapped {
    type Target = [u8];

    #[cfg(unix)]
    fn deref(&self) -> &[u8] {
        if self.size == 0 {
            return &[];
        }
        // SAFETY: `at` is a live map of `size` bytes until this value goes.
        unsafe { std::slice::from_raw_parts(self.at.cast::<u8>(), self.size) }
    }

    #[cfg(not(unix))]
    fn deref(&self) -> &[u8] {
        &self.bytes
    }
}

#[cfg(unix)]
impl Drop for Mapped {
    fn drop(&mut self) {
        if self.size > 0 {
            // SAFETY: the map made in `of`, given back once.
            unsafe { libc::munmap(self.at, self.size) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_is_read_as_it_was_written_and_goes_with_its_folder() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("updates");
        let mut incoming = Incoming::new(&dir, 10).unwrap();
        assert_eq!(&incoming.map().unwrap()[..], b"");
        incoming.write(b"first ").unwrap();
        incoming.write(b"two").unwrap();
        assert_eq!(&incoming.map().unwrap()[..], b"first two");
        assert_eq!(&Mapped::open(incoming.path()).unwrap()[..], b"first two");
        assert!(incoming.write(b"xx").is_err(), "more than the limit");
        drop(incoming);
        assert!(!dir.exists());
    }
}
