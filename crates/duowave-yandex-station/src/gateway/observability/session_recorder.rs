//! Per-session journal on disk: events.jsonl with every protocol event and the raw station audio of each voice
//! request. Files are opened lazily, so a session without traffic leaves no folder.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::redact::to_log_value;
use crate::config::RecorderConfig;
use crate::utils::time::now_iso;

/// in/out: with the station; toYandex/fromYandex: our speech session with Yandex; note: our own remarks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventDirection {
    #[serde(rename = "in")]
    In,
    #[serde(rename = "out")]
    Out,
    #[serde(rename = "note")]
    Note,
    #[serde(rename = "toYandex")]
    ToYandex,
    #[serde(rename = "fromYandex")]
    FromYandex,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionEventRecord {
    pub ts: String,
    pub dir: EventDirection,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// The events of a session in its folder, a line each.
const EVENTS_FILE: &str = "events.jsonl";
/// The most the lines no file took hold in memory, a session.
const KEPT_BYTES: usize = 128 * 1024;

/// Where one stream's audio goes: a file, or nowhere when the recorder or its audio is off.
pub struct AudioSink {
    pub file: Option<PathBuf>,
    stream: Option<File>,
}

impl AudioSink {
    /// The sink that keeps nothing.
    pub fn null() -> AudioSink {
        AudioSink { file: None, stream: None }
    }

    pub fn write(&mut self, chunk: &[u8]) {
        // A journal is a convenience: losing a chunk of it loses nothing else.
        if let Some(stream) = self.stream.as_mut() {
            let _ = stream.write_all(chunk);
        }
    }

    pub fn close(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.sync_data();
        }
    }
}

struct Stamp {
    day: String,
    time: String,
}

/// The day and HHMMSS (UTC) of an ISO time.
fn stamp(iso: &str) -> Stamp {
    Stamp { day: iso.get(0..10).unwrap_or("").to_string(), time: iso.get(11..19).unwrap_or("").replace(':', "") }
}

static NOT_DEVICE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}_:-]").expect("a valid pattern"));
static NOT_FILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}._-]").expect("a valid pattern"));

/// Letters, digits and `_:-` of a device tag, `:` made `-`: its part of a folder name.
fn safe_device(device_tag: &str) -> String {
    let safe = NOT_DEVICE.replace_all(device_tag, "").replace(':', "-");
    if safe.is_empty() {
        "unknown".into()
    } else {
        safe
    }
}

/// A file name of letters, digits and `._-`, the rest `_`.
fn safe_name(name: &str) -> String {
    NOT_FILE.replace_all(name, "_").into_owned()
}

/// The session's journal. Writes are plain file writes, one per event: the lines are on disk when the debug API
/// or a test reads them.
pub struct SessionRecorder {
    config: RecorderConfig,
    pub dir: Option<PathBuf>,
    events: Option<File>,
    closed: bool,
}

impl SessionRecorder {
    pub fn new(config: &RecorderConfig, session_id: &str, device_tag: &str, started_at: &str) -> SessionRecorder {
        let dir = config.enabled.then(|| {
            let Stamp { day, time } = stamp(started_at);
            let short: String = session_id.chars().take(8).collect();
            let base = std::path::absolute(&config.dir).unwrap_or_else(|_| config.dir.clone());
            base.join(day).join(format!("{time}_{}_{short}", safe_device(device_tag)))
        });
        SessionRecorder { config: config.clone(), dir, events: None, closed: false }
    }

    /// Journals the event: the time added, the data made safe (secrets and identifiers hashed, bytes shown). Its line
    /// comes back when no file took it: the journal is off, or the disk refused.
    pub fn record(
        &mut self,
        dir: EventDirection,
        kind: &str,
        summary: Option<String>,
        data: Option<&Value>,
    ) -> Option<String> {
        let record = SessionEventRecord {
            ts: now_iso(),
            dir,
            kind: kind.to_string(),
            summary: summary.filter(|summary| !summary.is_empty()),
            data: data.map(|data| to_log_value(data, self.config.redact)),
        };
        let mut line = serde_json::to_string(&record).ok()?;
        line.push('\n');
        if self.write(&line) {
            return None;
        }
        line.pop();
        Some(line)
    }

