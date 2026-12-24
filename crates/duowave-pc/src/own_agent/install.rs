//! The machine's files on this computer (docs/plans/own-agent/home-agent.md, stage 1): the release's file downloaded
//! (resumed after a break, checked by its size and sha256), then unpacked beside it: the kernel, and the disk written
//! sparse from its zstd stream, each checked against `box.json`. `ready.json` is written last: a folder without it is
//! not a machine. The machine runs on a disk of its own, so a new release replaces the disk without touching the
//! agent's notes, which live in its shared home folder. That disk is a clone where the file system has clones (APFS,
//! Btrfs, XFS: instant, and no bytes twice). Elsewhere the unpacked disk itself becomes the machine's.
//!
//! A box comes in one of two forms (release.rs, `Form`): that kernel with a disk, or a container image, for a machine
//! another system keeps. The image goes into that system's own store and its file goes then (`image_taken`).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use super::boxes::BoxKind;
use super::release::{self, BoxFile, Form};
use crate::speech::asr::local::download::{self, DownloadError, Expected};

/// What `box.json` says of the machine (agent-box/build.sh). Hermes's first box said only `hermes`; every box since
/// says `box` and `agent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoxInfo {
    #[serde(rename = "box", default = "hermes_box")]
    pub kind: String,
    pub version: String,
    pub arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hermes: Option<HermesInfo>,
    /// A machine of our own: its kernel and its disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel: Option<PartInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<PartInfo>,
    /// Or the box as a container image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<PartInfo>,
}

fn hermes_box() -> String {
    super::boxes::HERMES.id.to_string()
}

impl BoxInfo {
    /// The agent's version inside.
    pub fn agent_version(&self) -> Option<&str> {
        match (&self.agent, &self.hermes) {
            (Some(agent), _) => Some(&agent.version),
            (None, Some(hermes)) => Some(&hermes.version),
            (None, None) => None,
        }
    }

    pub fn form(&self) -> Form {
        if self.image.is_some() {
            Form::Image
        } else {
            Form::Disk
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    pub name: String,
    #[serde(default)]
    pub source: String,
    pub version: String,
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
    /// The disk's size as written (`8G`), the image's in bytes; none for the kernel.
    #[serde(default)]
    pub size: String,
}

/// A machine ready to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoxFiles {
    pub dir: PathBuf,
    pub info: BoxInfo,
}

impl BoxFiles {
    pub fn kernel(&self) -> PathBuf {
        self.dir.join(KERNEL)
    }

    /// Its big part: the disk, or the container image. Not here once the machine has it (`given`).
    pub fn main(&self) -> PathBuf {
        self.dir.join(main_name(self.info.form()))
    }

    /// The big part as a machine's mark names it: the box's number and the part's sha256.
    fn mark(&self) -> String {
        let part = match self.info.form() {
            Form::Disk => &self.info.disk,
            Form::Image => &self.info.image,
        };
        format!("{} {}", self.info.version, part.as_ref().map(|part| part.sha256.as_str()).unwrap_or_default())
    }

    /// The machine in `machine` already has this box's big part.
    fn given(&self, machine: &Path) -> bool {
        match self.info.form() {
            Form::Disk => machine.join(ROOT).is_file() && read_mark(&machine.join(ROOT_MARK)) == self.mark(),
            Form::Image => read_mark(&machine.join(IMAGE_MARK)) == self.mark(),
        }
    }
}

fn read_mark(path: &Path) -> String {
    std::fs::read_to_string(path).map(|mark| mark.trim().to_string()).unwrap_or_default()
}

fn main_name(form: Form) -> &'static str {
    match form {
        Form::Disk => "disk.img",
        Form::Image => "image.tar",
    }
}

/// Where a box's files are, and which form of it this computer's machine takes.
#[derive(Debug, Clone)]
pub struct Place {
    /// Its unpacked numbers (`BoxKind::boxes_in`).
    pub boxes: PathBuf,
    /// Its machine's own folder (`BoxKind::machine_in`).
    pub machine: PathBuf,
    pub form: Form,
}

