//! A dictation's sound on this computer's disk until its text is delivered (docs/plans/dictation.md, Д8; the owner's
//! choice of 26.12, «страховка»): what was said must not go with a failed recognition, a crash or the power.
//!
//! - It is written while the person speaks: Ogg Opus, a page a second, synced every few seconds, by a thread of its own.
//! - The text in its field or in the clipboard, or the person's cancel: the sound is deleted at once.
//! - Not recognised, or cut by the gateway's end: it stays for [`KEPT_FOR`], for «Распознать ещё раз», and is then
//!   deleted by itself. What a crash left is found at the next start.
//! - A full disk: what could not be written waits in memory, and the sound is kept there until the gateway stops.
//!
//! It is this computer's only: no route gives the sound out, and it is never in the talk, the journal or memory.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use duowave_dictation::session::Keep;
use duowave_hearing::SAMPLE_RATE;
use duowave_meetings::ogg::stream::{self, OpusWriter};
use serde::Serialize;
use tokio::sync::oneshot;

/// How long a sound that was not recognised stays.
pub const KEPT_FOR: TimeDelta = TimeDelta::hours(24);
/// Speech in Opus: about 3 KB a second.
const BITRATE: u32 = 24_000;
/// Sound between two writes, and between two syncs: a crash of the program loses the first, of the power the second.
const WRITE_EVERY: usize = SAMPLE_RATE as usize;
const SYNC_EVERY: usize = 5 * SAMPLE_RATE as usize;
/// A shorter sound left by a crash is a key pressed by mistake.
const LEAST: Duration = Duration::from_secs(1);
const EXTENSION: &str = "opus";

/// A sound kept, as the settings page and the pill know it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptView {
    pub id: String,
    /// When the person dictated.
    pub at: String,
    pub seconds: f64,
    /// It is being recognised again now.
    pub busy: bool,
}

#[derive(Debug, Clone)]
enum Sound {
    File(PathBuf),
    /// The disk took no more: the whole stream, in memory.
    Memory(Vec<u8>),
}

struct Entry {
    id: String,
    at: DateTime<Utc>,
    seconds: f64,
    sound: Sound,
    busy: bool,
}

/// The sounds kept, and where.
#[derive(Default)]
pub struct Kept {
    folder: Mutex<Option<PathBuf>>,
    entries: Mutex<Vec<Entry>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn remove(path: &Path) {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::warn!(target: "dictation", "a dictation's sound was not deleted: {error}");
        }
        _ => {}
    }
}

/// When a file's dictation began: its name.
fn began(path: &Path) -> Option<DateTime<Utc>> {
    if path.extension()? != EXTENSION {
        return None;
    }
    DateTime::from_timestamp_millis(path.file_stem()?.to_str()?.parse().ok()?)
}

impl Kept {
    /// The folder of the sounds; without one they are kept in memory only.
    pub fn keep_in(&self, folder: PathBuf) {
        *lock(&self.folder) = Some(folder);
    }

    /// The gateway starts: what a crash or the last stop left is there again, what is too old goes.
    pub fn restore(&self, now: DateTime<Utc>) {
        let Some(folder) = lock(&self.folder).clone() else { return };
        let Ok(files) = fs::read_dir(&folder) else { return };
        let mut entries = lock(&self.entries);
        for path in files.flatten().map(|file| file.path()) {
            let Some(at) = began(&path) else { continue };
            let id = at.timestamp_millis().to_string();
            if entries.iter().any(|entry| entry.id == id) {
                continue;
            }
            let length = stream::inspect(&path).map(|sound| sound.length).unwrap_or_default();
            if length < LEAST {
                remove(&path);
                continue;
            }
            entries.push(Entry { id, at, seconds: length.as_secs_f64(), sound: Sound::File(path), busy: false });
        }
        entries.sort_by_key(|entry| entry.at);
        drop(entries);
        self.purge(now);
    }

    /// Deletes what is older than [`KEPT_FOR`].
    pub fn purge(&self, now: DateTime<Utc>) {
        lock(&self.entries).retain(|entry| {
            let stays = entry.busy || now - entry.at < KEPT_FOR;
            if !stays {
                if let Sound::File(path) = &entry.sound {
                    remove(path);
                }
            }
            stays
        });
    }

