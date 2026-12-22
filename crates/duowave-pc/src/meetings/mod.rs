//! Call notes («Встречи», docs/plans/hearing-core-and-apps.md, stage 3): a meeting or a call recorded on this computer —
//! the microphone as «Вы», what the computer plays as «Собеседники» — recognised while it goes, kept with its sound and
//! its transcript, and its notes written by «Мышление» after a template. The heart is the hearing core's
//! `duowave-meetings`. Here is DuoWave's part: this computer's setting, what hears (dictation's hearing.rs), the app's
//! ears through a port (port.rs), the list in a database of its own (library.rs), the notes by «Мышление» (notes.rs), the
//! home's search (search.rs), the routes and the page's stream (routes.rs).
//!
//! - **Only the person starts it:** a meeting is recorded after «Записать встречу» on this computer's page, and until
//!   «Остановить» the page says so.
//! - **The words stay on this computer:** the transcript is kept here, and the page hears it on a stream of this
//!   computer only. It reaches «Мышление»'s model only for the notes, when the person asks for them or turned on «Заметки
//!   сразу после встречи»; the page names the model first. The home's search has it for the person who recorded it.
//! - **Nothing is lost:** the hearing core makes the recording safe every 30 seconds; a meeting a stop cut short comes
//!   back at the next start (library.rs, `settle`).
//! - The journal gets «meeting: 42 min, 310 lines» — never the words.

pub mod library;
pub mod notes;
pub mod port;
pub mod routes;
pub mod search;

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use duowave_hearing::vad::vad_engine::VadEngine;
use duowave_meetings::checkpoints::Recorded;
use duowave_meetings::meeting::{self, Event, Inlet, Meeting, MeetingError};
use duowave_meetings::summaries::{self, Summarizer, Summary};
use duowave_meetings::transcript::{Segment, Who};
use serde::Serialize;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

use self::library::{Library, LibraryError};
use self::notes::NotesWriter;
use self::port::{MeetingsPort, Recording};
use crate::dictation::hearing::{Deaf, Hearings};
use crate::search::HOUSEHOLD;
use crate::settings::definitions::{Meetings, MEETINGS};
use crate::settings::SettingsService;
use crate::storage::Db;

crate::route_needs!(Arc<MeetingsService>);

/// The meetings' folder under the gateway's data.
pub const FOLDER: &str = "meetings";
/// The longest the notes may take: a long meeting's transcript is a long read for a model.
const NOTES_FOR: Duration = Duration::from_secs(300);

/// A line of a meeting's transcript, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: u32,
    /// `you`, `others`.
    pub who: &'static str,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

impl From<&Segment> for Line {
    fn from(segment: &Segment) -> Line {
        Line {
            id: segment.id,
            who: segment.who.as_str(),
            start_ms: segment.start_ms,
            end_ms: segment.end_ms,
            text: segment.text.clone(),
        }
    }
}