    /// The line on the disk; false when no file took it.
    fn write(&mut self, line: &str) -> bool {
        let Some(folder) = &self.dir else { return false };
        let file = folder.join(EVENTS_FILE);
        if self.closed {
            // An answer that ends after the station left still reports, without reopening the stream.
            let late = OpenOptions::new().create(true).append(true).open(&file);
            return late.is_ok_and(|mut late| late.write_all(line.as_bytes()).is_ok());
        }
        if self.events.is_none() {
            let _ = std::fs::create_dir_all(folder);
            self.events = OpenOptions::new().create(true).append(true).open(&file).ok();
        }
        self.events.as_mut().is_some_and(|events| events.write_all(line.as_bytes()).is_ok())
    }

    /// The file of the events, when the journal is on.
    fn events_file(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|dir| dir.join(EVENTS_FILE))
    }

    pub fn open_audio(&self, name: &str) -> AudioSink {
        let Some(file) = self.audio_path(name) else { return AudioSink::null() };
        let stream = File::create(&file).ok();
        AudioSink { file: Some(file), stream }
    }

    /// Writes a finished audio file (the WAV given to recognition, spotter logs) in the background; its path.
    pub fn save_audio(&self, name: &str, data: Vec<u8>) -> Option<PathBuf> {
        let file = self.audio_path(name)?;
        let target = file.clone();
        let write = move || {
            let _ = std::fs::write(&target, data);
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(write)),
            Err(_) => write(),
        }
        Some(file)
    }

    fn audio_path(&self, name: &str) -> Option<PathBuf> {
        let dir = self.dir.as_ref().filter(|_| self.config.audio)?;
        let audio_dir = dir.join("audio");
        let _ = std::fs::create_dir_all(&audio_dir);
        Some(audio_dir.join(safe_name(name)))
    }

    pub fn close(&mut self) {
        self.closed = true;
        if let Some(events) = self.events.take() {
            let _ = events.sync_data();
        }
    }

    /// The journal's folder as the debug API shows it.
    pub fn dir_display(&self) -> Option<String> {
        self.dir.as_deref().map(Path::to_string_lossy).map(|dir| dir.into_owned())
    }
}

/// The journal as a session keeps it: the recorder on disk and the events' count. The debug API reads the latest events
/// from the file. Until 23.12.2026 up to 500 of them a session, parsed, stayed in memory beside it, the closed
/// sessions' too: 8.7 MB on a Lite 2 after 40 minutes, for 0.7 MB of text. Only what no file took is kept here now, as
/// text and within `KEPT_BYTES`.
///
/// Its lock is a leaf of every lock order in the gateway. Each method takes it and lets it go before it returns, the
/// guard never leaves this type, and nothing done under it takes another lock or calls out: the recorder writes its
/// own files (a finished audio file goes to a blocking thread) and makes the data safe with plain functions. So code
/// that holds any other lock (the session's state, our Yandex session's, an answer's) may journal, and no thread ever
/// waits for another lock while it holds the journal's: the journal cannot close a lock cycle.
pub struct SessionJournal(Mutex<Journal>);

struct Journal {
    recorder: SessionRecorder,
    kept: VecDeque<String>,
    kept_bytes: usize,
    events: usize,
    limit: usize,
}

impl SessionJournal {
    pub fn new(recorder: SessionRecorder, limit: usize) -> SessionJournal {
        SessionJournal(Mutex::new(Journal { recorder, kept: VecDeque::new(), kept_bytes: 0, events: 0, limit }))
    }

    fn lock(&self) -> MutexGuard<'_, Journal> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// One event: on disk, counted.
    pub fn record(&self, dir: EventDirection, kind: &str, summary: Option<String>, data: Option<&Value>) {
        let mut journal = self.lock();
        let line = journal.recorder.record(dir, kind, summary, data);
        journal.events += 1;
        let Some(line) = line else { return };
        journal.kept_bytes += line.len();
        journal.kept.push_back(line);
        while journal.kept.len() > journal.limit || (journal.kept_bytes > KEPT_BYTES && journal.kept.len() > 1) {
            journal.kept_bytes -= journal.kept.pop_front().map_or(0, |line| line.len());
        }
    }