    /// The sounds kept, the last first.
    pub fn list(&self) -> Vec<KeptView> {
        let entries = lock(&self.entries);
        let view = |entry: &Entry| KeptView {
            id: entry.id.clone(),
            at: entry.at.to_rfc3339(),
            seconds: entry.seconds,
            busy: entry.busy,
        };
        entries.iter().rev().map(view).collect()
    }

    /// Takes a sound to be recognised again: None — there is no such one, or it is being recognised already.
    pub fn take(&self, id: &str) -> Option<Taken> {
        let mut entries = lock(&self.entries);
        let entry = entries.iter_mut().find(|entry| entry.id == id && !entry.busy)?;
        entry.busy = true;
        Some(Taken { sound: entry.sound.clone() })
    }

    /// It was not recognised this time either: it waits on.
    pub fn give_back(&self, id: &str) {
        if let Some(entry) = lock(&self.entries).iter_mut().find(|entry| entry.id == id) {
            entry.busy = false;
        }
    }

    /// Deletes a sound; whether there was one.
    pub fn delete(&self, id: &str) -> bool {
        let mut entries = lock(&self.entries);
        let Some(at) = entries.iter().position(|entry| entry.id == id) else { return false };
        if let Sound::File(path) = entries.remove(at).sound {
            remove(&path);
        }
        true
    }

    /// Starts to keep a dictation's sound.
    pub fn record(&self, now: DateTime<Utc>) -> Recording {
        let (orders, taken) = mpsc::channel();
        let folder = lock(&self.folder).clone();
        let started = std::thread::Builder::new()
            .name("dictation-sound".into())
            .spawn(move || Writer::new(folder, now).run(taken));
        if let Err(error) = started {
            tracing::warn!(target: "dictation", "the dictation's sound is not kept: {error}");
        }
        Recording { orders, at: now }
    }

    /// The dictation was not recognised: its sound stays. The id for «Распознать ещё раз»; None: nothing was kept.
    pub async fn keep(&self, recording: Recording) -> Option<String> {
        let at = recording.at;
        let (reply, left) = oneshot::channel();
        recording.orders.send(Order::Leave(reply)).ok()?;
        // The thread may be writing its last pages.
        let (sound, seconds) = tokio::task::spawn_blocking(move || left.blocking_recv()).await.ok()?.ok()??;
        let id = match &sound {
            Sound::File(path) => path.file_stem()?.to_str()?.to_string(),
            Sound::Memory(_) => at.timestamp_millis().to_string(),
        };
        lock(&self.entries).push(Entry { id: id.clone(), at, seconds, sound, busy: false });
        Some(id)
    }
}

/// A kept sound given to be recognised.
pub struct Taken {
    sound: Sound,
}

impl Taken {
    /// Its sound, 16 kHz mono, as far as it was written. It reads and decodes: not for an async thread.
    pub fn pcm(&self) -> io::Result<Vec<i16>> {
        match &self.sound {
            Sound::File(path) => stream::decode(path),
            Sound::Memory(bytes) => stream::decode_bytes(bytes),
        }
    }
}

enum Order {
    Sound(Vec<i16>),
    /// Delivered or dropped by the person: no trace stays.
    Discard,
    /// Not recognised: it stays.
    Leave(oneshot::Sender<Option<(Sound, f64)>>),
}

/// A dictation's sound being kept. Dropped without a word (the gateway goes), it stays on the disk.
pub struct Recording {
    orders: mpsc::Sender<Order>,
    at: DateTime<Utc>,
}

impl Keep for Recording {
    fn take(&mut self, pcm: &[i16]) {
        let _ = self.orders.send(Order::Sound(pcm.to_vec()));
    }
}

impl Recording {
    pub fn discard(self) {
        let _ = self.orders.send(Order::Discard);
    }
}

/// The thread's side: the encoder and the file.
struct Writer {
    folder: Option<PathBuf>,
    at: DateTime<Utc>,
    file: Option<(File, PathBuf)>,
    /// The bytes the file holds whole.
    written: u64,
    /// Pages the disk did not take yet.
    unwritten: Vec<u8>,
    /// The disk's refusal was told.
    refused: bool,
}

impl Writer {
    fn new(folder: Option<PathBuf>, at: DateTime<Utc>) -> Writer {
        Writer { folder, at, file: None, written: 0, unwritten: Vec::new(), refused: false }
    }

