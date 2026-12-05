// Adapted from Meetily (https://github.com/Zackriya-Solutions/meetily), frontend/src-tauri/src/audio/incremental_saver.rs. MIT License, Copyright (c) 2024 Zackriya Solutions; the license text is in THIRD_PARTY.md.

//! A meeting's folder, saved while the meeting goes: Meetily's checkpoints, so a crash loses at most the last
//! [`crate::meeting::Settings::checkpoint_every`] (30 s). Meetily encodes each 30 s into a file of its own and joins
//! them with ffmpeg at the end; here each track is one Ogg Opus file that grows by whole pages at every checkpoint,
//! so there is nothing to join and a file cut by a crash plays as it is.
//!
//! The folder is the program's to choose; in it:
//! - `meeting.json`: the meeting's id, start, end, language and [`State`]: `recording` until it ends properly
//!   (`finished`), `cut` once a meeting cut by a crash was restored;
//! - `you.opus`, `others.opus`: the two tracks;
//! - `transcript.jsonl`: the segments, a line each. While recording, as they were recognised; once the meeting is
//!   over, by time and with the echo taken out;
//! - `summary.md`: the notes, once written ([`save_summary`]).
//!
//! At a checkpoint the pages made since the last one and the new transcript lines are written and synced; until then
//! they wait in memory, so the disk is woken twice a minute rather than at every packet.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, TimeDelta};
use serde::{Deserialize, Serialize};

use crate::echo::{self, EchoRule};
use crate::ogg::stream::{self, OpusWriter};
use crate::summaries::Summary;
use crate::transcript::{Transcript, Who};

/// The meeting's card.
pub const MEETING_FILE: &str = "meeting.json";
/// The transcript, a segment a line.
pub const TRANSCRIPT_FILE: &str = "transcript.jsonl";
/// The notes.
pub const SUMMARY_FILE: &str = "summary.md";

/// A track's file.
pub fn sound_file(who: Who) -> &'static str {
    match who {
        Who::You => "you.opus",
        Who::Others => "others.opus",
    }
}

/// How a meeting ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Still recording, or cut by a crash and not restored yet.
    Recording,
    /// Ended properly.
    Finished,
    /// Cut by a crash, and restored from its checkpoints.
    Cut,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Recording => "recording",
            State::Finished => "finished",
            State::Cut => "cut",
        }
    }

    pub fn parse(name: &str) -> Option<State> {
        match name {
            "recording" => Some(State::Recording),
            "finished" => Some(State::Finished),
            "cut" => Some(State::Cut),
            _ => None,
        }
    }
}

/// `meeting.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingInfo {
    pub id: String,
    /// When the recording was opened, in the person's time zone: zero on the meeting's clock.
    pub started: DateTime<FixedOffset>,
    /// When it ended: the finish, or for a cut meeting its start and its length.
    #[serde(default)]
    pub ended: Option<DateTime<FixedOffset>>,
    /// The meeting's language: the person's choice, else the one most of the transcript is in.
    #[serde(default)]
    pub language: Option<String>,
    pub state: State,
    /// The longer track's length, once the meeting is over.
    #[serde(default)]
    pub length_ms: u64,
    /// The template of the notes in `summary.md`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_template: Option<String>,
}

/// What a meeting left: its folder, its card, its transcript and its notes. [`crate::meeting::Meeting::finish`],
/// [`restore`] and [`read`] give it; the index keeps it ([`crate::meeting_index::Index::put`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub folder: PathBuf,
    pub info: MeetingInfo,
    pub transcript: Transcript,
    pub summary: Option<Summary>,
}

/// Why a meeting's folder could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FolderError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{MEETING_FILE}: {0}")]
    Json(#[from] serde_json::Error),
}

/// A file written at its end only, and only whole: a write that fails is cut off again, so the next try puts whole
/// pages after whole pages.
struct Appender {
    file: File,
    len: u64,
}

impl Appender {
    fn create(path: &Path) -> io::Result<Appender> {
        Ok(Appender { file: OpenOptions::new().write(true).create_new(true).open(path)?, len: 0 })
    }

    fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        match self.file.write_all(bytes).and_then(|()| self.file.sync_data()) {
            Ok(()) => {
                self.len += bytes.len() as u64;
                Ok(())
            }
            Err(error) => {
                let _ = self.file.set_len(self.len);
                let _ = self.file.seek(SeekFrom::Start(self.len));
                Err(error)
            }
        }
    }
}

/// A file replaced whole: written beside it, synced, then renamed over it.
fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let temporary = path.with_file_name(name);
    let mut file = File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

