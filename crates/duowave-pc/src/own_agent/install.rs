//! The machine's files on this Mac (docs/plans/own-agent/home-agent.md, stage 1): the release's file downloaded
//! (resumed after a break, checked by its size and sha256), then unpacked beside it: the kernel, and the disk written
//! sparse from its zstd stream, each checked against `box.json`. `ready.json` is written last: a folder without it is
//! not a machine. The machine runs on a copy of the disk (an APFS clone, instant), so a new release replaces the disk
//! without touching the agent's notes, which live in its shared home folder.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use super::release::{self, BoxFile, BOX_VERSION};
use crate::speech::asr::local::download::{self, DownloadError, Expected};

/// What `box.json` says of the machine (agent-box/build.sh).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoxInfo {
    pub version: String,
    pub arch: String,
    pub hermes: HermesInfo,
    pub kernel: PartInfo,
    pub disk: PartInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HermesInfo {
    pub image: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartInfo {
    #[serde(default)]
    pub version: String,
    pub file: String,
    pub sha256: String,
    /// The disk's size as written (`8G`); none for the kernel.
    #[serde(default)]
    pub size: String,
}

/// A machine ready to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoxFiles {
    pub dir: PathBuf,
    pub kernel: PathBuf,
    pub disk: PathBuf,
    pub info: BoxInfo,
}

/// Where the machine's file comes from.
#[derive(Debug, Clone)]
pub enum Source {
    /// The release's file for this Mac.
    Release(BoxFile),
    /// A file built here (AGENT_BOX_FILE, agent-box/build.sh): not checked against the release, said in the log.
    Local(PathBuf),
}

/// How far the preparation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Download { bytes: u64, total: u64 },
    Unpack { bytes: u64, total: u64 },
}

const READY: &str = "ready.json";
/// The most a box.json may take.
const INFO_MAX: u64 = 64 * 1024;
/// Free space the unpacked disk needs beside the download, besides its own bytes: the agent writes into it.
const SPARE: u64 = 2 * 1024 * 1024 * 1024;

/// The folder of this build's machine: `<agent dir>/box/<number>`.
pub fn box_dir(agent_dir: &Path) -> PathBuf {
    agent_dir.join("box").join(BOX_VERSION)
}

/// The machine in `dir`, when it was unpacked whole for this build's number.
pub fn ready(dir: &Path) -> Option<BoxFiles> {
    let text = std::fs::read_to_string(dir.join(READY)).ok()?;
    let info: BoxInfo = serde_json::from_str(&text).ok()?;
    if info.version != BOX_VERSION || info.arch != release::this_arch() {
        return None;
    }
    let files = BoxFiles { dir: dir.to_path_buf(), kernel: dir.join("kernel"), disk: dir.join("disk.img"), info };
    (files.kernel.is_file() && files.disk.is_file()).then_some(files)
}