    fn run(mut self, orders: mpsc::Receiver<Order>) {
        let mut opus = match OpusWriter::new(self.at.timestamp_millis() as u32, BITRATE) {
            Ok(opus) => opus,
            Err(error) => {
                tracing::warn!(target: "dictation", "the dictation's sound is not kept: {error}");
                return;
            }
        };
        let (mut since_write, mut since_sync) = (0, 0);
        let reply = loop {
            match orders.recv() {
                Ok(Order::Sound(pcm)) => {
                    if let Err(error) = opus.push(&pcm) {
                        tracing::warn!(target: "dictation", "the dictation's sound: {error}");
                    }
                    since_write += pcm.len();
                    since_sync += pcm.len();
                    if since_write >= WRITE_EVERY {
                        since_write = 0;
                        let sync = since_sync >= SYNC_EVERY;
                        if sync {
                            since_sync = 0;
                        }
                        self.unwritten.extend(opus.take());
                        self.write(sync);
                    }
                }
                Ok(Order::Discard) => {
                    if let Some((file, path)) = self.file.take() {
                        drop(file);
                        remove(&path);
                    }
                    return;
                }
                Ok(Order::Leave(reply)) => break Some(reply),
                Err(mpsc::RecvError) => break None,
            }
        };
        let taken = opus.taken();
        match opus.finish() {
            Ok(pages) => self.unwritten.extend(pages),
            Err(error) => tracing::warn!(target: "dictation", "the dictation's sound: {error}"),
        }
        if taken > 0 {
            self.write(true);
        }
        if let Some(reply) = reply {
            let seconds = taken as f64 / f64::from(SAMPLE_RATE);
            let _ = reply.send(if taken > 0 { self.left().map(|sound| (sound, seconds)) } else { None });
        }
    }

    /// What was recorded, where it lies now.
    fn left(self) -> Option<Sound> {
        if self.unwritten.is_empty() {
            return self.file.map(|(_, path)| Sound::File(path));
        }
        // The disk took a part or nothing: the whole goes into memory.
        let mut whole = Vec::new();
        if let Some((file, path)) = self.file {
            drop(file);
            whole = fs::read(&path).ok()?;
            whole.truncate(self.written as usize);
            remove(&path);
        }
        whole.extend(self.unwritten);
        Some(Sound::Memory(whole))
    }

    fn write(&mut self, sync: bool) {
        match self.append(sync) {
            Ok(()) => self.refused = false,
            Err(error) if !self.refused => {
                self.refused = true;
                tracing::warn!(target: "dictation", "the dictation's sound waits in memory, the disk did not take it: {error}");
            }
            Err(_) => {}
        }
    }

    /// Whole pages after whole pages: a write that failed is cut off again.
    fn append(&mut self, sync: bool) -> io::Result<()> {
        if self.file.is_none() {
            let Some(folder) = &self.folder else { return Ok(()) };
            self.file = Some(create(folder, self.at)?);
        }
        let Some((file, _)) = &mut self.file else { return Ok(()) };
        if let Err(error) = file.write_all(&self.unwritten) {
            let _ = file.set_len(self.written);
            let _ = file.seek(SeekFrom::Start(self.written));
            return Err(error);
        }
        self.written += self.unwritten.len() as u64;
        self.unwritten.clear();
        if sync {
            file.sync_data()?;
        }
        Ok(())
    }
}