/// What the page hears while a meeting goes and its notes are written (`GET /api/v1/meetings/events`, this computer
/// only).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Shown {
    /// A meeting started: when (ms on the wall clock, for the page's timer) and what hears it.
    #[serde(rename_all = "camelCase")]
    Started { id: String, started_ms: u64, microphone: String, fell_back: bool, system_sound: bool },
    /// A new line of the transcript.
    Line { line: Line },
    /// A line of «Вы» was the others' voice heard by the microphone: `kept` stands in its place, or none.
    Echo { id: u32, kept: Option<Line> },
    /// A piece could not be recognised: its sound is in the recording.
    #[serde(rename_all = "camelCase")]
    Missed { who: &'static str, start_ms: u64, end_ms: u64 },
    /// What was recorded up to here is safe on disk.
    #[serde(rename_all = "camelCase")]
    Saved { length_ms: u64 },
    /// The recording cannot be written (the disk is full): what was not written waits for the next try.
    SavingFailed { error: String },
    /// A track stopped by itself: an unplugged microphone.
    TrackFailed { who: &'static str, error: String },
    /// «Остановить»: the last pieces are being recognised.
    Finishing { pieces: usize },
    /// The meeting is saved and in the list.
    #[serde(rename_all = "camelCase")]
    Stopped { id: String, length_ms: u64, lines: usize },
    /// The meeting could not be saved.
    Failed { error: String },
    /// The notes of a meeting: `writing`, `done` or `failed`.
    Notes { id: String, state: &'static str, error: Option<String> },
}

/// Why a meeting does not start, stop, or get its notes.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// «Заметки встреч» is switched off (docs/plans/simpler-hub.md, H8).
    #[error("call notes are off")]
    Off,
    #[error("no app")]
    NoApp,
    #[error("no data folder")]
    NoFolder,
    #[error("nothing hears")]
    Deaf(Deaf),
    #[error("a meeting is recorded already")]
    Already,
    #[error("no meeting is recorded")]
    NotRecording,
    #[error("the microphone: {0}")]
    Microphone(String),
    #[error(transparent)]
    Meeting(#[from] MeetingError),
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error("no such meeting")]
    NotFound,
    #[error("the meeting is being recorded")]
    Recording,
    #[error("the meeting has no words")]
    Empty,
    #[error("no such template")]
    NoTemplate,
    #[error("nothing writes notes")]
    NoWriter,
    #[error("the notes are being written already")]
    Writing,
    #[error("the notes: {0}")]
    Notes(String),
}

/// The meeting being recorded.
struct Current {
    meeting: Meeting,
    recording: Box<dyn Recording>,
    /// When it started on the wall clock (ms), for the page's timer.
    started_ms: u64,
    /// A track that stopped by itself was said: the page hears it once.
    told: bool,
}

/// What the page shows of the meeting being recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recorder {
    pub id: String,
    pub started_ms: u64,
    pub microphone: String,
    pub fell_back: bool,
    pub system_sound: bool,
    /// Why what the computer plays is not recorded, when it was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub without_system_sound: Option<String>,
    /// The transcript so far.
    pub lines: Vec<Line>,
}

pub struct MeetingsService {
    settings: Arc<SettingsService>,
    db: Arc<Db>,
    /// `<data>/meetings`; none on a gateway that keeps no files.
    root: Option<PathBuf>,
    library: Mutex<Option<Arc<Library>>>,
    hearings: Mutex<Hearings>,
    vad: Arc<dyn VadEngine>,
    writer: Mutex<Option<Arc<dyn NotesWriter>>>,
    shown: broadcast::Sender<Shown>,
    current: Mutex<Option<Current>>,
    /// The live transcript of the meeting being recorded, for a page opened in the middle of it.
    lines: Arc<Mutex<Vec<Line>>>,
    /// The meetings whose notes are being written.
    writing: Mutex<HashSet<String>>,
    stopping: CancellationToken,
    port: Mutex<Option<Arc<dyn MeetingsPort>>>,
    me: Weak<MeetingsService>,
}

impl MeetingsService {
    pub fn new(
        settings: Arc<SettingsService>,
        db: Arc<Db>,
        data_dir: Option<PathBuf>,
        vad: Arc<dyn VadEngine>,
    ) -> Arc<MeetingsService> {
        Arc::new_cyclic(|me| MeetingsService {
            settings,
            db,
            root: data_dir.map(|data| data.join(FOLDER)),
            library: Mutex::new(None),
            hearings: Mutex::new(Hearings::default()),
            vad,
            writer: Mutex::new(None),
            shown: broadcast::channel(512).0,
            current: Mutex::new(None),
            lines: Arc::default(),
            writing: Mutex::new(HashSet::new()),
            stopping: CancellationToken::new(),
            port: Mutex::new(None),
            me: me.clone(),
        })
    }

    /// What can hear: this computer's recognition, the cloud once the gateway is built.
    pub fn set_hearings(&self, hearings: Hearings) {
        *lock(&self.hearings) = hearings;
    }