/// Where the machine's file comes from.
#[derive(Debug, Clone)]
pub enum Source {
    /// The release's file for this computer.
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
const KERNEL: &str = "kernel";
/// In the machine's folder: the disk it runs on, and which box's it is; for an image, which one its system's store has.
const ROOT: &str = "root.img";
const ROOT_MARK: &str = "root.version";
const IMAGE_MARK: &str = "image.version";
/// The most a box.json may take.
const INFO_MAX: u64 = 64 * 1024;
/// Free space the unpacked disk needs beside the download, besides its own bytes: the agent writes into it.
const SPARE: u64 = 2 * 1024 * 1024 * 1024;

/// The box this build runs, when it is unpacked whole (boxes.rs).
pub fn ready_here(place: &Place, kind: &BoxKind) -> Option<BoxFiles> {
    ready(place, kind.id, kind.number)
}

/// The box `id` number `number`, when it was unpacked whole in the form this computer takes. Its big part is in its
/// folder, or with the machine already.
pub fn ready(place: &Place, id: &str, number: &str) -> Option<BoxFiles> {
    let dir = place.boxes.join(number);
    let text = std::fs::read_to_string(dir.join(READY)).ok()?;
    let info: BoxInfo = serde_json::from_str(&text).ok()?;
    if info.kind != id || info.version != number || info.arch != release::this_arch() || info.form() != place.form {
        return None;
    }
    let files = BoxFiles { dir, info };
    let kernel = place.form == Form::Image || files.kernel().is_file();
    (kernel && (files.main().is_file() || files.given(&place.machine))).then_some(files)
}

/// The box, downloaded and unpacked into `boxes/<number>` when it is not there yet: the number this build runs for the
/// release's file, the file's own for a file built here. The other numbers of the box go once it is ready. `step` hears
/// the progress.
pub async fn prepare(
    place: &Place,
    kind: &BoxKind,
    source: Source,
    step: &(dyn Fn(Step) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<BoxFiles, String> {
    let number = match &source {
        Source::Release(_) => kind.number.to_string(),
        Source::Local(path) => match info_of(path) {
            Ok(info) if info.kind == kind.id && info.form() == place.form => info.version,
            Ok(info) if info.kind == kind.id => {
                return Err(format!("{} is the box as {:?}, not {:?}", path.display(), info.form(), place.form))
            }
            Ok(info) => return Err(format!("{} is the box {}, not {}", path.display(), info.kind, kind.id)),
            // Gone since: a box unpacked from it before still runs.
            Err(_) => match ready_local(place, kind.id) {
                Some(number) => number,
                None => return Err(format!("{}: no box.json", path.display())),
            },
        },
    };
    let files = settle(place, kind, &number, source, step, cancel).await?;
    forget_others(&place.boxes, &number);
    Ok(files)
}

/// The box a file is and its form, by its `box.json`; none when it is not a box file.
pub fn box_of(archive: &Path) -> Option<(String, Form)> {
    info_of(archive).ok().map(|info| (info.kind.clone(), info.form()))
}

/// The box unpacked here: the number this build runs, or (`local`, a file built here) any number of it.
pub fn downloaded(place: &Place, kind: &BoxKind, local: bool) -> Option<BoxFiles> {
    if local {
        let number = ready_local(place, kind.id)?;
        ready(place, kind.id, &number)
    } else {
        ready_here(place, kind)
    }
}

/// The number of a box unpacked from a file built here, when there is one.
fn ready_local(place: &Place, id: &str) -> Option<String> {
    let entries = std::fs::read_dir(&place.boxes).ok()?;
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .find(|number| ready(place, id, number).is_some())
}

/// The box's other numbers: an older release's 4 GB stay no longer. Only folders named by a number go.
fn forget_others(boxes: &Path, number: &str) {
    let Ok(entries) = std::fs::read_dir(boxes) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name != number && !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()) && entry.path().is_dir() {
            match std::fs::remove_dir_all(entry.path()) {
                Ok(()) => tracing::info!(target: "own_agent", "the box's older number {name} is removed"),
                Err(error) => tracing::warn!(target: "own_agent", "the box's older number {name} stays: {error}"),
            }
        }
    }
}

async fn settle(
    place: &Place,
    kind: &BoxKind,
    number: &str,
    source: Source,
    step: &(dyn Fn(Step) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<BoxFiles, String> {
    let dir = &place.boxes.join(number);
    if let Some(files) = ready(place, kind.id, number) {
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
                return Err(crate::tr!(own_agent::disk_has_free, free = &gigabytes(free), need = &gigabytes(need)));
            }
            let target = dir.join(release::file_name(kind, place.form, file.arch));
            let progress = |bytes: u64, total: u64| step(Step::Download { bytes, total });
            download::fetch(
                &crate::utils::http::client(),
                &[release::url(kind, place.form, file)],
                &target,
                Expected { size: file.size, sha256: file.sha256 },
                &progress,
                cancel,
            )
            .await
            .map_err(|error| match error {
                DownloadError::Cancelled => crate::tr!(services::stopped),
                other => crate::speech::asr::local::words::download_error(&other),
            })?;
            (target, true)
        }
    };
    let into = dir.to_path_buf();
    let from = archive.clone();
    let stop = cancel.clone();
    let wanted = (kind.id.to_string(), number.to_string(), place.form);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u64, u64)>();
    let unpacking = tokio::task::spawn_blocking(move || {
        unpack(
            &from,
            &into,
            (&wanted.0, &wanted.1, wanted.2),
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
    ready(place, kind.id, number).ok_or_else(|| crate::tr!(own_agent::machine_did_not))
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

/// The archive's parts into `dir`: `box.json` first (box `wanted.0`, number `wanted.1`, form `wanted.2`), then the
/// kernel and the disk, or the image, each into `.part` and named only after its sha256 matched. Blocks of zeros become
/// holes: an 8 GB disk takes only what it holds.
pub fn unpack(
    archive: &Path,
    dir: &Path,
    wanted: (&str, &str, Form),
    progress: &dyn Fn(u64, u64),
    cancel: &CancellationToken,
) -> Result<BoxInfo, String> {
    let file = File::open(archive).map_err(|error| format!("{}: {error}", archive.display()))?;
    let mut entries = tar::Archive::new(file);
    let mut info: Option<BoxInfo> = None;
    let mut kernel = false;
    let mut main = false;
    let first = "box.json must come first";
    for entry in entries.entries().map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.path().map_err(|error| error.to_string())?.to_string_lossy().to_string();
        match name.as_str() {
            "box.json" => {
                let mut text = String::new();
                entry.take(INFO_MAX).read_to_string(&mut text).map_err(|error| error.to_string())?;
                let read: BoxInfo = serde_json::from_str(&text).map_err(|error| format!("box.json: {error}"))?;
                if read.kind != wanted.0 {
                    return Err(format!("the file is the box {}, not {}", read.kind, wanted.0));
                }
                if read.version != wanted.1 {
                    return Err(format!("the file is machine {}, this DuoWave runs {}", read.version, wanted.1));
                }
                if read.arch != release::this_arch() {
                    return Err(format!("the file is for {}, this computer is {}", read.arch, release::this_arch()));
                }
                if read.form() != wanted.2 {
                    return Err(format!("the file is the box as {:?}, not {:?}", read.form(), wanted.2));
                }
                info = Some(read);
            }
            "kernel" => {
                let about = info.as_ref().ok_or(first)?.kernel.as_ref().ok_or("box.json names no kernel")?;
                let part = dir.join("kernel.part");
                let mut reader = Hashing { inner: entry, hash: Sha256::new() };
                let mut out = File::create(&part).map_err(|error| error.to_string())?;
                std::io::copy(&mut reader, &mut out).map_err(|error| error.to_string())?;
                out.sync_all().map_err(|error| error.to_string())?;
                drop(out);
                if hex_of(reader.hash) != about.sha256 {
                    let _ = std::fs::remove_file(&part);
                    return Err("the kernel does not match its sha256".into());
                }
                std::fs::rename(&part, dir.join(KERNEL)).map_err(|error| error.to_string())?;
                kernel = true;
            }
            "disk.img.zst" => {
                let about = info.as_ref().ok_or(first)?.disk.as_ref().ok_or("box.json names no disk")?;
                expand(entry, about, &dir.join(main_name(Form::Disk)), "disk", progress, cancel)?;
                main = true;
            }
            "image.tar.zst" => {
                let about = info.as_ref().ok_or(first)?.image.as_ref().ok_or("box.json names no image")?;
                expand(entry, about, &dir.join(main_name(Form::Image)), "image", progress, cancel)?;
                main = true;
            }
            _ => {}
        }
    }
    let info = info.ok_or("the file has no box.json")?;
    match wanted.2 {
        Form::Disk if !kernel || !main => Err("the file has no kernel or no disk".into()),
        Form::Image if !main => Err("the file has no image".into()),
        _ => Ok(info),
    }
}

/// One compressed part into `target`, through `.part`: checked by the sha256 of its compressed bytes and by its size.
fn expand(
    entry: impl Read,
    about: &PartInfo,
    target: &Path,
    what: &str,
    progress: &dyn Fn(u64, u64),
    cancel: &CancellationToken,
) -> Result<(), String> {
    let total = size_of(&about.size).unwrap_or(0);
    let part = target.with_extension("part");
    let mut reader = Hashing { inner: entry, hash: Sha256::new() };
    let written = {
        let mut decoder = zstd::stream::read::Decoder::new(&mut reader).map_err(|error| error.to_string())?;
        let mut out = File::create(&part).map_err(|error| error.to_string())?;
        let mut buf = vec![0u8; 1 << 20];
        let mut written: u64 = 0;
        loop {
            if cancel.is_cancelled() {
                drop(out);
                let _ = std::fs::remove_file(&part);
                return Err(crate::tr!(services::stopped));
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
    if hex_of(reader.hash) != about.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(format!("the {what} does not match its sha256"));
    }
    if total > 0 && written != total {
        let _ = std::fs::remove_file(&part);
        return Err(format!("the {what} has {written} bytes, box.json says {total}"));
    }
    std::fs::rename(&part, target).map_err(|error| error.to_string())
}

/// The disk the machine runs on, made again when the box's disk changed (a new release, or a file built here again).
/// What the agent installed on it goes then; its notes stay in its home folder.
pub fn root_disk(machine_dir: &Path, files: &BoxFiles) -> Result<PathBuf, String> {
    std::fs::create_dir_all(machine_dir).map_err(|error| error.to_string())?;
    let root = machine_dir.join(ROOT);
    if files.given(machine_dir) {
        return Ok(root);
    }
    let _ = std::fs::remove_file(&root);
    // The mark first: a break after it leaves a mark with no disk, which is no machine (`given`), and the box's own
    // disk still in its place.
    std::fs::write(machine_dir.join(ROOT_MARK), files.mark()).map_err(|error| error.to_string())?;
    clone_or_move(&files.main(), &root).map_err(|error| format!("the machine's disk: {error}"))?;
    Ok(root)
}

/// The box's disk as the machine's: a clone, or the disk itself.
fn clone_or_move(disk: &Path, root: &Path) -> std::io::Result<()> {
    // std::fs::copy clones on APFS (fclonefileat), so the 8 GB disk costs nothing until the machine writes.
    #[cfg(target_os = "macos")]
    return std::fs::copy(disk, root).map(drop);
    #[cfg(not(target_os = "macos"))]
    {
        #[cfg(target_os = "linux")]
        match clone_file(disk, root) {
            Ok(()) => return Ok(()),
            Err(error) => {
                tracing::debug!(target: "own_agent", "no clones on this disk ({error}): the box's disk is moved");
                let _ = std::fs::remove_file(root);
            }
        }
        // No second copy of gigabytes is kept: a new release brings a new disk anyway.
        std::fs::rename(disk, root)
    }
}

/// The file's bytes shared with a new file (Btrfs, XFS): FICLONE, which copies nothing or refuses.
#[cfg(target_os = "linux")]
fn clone_file(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let from = File::open(from)?;
    let to = File::create(to)?;
    // SAFETY: two open files of ours.
    if unsafe { libc::ioctl(to.as_raw_fd(), libc::FICLONE as _, from.as_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// The system that keeps the machine has this box's image in its own store: the mark, and the image's file goes.
pub fn image_taken(machine_dir: &Path, files: &BoxFiles) -> Result<(), String> {
    std::fs::create_dir_all(machine_dir).map_err(|error| error.to_string())?;
    std::fs::write(machine_dir.join(IMAGE_MARK), files.mark()).map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(files.main());
    Ok(())
}

/// The store lost the image: the box is taken and downloaded anew.
pub fn image_lost(machine_dir: &Path) {
    let _ = std::fs::remove_file(machine_dir.join(IMAGE_MARK));
}

#[cfg(test)]
mod tests {
    use super::super::boxes::{HERMES, LIGHT};
    use super::*;

    const N: &str = HERMES.number;

    fn sha(bytes: &[u8]) -> String {
        let mut hash = Sha256::new();
        hash.update(bytes);
        hex_of(hash)
    }

    /// A small machine file as agent-box/build.sh packs one: a kernel, and a disk of zeros with data in the middle.
    fn archive(dir: &Path, kernel: &[u8], disk: &[u8], tamper: bool) -> PathBuf {
        archive_of(dir, "hermes", N, kernel, disk, tamper)
    }

    fn archive_of(dir: &Path, id: &str, number: &str, kernel: &[u8], disk: &[u8], tamper: bool) -> PathBuf {
        let zst = zstd::stream::encode_all(disk, 3).unwrap();
        let info = BoxInfo {
            kind: id.into(),
            version: number.into(),
            arch: release::this_arch().into(),
            agent: Some(AgentInfo { name: id.into(), source: String::new(), version: "1.0".into() }),
            hermes: None,
            kernel: Some(PartInfo {
                version: "6.18.65".into(),
                file: "kernel".into(),
                sha256: sha(kernel),
                size: String::new(),
            }),
            disk: Some(PartInfo {
                version: String::new(),
                file: "disk.img.zst".into(),
                sha256: if tamper { sha(b"another") } else { sha(&zst) },
                size: format!("{}", disk.len()),
            }),
            image: None,
        };
        let path = dir.join(format!("{id}-{number}.tar"));
        let parts =
            [("box.json", serde_json::to_vec(&info).unwrap()), ("kernel", kernel.to_vec()), ("disk.img.zst", zst)];
        pack(&path, &parts);
        path
    }

    fn pack(path: &Path, parts: &[(&str, Vec<u8>)]) {
        let mut builder = tar::Builder::new(File::create(path).unwrap());
        for (name, bytes) in parts {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, name, bytes.as_slice()).unwrap();
        }
        builder.finish().unwrap();
    }

    fn place(kind: &BoxKind, agent: &Path) -> Place {
        Place { boxes: kind.boxes_in(agent), machine: kind.machine_in(agent), form: Form::Disk }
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
        let info = unpack(
            &path,
            &into,
            ("hermes", N, Form::Disk),
            &|bytes, total| seen.lock().unwrap().push((bytes, total)),
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(info.version, N);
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
        let error = unpack(&path, &into, ("hermes", N, Form::Disk), &|_, _| {}, &CancellationToken::new()).unwrap_err();
        assert!(error.contains("sha256"), "{error}");
        assert!(!into.join("disk.img").exists() && !into.join("disk.img.part").exists());
    }

    #[tokio::test]
    async fn a_local_file_becomes_a_ready_machine_and_its_root_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = archive(dir.path(), b"Image", &disk_bytes(), false);
        let boxes = place(&HERMES, &dir.path().join("agent"));
        let files =
            prepare(&boxes, &HERMES, Source::Local(path.clone()), &|_| {}, &CancellationToken::new()).await.unwrap();
        assert_eq!(ready_here(&boxes, &HERMES), Some(files.clone()));
        assert!(path.exists(), "a local file stays where it was");
        let gone = Source::Local(dir.path().join("gone.tar"));
        let again = prepare(&boxes, &HERMES, gone, &|_| {}, &CancellationToken::new()).await.unwrap();
        assert_eq!(again, files, "a ready machine is not unpacked again");
        let machine = dir.path().join("agent").join("machine");
        let root = root_disk(&machine, &files).unwrap();
        assert_eq!(std::fs::read(&root).unwrap(), disk_bytes());
        std::fs::write(&root, b"the agent wrote here").unwrap();
        assert_eq!(root_disk(&machine, &files).unwrap(), root);
        assert_eq!(std::fs::read(&root).unwrap(), b"the agent wrote here", "kept while the release is the same");

        // Built again under the same number with another disk: unpacked again, and the machine's disk made from it.
        let mut other = disk_bytes();
        other[3 << 20] = 7;
        let rebuilt = dir.path().join("rebuilt");
        std::fs::create_dir_all(&rebuilt).unwrap();
        let rebuilt = archive(&rebuilt, b"Image", &other, false);
        let fresh = prepare(&boxes, &HERMES, Source::Local(rebuilt), &|_| {}, &CancellationToken::new()).await.unwrap();
        assert_eq!(fresh.info.version, files.info.version);
        assert_ne!(fresh.info.disk, files.info.disk);
        assert_eq!(std::fs::read(fresh.main()).unwrap(), other);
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
        assert_eq!(
            unpack(&mac, &into, ("hermes", N, Form::Disk), &|_, _| {}, &CancellationToken::new()).unwrap(),
            info
        );
    }

    #[tokio::test]
    async fn each_box_takes_only_its_own_file_and_keeps_one_number() {
        let dir = tempfile::tempdir().unwrap();
        let agent = dir.path().join("agent");
        let light = archive_of(dir.path(), "light", "7", b"Image", &disk_bytes(), false);
        let boxes = place(&LIGHT, &agent);
        let error =
            prepare(&place(&HERMES, &agent), &HERMES, Source::Local(light.clone()), &|_| {}, &CancellationToken::new())
                .await
                .unwrap_err();
        assert!(error.contains("the box light, not hermes"), "{error}");
        let error =
            unpack(&light, dir.path(), ("hermes", "7", Form::Disk), &|_, _| {}, &CancellationToken::new()).unwrap_err();
        assert!(error.contains("the box light"), "{error}");

        // An older number of the same box goes once the new one is ready; a folder not named by a number stays.
        std::fs::create_dir_all(boxes.boxes.join("6")).unwrap();
        std::fs::create_dir_all(boxes.boxes.join("keep")).unwrap();
        let files = prepare(&boxes, &LIGHT, Source::Local(light), &|_| {}, &CancellationToken::new()).await.unwrap();
        assert_eq!((files.info.kind.as_str(), files.info.version.as_str()), ("light", "7"));
        assert_eq!(files.dir, boxes.boxes.join("7"));
        assert!(!boxes.boxes.join("6").exists() && boxes.boxes.join("keep").exists());
        assert_eq!(files.info.agent_version(), Some("1.0"));
    }

    /// On a file system with no clones the box's disk becomes the machine's, and the box is still ready with it.
    #[tokio::test]
    async fn a_box_whose_disk_the_machine_has_is_still_ready() {
        let dir = tempfile::tempdir().unwrap();
        let path = archive(dir.path(), b"Image", &disk_bytes(), false);
        let at = place(&HERMES, &dir.path().join("agent"));
        let cancel = CancellationToken::new();
        let files = prepare(&at, &HERMES, Source::Local(path.clone()), &|_| {}, &cancel).await.unwrap();
        let root = root_disk(&at.machine, &files).unwrap();
        let _ = std::fs::remove_file(files.main());
        assert_eq!(ready_here(&at, &HERMES), Some(files.clone()));
        std::fs::write(&root, b"the agent wrote here").unwrap();
        assert_eq!(std::fs::read(root_disk(&at.machine, &files).unwrap()).unwrap(), b"the agent wrote here");
        // The machine's disk is gone too: no machine any more, and it is unpacked again.
        std::fs::remove_file(&root).unwrap();
        assert_eq!(ready_here(&at, &HERMES), None);
        let again = prepare(&at, &HERMES, Source::Local(path), &|_| {}, &cancel).await.unwrap();
        assert_eq!(std::fs::read(root_disk(&at.machine, &again).unwrap()).unwrap(), disk_bytes());
    }

    #[tokio::test]
    async fn a_box_as_an_image_goes_into_its_systems_store() {
        let dir = tempfile::tempdir().unwrap();
        let image = b"what docker save writes".repeat(1000);
        let zst = zstd::stream::encode_all(image.as_slice(), 3).unwrap();
        let info = serde_json::json!({
            "box": "light", "version": "9", "arch": release::this_arch(),
            "agent": { "name": "FreeHand", "version": "1" },
            "image": { "file": "image.tar.zst", "sha256": sha(&zst), "size": image.len().to_string() }
        });
        let path = dir.path().join("light-9-image.tar");
        pack(&path, &[("box.json", serde_json::to_vec(&info).unwrap()), ("image.tar.zst", zst)]);
        assert_eq!(box_of(&path), Some(("light".into(), Form::Image)));
        let agent = dir.path().join("agent");
        let at = Place { form: Form::Image, ..place(&LIGHT, &agent) };
        let cancel = CancellationToken::new();
        let source = Source::Local(path);
        let refused = prepare(&place(&LIGHT, &agent), &LIGHT, source.clone(), &|_| {}, &cancel).await.unwrap_err();
        assert!(refused.contains("as Image, not Disk"), "{refused}");
        let files = prepare(&at, &LIGHT, source.clone(), &|_| {}, &cancel).await.unwrap();
        assert_eq!(std::fs::read(files.main()).unwrap(), image);
        image_taken(&at.machine, &files).unwrap();
        assert!(!files.main().exists(), "not kept twice");
        assert_eq!(downloaded(&at, &LIGHT, true), Some(files.clone()));
        image_lost(&at.machine);
        assert_eq!(downloaded(&at, &LIGHT, true), None);
        assert!(prepare(&at, &LIGHT, source, &|_| {}, &cancel).await.unwrap().main().is_file());
    }

    #[test]
    fn hermes_first_box_json_still_reads() {
        let first = r#"{"version": "1", "arch": "aarch64",
            "hermes": {"image": "nousresearch/hermes-agent@sha256:00", "version": "0.23.5"},
            "kernel": {"version": "6.18.65", "file": "kernel", "sha256": "aa"},
            "disk": {"file": "disk.img.zst", "sha256": "bb", "size": "8G"}}"#;
        let info: BoxInfo = serde_json::from_str(first).unwrap();
        assert_eq!((info.kind.as_str(), info.agent_version()), ("hermes", Some("0.23.5")));
        let again: BoxInfo = serde_json::from_str(&serde_json::to_string(&info).unwrap()).unwrap();
        assert_eq!(again, info, "ready.json written from it reads back the same");
    }

    #[test]
    fn reads_the_disk_size() {
        assert_eq!(size_of("8G"), Some(8 << 30));
        assert_eq!(size_of("512M"), Some(512 << 20));
        assert_eq!(size_of("1000"), Some(1000));
        assert_eq!(size_of("8T"), None);
    }
}