fn write_info(folder: &Path, info: &MeetingInfo) -> io::Result<()> {
    write_atomically(&folder.join(MEETING_FILE), &serde_json::to_vec_pretty(info).map_err(io::Error::other)?)
}

/// The end of a meeting: its transcript in its final order, then its card.
pub(crate) fn write_final(folder: &Path, info: &MeetingInfo, transcript: &Transcript) -> io::Result<()> {
    write_atomically(&folder.join(TRANSCRIPT_FILE), &transcript.to_jsonl())?;
    write_info(folder, info)
}

/// A track's stream number: from the meeting's id and the track, so the two differ (FNV-1a).
fn serial(id: &str, who: Who) -> u32 {
    id.bytes()
        .chain(who.as_str().bytes())
        .fold(0x811c_9dc5, |hash: u32, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// A track while it records.
struct Track {
    stream: Option<OpusWriter>,
    file: Appender,
    /// Pages a failed checkpoint could not write; the next one tries again.
    unwritten: Vec<u8>,
}

impl Track {
    fn write(&mut self, pages: Vec<u8>) -> io::Result<()> {
        self.unwritten.extend(pages);
        self.file.append(&self.unwritten)?;
        self.unwritten.clear();
        Ok(())
    }
}

/// The folder's writer while the meeting goes: the two tracks and the transcript's lines, written at checkpoints.
pub(crate) struct Recorder {
    tracks: [Track; 2],
    transcript: Appender,
    /// Lines not written yet.
    lines: Vec<u8>,
}

fn codec(error: crate::ogg::opus::OpusError) -> io::Error {
    io::Error::other(format!("opus: {error}"))
}

impl Recorder {
    /// Opens a meeting's folder: the tracks with their headers on disk at once, an empty transcript, then
    /// `meeting.json`. A folder that already holds a meeting is refused (`AlreadyExists`).
    pub(crate) fn create(folder: &Path, info: &MeetingInfo, bitrate: u32) -> io::Result<Recorder> {
        fs::create_dir_all(folder)?;
        if folder.join(MEETING_FILE).exists() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{}: a meeting", folder.display())));
        }
        let track = |who: Who| -> io::Result<Track> {
            let mut stream = OpusWriter::new(serial(&info.id, who), bitrate).map_err(codec)?;
            let mut track =
                Track { file: Appender::create(&folder.join(sound_file(who)))?, unwritten: Vec::new(), stream: None };
            track.write(stream.take())?;
            track.stream = Some(stream);
            Ok(track)
        };
        let tracks = [track(Who::You)?, track(Who::Others)?];
        let transcript = Appender::create(&folder.join(TRANSCRIPT_FILE))?;
        write_info(folder, info)?;
        Ok(Recorder { tracks, transcript, lines: Vec::new() })
    }

    /// A track's sound, next on its track.
    pub(crate) fn push(&mut self, who: Who, pcm: &[i16]) -> io::Result<()> {
        match &mut self.tracks[who.index()].stream {
            Some(stream) => stream.push(pcm).map_err(codec),
            None => Ok(()),
        }
    }

    /// Transcript lines for the next checkpoint.
    pub(crate) fn lines(&mut self, lines: Vec<u8>) {
        self.lines.extend(lines);
    }

    /// Writes and syncs what was made since the last checkpoint. What fails to be written waits for the next one;
    /// the first failure is the answer.
    pub(crate) fn checkpoint(&mut self) -> io::Result<()> {
        let mut result = Ok(());
        for track in &mut self.tracks {
            let pages = track.stream.as_mut().map(OpusWriter::take).unwrap_or_default();
            result = result.and(track.write(pages));
        }
        match self.transcript.append(&self.lines) {
            Ok(()) => self.lines.clear(),
            Err(error) => result = result.and(Err(error)),
        }
        result
    }

    /// Ends both tracks with their last pages and writes everything: the samples each track took.
    pub(crate) fn finish(&mut self) -> io::Result<[u64; 2]> {
        let mut taken = [0; 2];
        let mut result = Ok(());
        for (track, taken) in self.tracks.iter_mut().zip(&mut taken) {
            if let Some(stream) = track.stream.take() {
                *taken = stream.taken();
                result = result.and(stream.finish().map_err(codec).and_then(|pages| track.write(pages)));
            }
        }
        result.and(self.checkpoint()).map(|()| taken)
    }
}

/// A meeting's folder as it is on disk.
pub fn read(folder: &Path) -> Result<Recorded, FolderError> {
    let info: MeetingInfo = serde_json::from_slice(&fs::read(folder.join(MEETING_FILE))?)?;
    let transcript = match fs::read_to_string(folder.join(TRANSCRIPT_FILE)) {
        Ok(text) => Transcript::new(Transcript::read_lines(&text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Transcript::default(),
        Err(error) => return Err(error.into()),
    };
    let summary = match fs::read_to_string(folder.join(SUMMARY_FILE)) {
        Ok(text) => Some(Summary { template: info.summary_template.clone().unwrap_or_default(), text }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    Ok(Recorded { folder: folder.to_path_buf(), info, transcript, summary })
}

/// Whether a folder holds a meeting that did not end properly: one to [`restore`] when the program starts.
pub fn needs_restore(folder: &Path) -> Result<bool, FolderError> {
    let info: MeetingInfo = serde_json::from_slice(&fs::read(folder.join(MEETING_FILE))?)?;
    Ok(info.state == State::Recording)
}

/// A meeting cut by a crash, made whole from its checkpoints with the default echo rule: see [`restore_with`].
pub fn restore(folder: &Path) -> Result<Recorded, FolderError> {
    restore_with(folder, &EchoRule::default())
}

/// A meeting cut by a crash, made whole from its checkpoints: its transcript up to the last whole line, by time and
/// with the echo taken out; its length from the tracks' last whole pages, a page half written cut off; the meeting
/// marked [`State::Cut`], ended at its start plus its length. A meeting that already ended is read as it is. Call it
/// only for a folder no meeting is recording into (when the program starts).
pub fn restore_with(folder: &Path, rule: &EchoRule) -> Result<Recorded, FolderError> {
    let recorded = read(folder)?;
    if recorded.info.state != State::Recording {
        return Ok(recorded);
    }
    let mut length_ms = 0u64;
    for who in Who::BOTH {
        let path = folder.join(sound_file(who));
        match stream::inspect(&path) {
            Ok(track) => {
                if track.good < track.size {
                    OpenOptions::new().write(true).open(&path)?.set_len(track.good)?;
                }
                length_ms = length_ms.max(track.length.as_millis() as u64);
            }
            Err(error) => tracing::warn!(target: "meetings", "{}: {error}", path.display()),
        }
    }
    let transcript = Transcript::new(echo::clean(&recorded.transcript.segments, rule));
    length_ms = length_ms.max(transcript.end_ms());
    let started = recorded.info.started;
    let info = MeetingInfo {
        ended: Some(started + TimeDelta::milliseconds(i64::try_from(length_ms).unwrap_or(i64::MAX))),
        language: recorded.info.language.clone().or_else(|| transcript.language()),
        state: State::Cut,
        length_ms,
        ..recorded.info
    };
    write_final(folder, &info, &transcript)?;
    Ok(Recorded { folder: folder.to_path_buf(), info, transcript, summary: recorded.summary })
}

/// Keeps a meeting's notes in its folder: `summary.md`, and their template in `meeting.json`.
pub fn save_summary(folder: &Path, summary: &Summary) -> Result<(), FolderError> {
    let mut info: MeetingInfo = serde_json::from_slice(&fs::read(folder.join(MEETING_FILE))?)?;
    write_atomically(&folder.join(SUMMARY_FILE), summary.text.as_bytes())?;
    info.summary_template = Some(summary.template.clone());
    write_info(folder, &info)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chrono::TimeZone;

    use super::*;
    use crate::ogg::stream::tests::tone;
    use crate::transcript::Segment;

    pub(crate) fn info(id: &str) -> MeetingInfo {
        MeetingInfo {
            id: id.into(),
            started: FixedOffset::east_opt(3 * 3600).unwrap().with_ymd_and_hms(2026, 12, 4, 10, 0, 0).unwrap(),
            ended: None,
            language: None,
            state: State::Recording,
            length_ms: 0,
            summary_template: None,
        }
    }

    fn segment(id: u32, who: Who, start_ms: u64, text: &str) -> Segment {
        Segment {
            id,
            who,
            start_ms,
            end_ms: start_ms + 1_000,
            text: text.into(),
            words: Vec::new(),
            language: Some("en".into()),
        }
    }

    #[test]
    fn a_meeting_cut_by_a_crash_comes_back_as_far_as_its_last_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("2026-12-04 10-00");
        let mut recorder = Recorder::create(&folder, &info("cut"), 24_000).unwrap();
        recorder.push(Who::You, &tone(300.0, 2_000, 8_000.0)).unwrap();
        recorder.push(Who::Others, &tone(500.0, 4_000, 8_000.0)).unwrap();
        recorder.lines(segment(0, Who::Others, 500, "the others").line());
        recorder.lines(segment(1, Who::You, 520, "the others").line()); // the echo
        recorder.lines(segment(2, Who::You, 2_500, "mine").line());
        recorder.checkpoint().unwrap();
        // After the checkpoint: sound and a line that only memory held, then the crash.
        recorder.push(Who::Others, &tone(500.0, 10_000, 8_000.0)).unwrap();
        recorder.lines(segment(3, Who::Others, 6_000, "lost").line());
        drop(recorder);
        // And a line the crash cut in the middle.
        let mut transcript = OpenOptions::new().append(true).open(folder.join(TRANSCRIPT_FILE)).unwrap();
        transcript.write_all(br#"{"id":4,"who":"you","sta"#).unwrap();

        assert!(needs_restore(&folder).unwrap());
        let restored = restore(&folder).unwrap();
        assert_eq!(restored.info.state, State::Cut);
        let texts: Vec<&str> = restored.transcript.segments.iter().map(|segment| segment.text.as_str()).collect();
        assert_eq!(texts, ["the others", "mine"], "up to the checkpoint, the echo taken out");
        // The others' track had 4 s at the checkpoint: 200 whole packets less the encoder's lookahead.
        assert_eq!(restored.info.length_ms, 3_993);
        assert_eq!(restored.info.ended, Some(restored.info.started + TimeDelta::milliseconds(3_993)));
        assert_eq!(restored.info.language.as_deref(), Some("en"));
        assert!(!needs_restore(&folder).unwrap());
        assert_eq!(read(&folder).unwrap(), restored, "what restore gives is what the folder now holds");
        assert_eq!(restore(&folder).unwrap(), restored, "a restored meeting is read as it is");
        for who in Who::BOTH {
            let track = stream::inspect(&folder.join(sound_file(who))).unwrap();
            assert_eq!(track.good, track.size);
            assert!(!track.ended);
        }
    }

    #[test]
    fn a_half_written_page_is_cut_off_and_the_track_plays() {
        let dir = tempfile::tempdir().unwrap();
        let mut recorder = Recorder::create(dir.path(), &info("half"), 24_000).unwrap();
        recorder.push(Who::You, &tone(300.0, 1_500, 8_000.0)).unwrap();
        recorder.checkpoint().unwrap();
        drop(recorder);
        let path = dir.path().join(sound_file(Who::You));
        let whole = fs::metadata(&path).unwrap().len();
        OpenOptions::new().append(true).open(&path).unwrap().write_all(b"OggS\0\0half a page").unwrap();
        let restored = restore(dir.path()).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), whole);
        assert_eq!(restored.info.length_ms, 1_493);
        assert_eq!(stream::decode(&path).unwrap().len(), 75 * 320 - 104);
        assert!(restored.transcript.is_empty());
    }

    #[test]
    fn a_finished_meeting_ends_its_tracks_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let mut recorder = Recorder::create(folder, &info("done"), 24_000).unwrap();
        recorder.push(Who::You, &tone(300.0, 1_234, 8_000.0)).unwrap();
        recorder.lines(segment(0, Who::You, 100, "raw").line());
        let taken = recorder.finish().unwrap();
        assert_eq!(taken, [1_234 * 16, 0]);
        let transcript = Transcript::new(vec![segment(0, Who::You, 100, "final")]);
        let finished = MeetingInfo { state: State::Finished, length_ms: 1_234, ..info("done") };
        write_final(folder, &finished, &transcript).unwrap();

        let read = read(folder).unwrap();
        assert_eq!((read.info, read.transcript, read.summary), (finished, transcript, None));
        assert!(!needs_restore(folder).unwrap());
        let you = stream::inspect(&folder.join("you.opus")).unwrap();
        assert!(you.ended);
        assert_eq!(you.length, Duration::from_millis(1_234));
        assert!(stream::inspect(&folder.join("others.opus")).unwrap().ended, "a track with no sound ends too");
        assert_eq!(
            Recorder::create(folder, &info("again"), 24_000).err().map(|error| error.kind()),
            Some(io::ErrorKind::AlreadyExists),
            "one meeting to a folder"
        );
    }

    #[test]
    fn the_notes_are_kept_beside_the_meeting() {
        let dir = tempfile::tempdir().unwrap();
        let mut recorder = Recorder::create(dir.path(), &info("notes"), 24_000).unwrap();
        recorder.finish().unwrap();
        let summary = Summary { template: "standard_meeting".into(), text: "# Notes\n\nAll agreed.".into() };
        save_summary(dir.path(), &summary).unwrap();
        let read = read(dir.path()).unwrap();
        assert_eq!(read.summary, Some(summary));
        assert_eq!(read.info.summary_template.as_deref(), Some("standard_meeting"));
        assert_eq!(fs::read_to_string(dir.path().join(SUMMARY_FILE)).unwrap(), "# Notes\n\nAll agreed.");
    }
}