/// A new file by the moment, which only this user reads.
fn create(folder: &Path, at: DateTime<Utc>) -> io::Result<(File, PathBuf)> {
    fs::create_dir_all(folder)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        options.mode(0o600);
    }
    let mut stamp = at.timestamp_millis();
    loop {
        let path = folder.join(format!("{stamp}.{EXTENSION}"));
        match options.open(&path) {
            Ok(file) => return Ok((file, path)),
            // Two dictations of one moment.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => stamp += 1,
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(millis: usize) -> Vec<i16> {
        let wave = |i: usize| ((i as f64 * 300.0 * std::f64::consts::TAU / 16000.0).sin() * 8000.0) as i16;
        (0..millis * 16).map(wave).collect()
    }

    fn files(folder: &Path) -> usize {
        fs::read_dir(folder).map(|files| files.count()).unwrap_or(0)
    }

    /// Waits for the thread to do its part.
    fn wait_for(mut done: impl FnMut() -> bool) {
        for _ in 0..500 {
            if done() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("it did not come");
    }

    fn kept_in(folder: &Path) -> Kept {
        let kept = Kept::default();
        kept.keep_in(folder.to_path_buf());
        kept
    }

    #[tokio::test]
    async fn a_sound_is_on_the_disk_while_it_is_said_and_goes_when_the_text_is_delivered() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("dictation");
        let kept = kept_in(&folder);
        let mut recording = kept.record(Utc::now());
        recording.take(&tone(1500));
        wait_for(|| files(&folder) == 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = fs::read_dir(&folder).unwrap().next().unwrap().unwrap();
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
        recording.discard();
        wait_for(|| files(&folder) == 0);
        assert!(kept.list().is_empty());
    }

    #[tokio::test]
    async fn a_sound_not_recognised_is_kept_whole_and_deleted_after_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let kept = kept_in(dir.path());
        let now = Utc::now();
        let mut recording = kept.record(now);
        for chunk in tone(3300).chunks(1600) {
            recording.take(chunk);
        }
        let id = kept.keep(recording).await.expect("it is kept");
        assert_eq!(kept.list()[0].id, id);
        assert!((kept.list()[0].seconds - 3.3).abs() < 0.001);
        let taken = kept.take(&id).unwrap();
        assert_eq!(taken.pcm().unwrap().len(), 3300 * 16);
        assert!(kept.take(&id).is_none(), "it is being recognised already");
        kept.purge(now + TimeDelta::hours(25));
        assert_eq!(kept.list().len(), 1, "not while it is being recognised");
        kept.give_back(&id);
        kept.purge(now + TimeDelta::hours(23));
        assert_eq!(kept.list().len(), 1);
        kept.purge(now + TimeDelta::hours(25));
        assert!(kept.list().is_empty());
        assert_eq!(files(dir.path()), 0);
    }

    #[test]
    fn what_a_crash_left_is_found_at_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let now = Utc::now();
        {
            let kept = kept_in(dir.path());
            let mut recording = kept.record(now);
            recording.take(&tone(2500));
            wait_for(|| files(dir.path()) == 1);
            let mut slip = kept.record(now + TimeDelta::seconds(9));
            slip.take(&tone(300));
            // The gateway goes: nobody says what to do with them.
        }
        wait_for(|| files(dir.path()) == 2);
        // A tail cut by the power.
        let path = dir.path().join(format!("{}.opus", now.timestamp_millis()));
        wait_for(|| stream::inspect(&path).is_ok_and(|sound| sound.ended));
        OpenOptions::new().append(true).open(&path).unwrap().write_all(b"OggS\0broken").unwrap();
        fs::write(dir.path().join("notes.txt"), "not ours").unwrap();

        let kept = kept_in(dir.path());
        kept.restore(now + TimeDelta::hours(1));
        let list = kept.list();
        assert_eq!(list.len(), 1, "a key pressed by mistake is not kept");
        assert_eq!(kept.take(&list[0].id).unwrap().pcm().unwrap().len(), 2500 * 16);
        assert!(kept.delete(&list[0].id));
        assert!(!kept.delete(&list[0].id));
        assert_eq!(files(dir.path()), 1, "only what is not ours stays");
    }

    #[tokio::test]
    async fn a_disk_that_takes_nothing_leaves_the_sound_in_memory() {
        let dir = tempfile::tempdir().unwrap();
        // A file where the folder should be: nothing can be written there.
        let folder = dir.path().join("dictation");
        fs::write(&folder, "").unwrap();
        for kept in [kept_in(&folder), Kept::default()] {
            let mut recording = kept.record(Utc::now());
            recording.take(&tone(2200));
            let id = kept.keep(recording).await.expect("it is kept in memory");
            assert_eq!(kept.take(&id).unwrap().pcm().unwrap().len(), 2200 * 16);
        }
    }

    #[tokio::test]
    async fn nothing_said_is_nothing_kept() {
        let dir = tempfile::tempdir().unwrap();
        let kept = kept_in(dir.path());
        assert_eq!(kept.keep(kept.record(Utc::now())).await, None);
        assert_eq!(files(dir.path()), 0);
    }
}