/// The machine for this build: downloaded and unpacked when it is not here yet. `step` hears the progress.
pub async fn prepare(
    dir: &Path,
    source: Source,
    step: &(dyn Fn(Step) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<BoxFiles, String> {
    if let Some(files) = ready(dir) {
        match &source {
            // A file built here may be built again under the same number: the machine unpacked must be that file.
            Source::Local(path) if info_of(path).is_ok_and(|info| info != files.info) => {
                tracing::info!(target: "own_agent", "{} is another machine than the one unpacked: unpacking it", path.display());
                let _ = std::fs::remove_file(dir.join(READY));
            }
            _ => return Ok(files),
        }
    }
    std::fs::create_dir_all(dir).map_err(|error| format!("папка машины: {error}"))?;
    let (archive, downloaded) = match &source {
        Source::Local(path) => {
            tracing::warn!(target: "own_agent", "the machine comes from {} (AGENT_BOX_FILE): not the release's", path.display());
            (path.clone(), false)
        }
        Source::Release(file) => {
            // 0: the system did not say; the download then finds out for itself.
            let free = crate::voice_lab::platform::free_disk_bytes(dir);
            let need = file.size.saturating_mul(4).saturating_add(SPARE);
            if free > 0 && free < need {
                return Err(crate::tr!(
                    "На диске свободно {free} ГБ, а машине нужно около {need} ГБ.",
                    free = &gigabytes(free),
                    need = &gigabytes(need)
                ));
            }
            let target = dir.join(release::file_name(file.arch));
            let progress = |bytes: u64, total: u64| step(Step::Download { bytes, total });
            download::fetch(
                &[release::url(file)],
                &target,
                Expected { size: file.size, sha256: file.sha256 },
                &progress,
                cancel,
            )
            .await
            .map_err(|error| match error {
                DownloadError::Cancelled => crate::tr!("Остановлено."),
                other => other.to_string(),
            })?;
            (target, true)
        }
    };
    let into = dir.to_path_buf();
    let from = archive.clone();
    let stop = cancel.clone();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u64, u64)>();
    let unpacking = tokio::task::spawn_blocking(move || {
        unpack(
            &from,
            &into,
            &|bytes, total| {
                let _ = tx.send((bytes, total));
            },
            &stop,
        )
    });
    tokio::pin!(unpacking);
    let info = loop {
        tokio::select! {
            Some((bytes, total)) = rx.recv() => step(Step::Unpack { bytes, total }),
            done = &mut unpacking => break done.map_err(|error| error.to_string())??,
        }
    };
    let text = serde_json::to_string_pretty(&info).map_err(|error| error.to_string())?;
    std::fs::write(dir.join(READY), text).map_err(|error| format!("ready.json: {error}"))?;
    if downloaded {
        let _ = std::fs::remove_file(&archive);
    }
    ready(dir).ok_or_else(|| crate::tr!("Машина распаковалась не целиком."))
}

fn gigabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1024f64.powi(3)).replace('.', ",")
}

/// `8G`, `512M`, plain bytes.
fn size_of(text: &str) -> Option<u64> {
    let text = text.trim();
    let (number, unit) = match text.char_indices().find(|(_, c)| !c.is_ascii_digit()) {
        Some((at, _)) => text.split_at(at),
        None => (text, ""),
    };
    let number: u64 = number.parse().ok()?;
    let unit = match unit.trim().to_ascii_uppercase().as_str() {
        "" => 1,
        "K" => 1 << 10,
        "M" => 1 << 20,
        "G" => 1 << 30,
        _ => return None,
    };
    number.checked_mul(unit)
}

/// What is read through it is hashed on the way.
struct Hashing<R> {
    inner: R,
    hash: Sha256,
}

impl<R: Read> Read for Hashing<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.hash.update(&buf[..read]);
        Ok(read)
    }
}

fn hex_of(hash: Sha256) -> String {
    hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Fills `buf` as far as the reader goes: a short read before the end would leave holes in the zero check.
fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..])? {
            0 => break,
            read => filled += read,
        }
    }
    Ok(filled)
}

/// What a machine file says of itself: its `box.json`, which comes before the kernel and the disk
/// (agent-box/build.sh), so the rest of the file is not read. A Mac's `tar` may put `._…` entries (the files'
/// extended attributes) before each file: those are passed over.
fn info_of(archive: &Path) -> Result<BoxInfo, String> {
    let file = File::open(archive).map_err(|error| format!("{}: {error}", archive.display()))?;
    let mut entries = tar::Archive::new(file);
    for entry in entries.entries().map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.path().map_err(|error| error.to_string())?.to_string_lossy().to_string();
        match name.as_str() {
            "box.json" => {
                let mut text = String::new();
                entry.take(INFO_MAX).read_to_string(&mut text).map_err(|error| error.to_string())?;
                return serde_json::from_str(&text).map_err(|error| format!("box.json: {error}"));
            }
            name if name.starts_with("._") => {}
            _ => break,
        }
    }
    Err("box.json must come first".into())
}