    pub fn events(&self) -> usize {
        self.lock().events
    }

    /// The latest `limit` events (at least one, SESSION_EVENTS_LIMIT at most), oldest first: the file's, then those it
    /// did not take. It reads the disk.
    pub fn recent(&self, limit: usize) -> Vec<SessionEventRecord> {
        let (limit, file, kept) = {
            let journal = self.lock();
            let kept: Vec<String> = journal.kept.iter().cloned().collect();
            (limit.clamp(1, journal.limit.max(1)), journal.recorder.events_file(), kept)
        };
        let mut lines = file.and_then(|file| last_lines(&file, limit).ok()).unwrap_or_default();
        lines.extend(kept);
        let earlier = lines.len().saturating_sub(limit);
        lines[earlier..].iter().filter_map(|line| serde_json::from_str(line).ok()).collect()
    }

    /// The journal's folder as the debug API shows it.
    pub fn dir_display(&self) -> Option<String> {
        self.lock().recorder.dir_display()
    }

    pub fn open_audio(&self, name: &str) -> AudioSink {
        self.lock().recorder.open_audio(name)
    }

    /// Writes a finished audio file in the background; its path.
    pub fn save_audio(&self, name: &str, data: Vec<u8>) -> Option<PathBuf> {
        self.lock().recorder.save_audio(name, data)
    }

    pub fn close(&self) {
        self.lock().recorder.close();
    }
}

/// The last `count` lines of a file, oldest first, read from its end: no more of it than they take.
fn last_lines(path: &Path, count: usize) -> std::io::Result<Vec<String>> {
    const STEP: u64 = 64 * 1024;
    let mut file = File::open(path)?;
    let mut at = file.metadata()?.len();
    let (mut end, mut ends) = (Vec::new(), 0);
    // One line end more than asked: the first line read may have begun before the block.
    while at > 0 && ends <= count {
        let step = at.min(STEP);
        at -= step;
        let mut block = vec![0; step as usize];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut block)?;
        ends += block.iter().filter(|byte| **byte == b'\n').count();
        block.append(&mut end);
        end = block;
    }
    let text = String::from_utf8_lossy(&end);
    let lines: Vec<&str> = text.lines().collect();
    Ok(lines[lines.len().saturating_sub(count)..].iter().map(|line| line.to_string()).collect())
}