    pub fn hearings(&self) -> Hearings {
        lock(&self.hearings).clone()
    }

    /// What writes the notes: «Мышление», once the gateway is built.
    pub fn set_writer(&self, writer: Arc<dyn NotesWriter>) {
        *lock(&self.writer) = Some(writer);
    }

    pub fn writer(&self) -> Option<Arc<dyn NotesWriter>> {
        lock(&self.writer).clone()
    }

    /// The app's ears, when it gave them.
    pub fn port(&self) -> Option<Arc<dyn MeetingsPort>> {
        lock(&self.port).clone().or_else(port::port)
    }

    #[cfg(test)]
    fn use_port(&self, port: Arc<dyn MeetingsPort>) {
        *lock(&self.port) = Some(port);
    }

    /// The meetings on this computer, opened at the start.
    pub fn library(&self) -> Option<Arc<Library>> {
        lock(&self.library).clone()
    }

    /// The gateway starts: the meetings' folder opens, and a meeting a stop cut short comes back into the list and
    /// the search.
    pub fn start(&self) {
        let Some(root) = &self.root else { return };
        match Library::open(root) {
            Ok(library) => {
                let library = Arc::new(library);
                for recorded in library.settle() {
                    search::put(&self.db, &recorded);
                    tracing::info!(target: "meetings", "a meeting came back: {} min", minutes(recorded.info.length_ms));
                }
                *lock(&self.library) = Some(library);
            }
            Err(error) => tracing::warn!(target: "meetings", "the meetings' folder cannot be opened: {error}"),
        }
    }

    /// The gateway stops: a meeting being recorded stops where it is. Its folder keeps what was recorded, and the next
    /// start brings it back from its checkpoints.
    pub fn shutdown(&self) {
        self.stopping.cancel();
        if let Some(current) = lock(&self.current).take() {
            drop(current.recording);
            drop(current.meeting);
        }
    }

    pub fn settings(&self) -> Meetings {
        self.settings.get(&MEETINGS, None).unwrap_or_default()
    }