/// The archive's three parts into `dir`: `box.json` first, then the kernel and the disk, each into `.part` and named
/// only after its sha256 matched. Blocks of zeros become holes: an 8 GB disk takes only what it holds.
pub fn unpack(
    archive: &Path,
    dir: &Path,
    progress: &dyn Fn(u64, u64),
    cancel: &CancellationToken,
) -> Result<BoxInfo, String> {
    let file = File::open(archive).map_err(|error| format!("{}: {error}", archive.display()))?;
    let mut entries = tar::Archive::new(file);
    let mut info: Option<BoxInfo> = None;
    let mut kernel = false;
    let mut disk = false;
    for entry in entries.entries().map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.path().map_err(|error| error.to_string())?.to_string_lossy().to_string();
        match name.as_str() {
            "box.json" => {
                let mut text = String::new();
                entry.take(INFO_MAX).read_to_string(&mut text).map_err(|error| error.to_string())?;
                let read: BoxInfo = serde_json::from_str(&text).map_err(|error| format!("box.json: {error}"))?;
                if read.version != BOX_VERSION {
                    return Err(format!("the file is machine {}, this DuoWave runs {BOX_VERSION}", read.version));
                }
                if read.arch != release::this_arch() {
                    return Err(format!("the file is for {}, this Mac is {}", read.arch, release::this_arch()));
                }
                info = Some(read);
            }
            "kernel" => {
                let expected = info.as_ref().ok_or("box.json must come first")?.kernel.sha256.clone();
                let part = dir.join("kernel.part");
                let mut reader = Hashing { inner: entry, hash: Sha256::new() };
                let mut out = File::create(&part).map_err(|error| error.to_string())?;
                std::io::copy(&mut reader, &mut out).map_err(|error| error.to_string())?;
                out.sync_all().map_err(|error| error.to_string())?;
                if hex_of(reader.hash) != expected {
                    let _ = std::fs::remove_file(&part);
                    return Err("the kernel does not match its sha256".into());
                }
                std::fs::rename(&part, dir.join("kernel")).map_err(|error| error.to_string())?;
                kernel = true;
            }
            "disk.img.zst" => {
                let about = info.as_ref().ok_or("box.json must come first")?;
                let expected = about.disk.sha256.clone();
                let total = size_of(&about.disk.size).unwrap_or(0);
                let part = dir.join("disk.img.part");
                let mut reader = Hashing { inner: entry, hash: Sha256::new() };
                let written = {
                    let mut decoder =
                        zstd::stream::read::Decoder::new(&mut reader).map_err(|error| error.to_string())?;
                    let mut out = File::create(&part).map_err(|error| error.to_string())?;
                    let mut buf = vec![0u8; 1 << 20];
                    let mut written: u64 = 0;
                    loop {
                        if cancel.is_cancelled() {
                            drop(out);
                            let _ = std::fs::remove_file(&part);
                            return Err(crate::tr!("Остановлено."));
                        }
                        let read = read_full(&mut decoder, &mut buf).map_err(|error| error.to_string())?;
                        if read == 0 {
                            break;
                        }
                        if buf[..read].iter().all(|byte| *byte == 0) {
                            out.seek(SeekFrom::Current(read as i64)).map_err(|error| error.to_string())?;
                        } else {
                            out.write_all(&buf[..read]).map_err(|error| error.to_string())?;
                        }
                        written += read as u64;
                        progress(written, total.max(written));
                    }
                    out.set_len(written).map_err(|error| error.to_string())?;
                    out.sync_all().map_err(|error| error.to_string())?;
                    written
                };
                // The rest of the entry: a hash covers the whole compressed file.
                std::io::copy(&mut reader, &mut std::io::sink()).map_err(|error| error.to_string())?;
                if hex_of(reader.hash) != expected {
                    let _ = std::fs::remove_file(&part);
                    return Err("the disk does not match its sha256".into());
                }
                if total > 0 && written != total {
                    let _ = std::fs::remove_file(&part);
                    return Err(format!("the disk has {written} bytes, box.json says {total}"));
                }
                std::fs::rename(&part, dir.join("disk.img")).map_err(|error| error.to_string())?;
                disk = true;
            }
            _ => {}
        }
    }
    let info = info.ok_or("the file has no box.json")?;
    if !kernel || !disk {
        return Err("the file has no kernel or no disk".into());
    }
    Ok(info)
}