/// HHMMSS (UTC) now, for file names.
pub fn clock_tag() -> String {
    now_iso().get(11..19).unwrap_or("").replace(':', "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn config(dir: &Path, audio: bool) -> RecorderConfig {
        RecorderConfig { enabled: true, dir: dir.to_path_buf(), audio, redact: true }
    }

    #[test]
    fn opens_its_folder_lazily_and_journals_safe_data() {
        let root = tempfile::tempdir().unwrap();
        let mut recorder = SessionRecorder::new(
            &config(root.path(), true),
            "0123456789abcdef",
            "dev:ice/1",
            "2026-11-06T02:11:00.331Z",
        );
        let dir = recorder.dir.clone().unwrap();
        assert!(dir.ends_with("2026-11-06/021100_dev-ice1_01234567"), "{}", dir.display());
        assert!(!dir.exists(), "nothing written yet");
        let kept = recorder.record(
            EventDirection::In,
            "synchronizeState",
            Some(String::new()),
            Some(&json!({"oauthToken": "y0_secret", "uuid": "u-1"})),
        );
        assert_eq!(kept, None, "the file took it");
        let mut sink = recorder.open_audio("021100_req 1.in.ogg");
        sink.write(b"OggS");
        sink.close();
        assert!(sink.file.as_ref().unwrap().ends_with("audio/021100_req_1.in.ogg"));
        recorder.close();
        recorder.record(EventDirection::Note, "late", Some("after the end".into()), None);
        let journal = std::fs::read_to_string(dir.join("events.jsonl")).unwrap();
        assert_eq!(journal.lines().count(), 2);
        assert!(!journal.contains("y0_secret"));
        let record: SessionEventRecord = serde_json::from_str(journal.lines().next().unwrap()).unwrap();
        assert_eq!(record.summary, None);
        assert_eq!(record.data.as_ref().unwrap()["uuid"], crate::gateway::observability::redact::hash_id("u-1"));
        assert_eq!(std::fs::read(sink.file.unwrap()).unwrap(), b"OggS");
    }

    fn journal(config: &RecorderConfig, limit: usize) -> SessionJournal {
        SessionJournal::new(SessionRecorder::new(config, "0123456789abcdef", "dev", "2026-11-06T02:11:00.331Z"), limit)
    }

    fn numbers(events: &[SessionEventRecord]) -> Vec<i64> {
        events.iter().map(|event| event.data.as_ref().unwrap()["n"].as_i64().unwrap()).collect()
    }

    #[test]
    fn the_latest_events_come_from_the_file_and_nothing_of_them_stays_in_memory() {
        let root = tempfile::tempdir().unwrap();
        let journal = journal(&config(root.path(), false), 40);
        assert!(journal.recent(10).is_empty(), "no file yet");
        // Lines of 9 KB: ten of them take more than one block of the file's end.
        let long = "ы".repeat(4500);
        for n in 0..60 {
            journal.record(EventDirection::In, "voiceInput", None, Some(&json!({"n": n, "text": long})));
        }
        assert_eq!(journal.events(), 60);
        assert!(journal.lock().kept.is_empty());
        assert_eq!(numbers(&journal.recent(10)), (50..60).collect::<Vec<_>>());
        assert_eq!(numbers(&journal.recent(1000)), (20..60).collect::<Vec<_>>(), "SESSION_EVENTS_LIMIT at most");
        journal.close();
        journal.record(EventDirection::Note, "late", None, Some(&json!({"n": 60})));
        assert_eq!(numbers(&journal.recent(2)), [59, 60], "a closed session's too, with what ended after it");
        assert_eq!(journal.recent(1)[0].kind, "late");
    }

    #[test]
    fn events_no_file_took_stay_as_text_within_their_room() {
        let root = tempfile::tempdir().unwrap();
        let off = RecorderConfig { enabled: false, ..config(root.path(), false) };
        let short = journal(&off, 5);
        for n in 0..9 {
            short.record(EventDirection::Out, "aliceResponse", Some("да".into()), Some(&json!({"n": n})));
        }
        assert_eq!(numbers(&short.recent(3)), [6, 7, 8]);
        assert_eq!(numbers(&short.recent(100)), [4, 5, 6, 7, 8]);
        let long = journal(&off, 500);
        for n in 0..100 {
            long.record(EventDirection::Out, "x", None, Some(&json!({"n": n, "text": "a".repeat(10_000)})));
        }
        assert!(long.lock().kept_bytes <= KEPT_BYTES);
        assert_eq!(numbers(&long.recent(500)).last(), Some(&99));
        // The disk refuses: the folder's place is taken by a file.
        std::fs::write(root.path().join("2026-11-06"), b"").unwrap();
        let refused = journal(&config(root.path(), false), 5);
        refused.record(EventDirection::In, "ping", None, Some(&json!({"n": 1})));
        assert_eq!(numbers(&refused.recent(5)), [1]);
    }

    #[test]
    fn keeps_no_audio_when_audio_is_off() {
        let root = tempfile::tempdir().unwrap();
        let recorder = SessionRecorder::new(&config(root.path(), false), "s", "", "2026-11-06T02:11:00.331Z");
        assert!(recorder.open_audio("x.ogg").file.is_none());
        assert!(recorder.save_audio("x.wav", vec![1]).is_none());
        assert!(recorder.dir.as_ref().unwrap().to_string_lossy().contains("_unknown_"));
    }
}