    pub fn save(&self, settings: &Meetings, actor: Option<crate::core::events::Actor>) -> Result<(), crate::ApiError> {
        self.settings.set(&MEETINGS, settings, actor)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Shown> {
        self.shown.subscribe()
    }

    fn show(&self, shown: Shown) {
        let _ = self.shown.send(shown);
    }

    /// The meeting being recorded, as the page shows it.
    pub fn recorder(&self) -> Option<Recorder> {
        let current = lock(&self.current);
        let current = current.as_ref()?;
        Some(Recorder {
            id: current.meeting.id().to_string(),
            started_ms: current.started_ms,
            microphone: current.recording.microphone(),
            fell_back: current.recording.fell_back(),
            system_sound: current.recording.system_sound(),
            without_system_sound: current.recording.without_system_sound(),
            lines: lock(&self.lines).clone(),
        })
    }

    pub fn recording(&self) -> bool {
        lock(&self.current).is_some()
    }

    /// The meetings whose notes are being written.
    pub fn writing(&self) -> HashSet<String> {
        lock(&self.writing).clone()
    }

    /// «Записать встречу»: the microphone and, when chosen and possible, what the computer plays, recognised while the
    /// meeting goes. `owner` is whose it is in the home's search: the person at the page, or the home.
    pub fn begin(&self, owner: Option<&str>) -> Result<Recorder, Problem> {
        let settings = self.settings();
        if !settings.on {
            return Err(Problem::Off);
        }
        let port = self.port().ok_or(Problem::NoApp)?;
        let library = self.library().ok_or(Problem::NoFolder)?;
        let chosen = self.hearings().choose(settings.hearing).map_err(Problem::Deaf)?;
        let mut current = lock(&self.current);
        if current.is_some() {
            return Err(Problem::Already);
        }
        // The devices open first, so a microphone that cannot open leaves no folder behind. Their first frames, before
        // the meeting is there to take them, are dropped: a few milliseconds.
        let inlet: Arc<Mutex<Option<Inlet>>> = Arc::default();
        let frames = {
            let inlet = Arc::clone(&inlet);
            Box::new(move |who: Who, pcm: &[i16], at: Duration| {
                if let Some(inlet) = lock(&inlet).as_ref() {
                    inlet.push(who, pcm, at);
                }
            })
        };
        let system_sound = settings.system_sound && port.system_sound().is_ok();
        let recording =
            port.record(settings.microphone.as_deref(), system_sound, frames).map_err(Problem::Microphone)?;
        let folder = library.new_folder();
        let (meeting, events) = Meeting::start(
            &folder,
            chosen.recognizer,
            self.vad.as_ref(),
            meeting::Settings { language: settings.language.clone(), ..meeting::Settings::default() },
        )?;
        Library::set_owner(&folder, owner.unwrap_or(HOUSEHOLD));
        *lock(&inlet) = Some(meeting.inlet());
        lock(&self.lines).clear();
        let started = Current { meeting, recording, started_ms: crate::utils::time::now_ms(), told: false };
        let shown = Shown::Started {
            id: started.meeting.id().to_string(),
            started_ms: started.started_ms,
            microphone: started.recording.microphone(),
            fell_back: started.recording.fell_back(),
            system_sound: started.recording.system_sound(),
        };
        tracing::info!(target: "meetings", "a meeting starts{}", if system_sound { ", with the computer's sound" } else { "" });
        *current = Some(started);
        drop(current);
        self.follow(events);
        self.show(shown);
        self.recorder().ok_or(Problem::NotRecording)
    }

    /// The meeting's events to the page, and its live transcript kept for a page that opens later.
    fn follow(&self, mut events: mpsc::UnboundedReceiver<Event>) {
        let me = self.me.clone();
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                let Some(service) = me.upgrade() else { return };
                let shown = match event {
                    Event::Segment(segment) => {
                        let line = Line::from(&segment);
                        lock(&service.lines).push(line.clone());
                        Shown::Line { line }
                    }
                    Event::Echo { id, kept } => {
                        let kept = kept.as_ref().map(Line::from);
                        let mut lines = lock(&service.lines);
                        match &kept {
                            Some(line) => {
                                lines.iter_mut().filter(|old| old.id == id).for_each(|old| *old = line.clone())
                            }
                            None => lines.retain(|old| old.id != id),
                        }
                        Shown::Echo { id, kept }
                    }
                    Event::NotRecognized { who, start_ms, end_ms, error } => {
                        tracing::warn!(target: "meetings", "a piece is not recognised: {error}");
                        Shown::Missed { who: who.as_str(), start_ms, end_ms }
                    }
                    Event::Checkpoint { length_ms } => {
                        if let Some(failed) = service.track_failed() {
                            service.show(failed);
                        }
                        Shown::Saved { length_ms }
                    }
                    Event::SavingFailed { error } => Shown::SavingFailed { error },
                    Event::Finishing { pieces } => Shown::Finishing { pieces },
                };
                service.show(shown);
            }
        });
    }

    /// A track that stopped by itself, said once.
    fn track_failed(&self) -> Option<Shown> {
        let mut current = lock(&self.current);
        let current = current.as_mut().filter(|current| !current.told)?;
        let (who, error) = current.recording.failed()?;
        current.told = true;
        tracing::warn!(target: "meetings", "a track stopped: {error}");
        Some(Shown::TrackFailed { who: who.as_str(), error })
    }

    /// «Остановить»: the devices close, the last pieces are recognised, the meeting is saved, listed and put in the
    /// search; with «Заметки сразу после встречи» its notes are written next.
    pub async fn end(&self) -> Result<Recorded, Problem> {
        let current = lock(&self.current).take().ok_or(Problem::NotRecording)?;
        let Current { meeting, recording, .. } = current;
        drop(recording);
        let recorded = match meeting.finish().await {
            Ok(recorded) => recorded,
            Err(error) => {
                self.show(Shown::Failed { error: error.to_string() });
                return Err(error.into());
            }
        };
        lock(&self.lines).clear();
        if let Some(library) = self.library() {
            library.put(&recorded)?;
        }
        search::put(&self.db, &recorded);
        tracing::info!(
            target: "meetings",
            "meeting: {} min, {} lines",
            minutes(recorded.info.length_ms),
            recorded.transcript.len()
        );
        self.show(Shown::Stopped {
            id: recorded.info.id.clone(),
            length_ms: recorded.info.length_ms,
            lines: recorded.transcript.len(),
        });
        let settings = self.settings();
        if settings.notes_at_end && !recorded.transcript.is_empty() && self.writer().is_some() {
            let me = self.me.clone();
            let id = recorded.info.id.clone();
            tokio::spawn(async move {
                if let Some(service) = me.upgrade() {
                    let _ = service.write_notes(&id, None).await;
                }
            });
        }
        Ok(recorded)
    }

    /// A meeting whole, from the list.
    pub fn meeting(&self, id: &str) -> Option<Recorded> {
        self.library()?.get(id)
    }

    /// Writes a meeting's notes after a template (none: the one in the settings) by «Мышление», keeps them, and puts them
    /// in the search.
    pub async fn write_notes(&self, id: &str, template: Option<&str>) -> Result<Summary, Problem> {
        let writer = self.writer().ok_or(Problem::NoWriter)?;
        let library = self.library().ok_or(Problem::NoFolder)?;
        let recorded = library.get(id).ok_or(Problem::NotFound)?;
        if recorded.transcript.is_empty() {
            return Err(Problem::Empty);
        }
        let settings = self.settings();
        let template = summaries::template(template.unwrap_or(&settings.template)).ok_or(Problem::NoTemplate)?;
        if !lock(&self.writing).insert(id.to_string()) {
            return Err(Problem::Writing);
        }
        self.show(Shown::Notes { id: id.to_string(), state: "writing", error: None });
        let cancel = self.stopping.child_token();
        let summarizer: &dyn Summarizer = &*writer;
        let written = tokio::time::timeout(
            NOTES_FOR,
            summaries::summarize(summarizer, &template, &recorded, settings.language.as_deref(), &cancel),
        )
        .await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("the model took too long")));
        lock(&self.writing).remove(id);
        let summary = match written {
            Ok(summary) => summary,
            Err(error) => {
                let error = error.to_string();
                tracing::warn!(target: "meetings", "a meeting's notes are not written: {error}");
                self.show(Shown::Notes { id: id.to_string(), state: "failed", error: Some(error.clone()) });
                return Err(Problem::Notes(error));
            }
        };
        library.set_summary(&recorded, &summary)?;
        let mut recorded = recorded;
        recorded.info.summary_template = Some(summary.template.clone());
        recorded.summary = Some(summary.clone());
        search::put(&self.db, &recorded);
        tracing::info!(target: "meetings", "a meeting's notes are written");
        self.show(Shown::Notes { id: id.to_string(), state: "done", error: None });
        Ok(summary)
    }

    /// Removes a meeting with its sound and its notes, and out of the search.
    pub fn delete(&self, id: &str) -> Result<(), Problem> {
        if lock(&self.current).as_ref().is_some_and(|current| current.meeting.id() == id) {
            return Err(Problem::Recording);
        }
        let library = self.library().ok_or(Problem::NoFolder)?;
        if !library.delete(id)? {
            return Err(Problem::NotFound);
        }
        search::remove(&self.db, id);
        tracing::info!(target: "meetings", "a meeting is removed");
        Ok(())
    }
}

/// Whole minutes, at least one for a meeting that had any length.
fn minutes(length_ms: u64) -> u64 {
    length_ms.div_ceil(60_000)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