/// The disk the machine runs on: a copy of the release's disk (an APFS clone, instant), made again when the disk
/// changed (a new release, or a file built here again). What the agent installed on it goes then; its notes stay in its
/// home folder.
pub fn root_disk(machine_dir: &Path, files: &BoxFiles) -> Result<PathBuf, String> {
    std::fs::create_dir_all(machine_dir).map_err(|error| error.to_string())?;
    let root = machine_dir.join("root.img");
    let mark = machine_dir.join("root.version");
    let made_from = std::fs::read_to_string(&mark).unwrap_or_default();
    let disk = format!("{} {}", files.info.version, files.info.disk.sha256);
    if root.is_file() && made_from.trim() == disk {
        return Ok(root);
    }
    let _ = std::fs::remove_file(&root);
    // std::fs::copy clones on APFS (fclonefileat), so the 8 GB disk costs nothing until the machine writes.
    std::fs::copy(&files.disk, &root).map_err(|error| format!("the machine's disk: {error}"))?;
    std::fs::write(&mark, &disk).map_err(|error| error.to_string())?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(bytes: &[u8]) -> String {
        let mut hash = Sha256::new();
        hash.update(bytes);
        hex_of(hash)
    }

    /// A small machine file as agent-box/build.sh packs one: a kernel, and a disk of zeros with data in the middle.
    fn archive(dir: &Path, kernel: &[u8], disk: &[u8], tamper: bool) -> PathBuf {
        let zst = zstd::stream::encode_all(disk, 3).unwrap();
        let info = BoxInfo {
            version: BOX_VERSION.into(),
            arch: release::this_arch().into(),
            hermes: HermesInfo { image: "nousresearch/hermes-agent@sha256:00".into(), version: "0.23.5".into() },
            kernel: PartInfo {
                version: "6.18.65".into(),
                file: "kernel".into(),
                sha256: sha(kernel),
                size: String::new(),
            },
            disk: PartInfo {
                version: String::new(),
                file: "disk.img.zst".into(),
                sha256: if tamper { sha(b"another") } else { sha(&zst) },
                size: format!("{}", disk.len()),
            },
        };
        let path = dir.join("box.tar");
        let mut builder = tar::Builder::new(File::create(&path).unwrap());
        for (name, bytes) in
            [("box.json", serde_json::to_vec(&info).unwrap()), ("kernel", kernel.to_vec()), ("disk.img.zst", zst)]
        {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, name, bytes.as_slice()).unwrap();
        }
        builder.finish().unwrap();
        path
    }

    fn disk_bytes() -> Vec<u8> {
        let mut disk = vec![0u8; 5 << 20];
        disk[(2 << 20) + 17..(2 << 20) + 29].copy_from_slice(b"ext4 inside!");
        disk
    }

    #[test]
    fn unpacks_the_kernel_and_a_sparse_disk_and_checks_both() {
        let dir = tempfile::tempdir().unwrap();
        let disk = disk_bytes();
        let path = archive(dir.path(), b"Image", &disk, false);
        let into = dir.path().join("box");
        std::fs::create_dir_all(&into).unwrap();
        let seen = std::sync::Mutex::new(Vec::new());
        let info =
            unpack(&path, &into, &|bytes, total| seen.lock().unwrap().push((bytes, total)), &CancellationToken::new())
                .unwrap();
        assert_eq!(info.version, BOX_VERSION);
        assert_eq!(std::fs::read(into.join("kernel")).unwrap(), b"Image");
        assert_eq!(std::fs::read(into.join("disk.img")).unwrap(), disk, "the same bytes, holes read as zeros");
        assert_eq!(seen.lock().unwrap().last().copied(), Some((disk.len() as u64, disk.len() as u64)));
        assert!(!into.join("disk.img.part").exists());
    }

    #[test]
    fn a_disk_that_does_not_match_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = archive(dir.path(), b"Image", &disk_bytes(), true);
        let into = dir.path().join("box");
        std::fs::create_dir_all(&into).unwrap();
        let error = unpack(&path, &into, &|_, _| {}, &CancellationToken::new()).unwrap_err();
        assert!(error.contains("sha256"), "{error}");
        assert!(!into.join("disk.img").exists() && !into.join("disk.img.part").exists());
    }

    #[tokio::test]
    async fn a_local_file_becomes_a_ready_machine_and_its_root_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = archive(dir.path(), b"Image", &disk_bytes(), false);
        let boxes = box_dir(&dir.path().join("agent"));
        let files = prepare(&boxes, Source::Local(path.clone()), &|_| {}, &CancellationToken::new()).await.unwrap();
        assert_eq!(ready(&boxes), Some(files.clone()));
        assert!(path.exists(), "a local file stays where it was");
        let again = prepare(&boxes, Source::Local(dir.path().join("gone.tar")), &|_| {}, &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(again, files, "a ready machine is not unpacked again");
        let machine = dir.path().join("agent").join("machine");
        let root = root_disk(&machine, &files).unwrap();
        assert_eq!(std::fs::read(&root).unwrap(), std::fs::read(&files.disk).unwrap());
        std::fs::write(&root, b"the agent wrote here").unwrap();
        assert_eq!(root_disk(&machine, &files).unwrap(), root);
        assert_eq!(std::fs::read(&root).unwrap(), b"the agent wrote here", "kept while the release is the same");

        // Built again under the same number with another disk: unpacked again, and the machine's disk made from it.
        let mut other = disk_bytes();
        other[3 << 20] = 7;
        let rebuilt = dir.path().join("rebuilt");
        std::fs::create_dir_all(&rebuilt).unwrap();
        let rebuilt = archive(&rebuilt, b"Image", &other, false);
        let fresh = prepare(&boxes, Source::Local(rebuilt), &|_| {}, &CancellationToken::new()).await.unwrap();
        assert_eq!(fresh.info.version, files.info.version);
        assert_ne!(fresh.info.disk.sha256, files.info.disk.sha256);
        assert_eq!(std::fs::read(&fresh.disk).unwrap(), other);
        assert_eq!(std::fs::read(root_disk(&machine, &fresh).unwrap()).unwrap(), other, "the machine's disk follows");
    }

    #[test]
    fn a_macs_tar_with_its_attribute_entries_still_reads() {
        let dir = tempfile::tempdir().unwrap();
        let path = archive(dir.path(), b"Image", &disk_bytes(), false);
        // The same entries as a Mac's tar writes them: an `._…` file before each.
        let mac = dir.path().join("mac.tar");
        let mut builder = tar::Builder::new(File::create(&mac).unwrap());
        let mut source = tar::Archive::new(File::open(&path).unwrap());
        for entry in source.entries().unwrap() {
            let mut entry = entry.unwrap();
            let name = entry.path().unwrap().to_string_lossy().to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            for (name, bytes) in [(format!("._{name}"), b"Mac OS X attributes".to_vec()), (name, bytes)] {
                let mut header = tar::Header::new_gnu();
                header.set_size(bytes.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder.append_data(&mut header, name, bytes.as_slice()).unwrap();
            }
        }
        builder.into_inner().unwrap();
        let info = info_of(&path).unwrap();
        assert_eq!(info_of(&mac).unwrap(), info);
        let into = dir.path().join("box");
        std::fs::create_dir_all(&into).unwrap();
        assert_eq!(unpack(&mac, &into, &|_, _| {}, &CancellationToken::new()).unwrap(), info);
    }

    #[test]
    fn reads_the_disk_size() {
        assert_eq!(size_of("8G"), Some(8 << 30));
        assert_eq!(size_of("512M"), Some(512 << 20));
        assert_eq!(size_of("1000"), Some(1000));
        assert_eq!(size_of("8T"), None);
    }
}
