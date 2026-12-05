//! The recorded meetings on this computer: one folder each under `<data>/meetings/` — the two tracks, the transcript,
//! the notes (the hearing core's `checkpoints`) — and the hearing core's index of them in `meetings/meetings.sqlite`,
//! a database of its own, never the gateway's. DuoWave adds one file to a folder: `owner`, whose the meeting is in
//! the home's search (search.rs).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use chrono::Local;
use duowave_meetings::checkpoints::{self, Recorded};
use duowave_meetings::meeting_index::{Index, IndexError, Listed};
use duowave_meetings::summaries::Summary;

use crate::search::HOUSEHOLD;

/// The index's file in the meetings' folder.
const INDEX_FILE: &str = "meetings.sqlite";
/// Whose a meeting is: a person's id, or the home's.
const OWNER_FILE: &str = "owner";

/// The meetings' folder and their index.
pub struct Library {
    root: PathBuf,
    index: Mutex<Index>,
}

/// Why the meetings cannot be read or kept.
#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error(transparent)]
    Index(#[from] IndexError),
    #[error(transparent)]
    Folder(#[from] checkpoints::FolderError),
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl Library {
    /// Opens the meetings under `root`, made when missing.
    pub fn open(root: &Path) -> Result<Library, LibraryError> {
        fs::create_dir_all(root)?;
        let index = Index::open(&root.join(INDEX_FILE))?;
        Ok(Library { root: root.to_path_buf(), index: Mutex::new(index) })
    }

    /// The meetings' folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A new meeting's folder: its local start, to the minute, and a number when that is taken. Not made here: the
    /// hearing core makes it.
    pub fn new_folder(&self) -> PathBuf {
        let name = Local::now().format("%Y-%m-%d %H.%M").to_string();
        let mut folder = self.root.join(&name);
        let mut more = 2;
        while folder.exists() {
            folder = self.root.join(format!("{name} ({more})"));
            more += 1;
        }
        folder
    }

    /// Meetings a stop cut short (the app closed, the computer went down) come back from their checkpoints, and
    /// finished folders the index does not know yet are put in it. Gives what came back or in.
    pub fn settle(&self) -> Vec<Recorded> {
        let Ok(entries) = fs::read_dir(&self.root) else { return Vec::new() };
        let known: Vec<PathBuf> = self.list().into_iter().map(|listed| listed.folder).collect();
        let mut settled = Vec::new();
        for entry in entries.flatten() {
            let folder = entry.path();
            if !folder.join(checkpoints::MEETING_FILE).is_file() {
                continue;
            }
            let recorded = match checkpoints::needs_restore(&folder) {
                Ok(true) => checkpoints::restore(&folder),
                Ok(false) if known.contains(&folder) => continue,
                Ok(false) => checkpoints::read(&folder),
                Err(error) => Err(error),
            };
            match recorded {
                Ok(recorded) => match self.put(&recorded) {
                    Ok(()) => settled.push(recorded),
                    Err(error) => tracing::warn!(target: "meetings", "a meeting is not in the list: {error}"),
                },
                Err(error) => tracing::warn!(target: "meetings", "a meeting's folder cannot be read: {error}"),
            }
        }
        settled
    }

    pub fn put(&self, recorded: &Recorded) -> Result<(), LibraryError> {
        Ok(self.index().put(recorded)?)
    }

    pub fn list(&self) -> Vec<Listed> {
        self.index().list().unwrap_or_else(|error| {
            tracing::warn!(target: "meetings", "the list of meetings cannot be read: {error}");
            Vec::new()
        })
    }

    pub fn get(&self, id: &str) -> Option<Recorded> {
        self.index().get(id).unwrap_or_else(|error| {
            tracing::warn!(target: "meetings", "a meeting cannot be read: {error}");
            None
        })
    }

    /// Keeps a meeting's notes in its folder and in the index.
    pub fn set_summary(&self, recorded: &Recorded, summary: &Summary) -> Result<(), LibraryError> {
        checkpoints::save_summary(&recorded.folder, summary)?;
        self.index().set_summary(&recorded.info.id, summary)?;
        Ok(())
    }

    /// Removes a meeting: out of the index, and its folder with the sound. False when there was no such meeting.
    pub fn delete(&self, id: &str) -> Result<bool, LibraryError> {
        let Some(recorded) = self.get(id) else { return Ok(false) };
        self.index().delete(id)?;
        // Only a folder inside ours goes: the index keeps paths, and a path from elsewhere is never removed.
        if recorded.folder.starts_with(&self.root) && recorded.folder != self.root {
            match fs::remove_dir_all(&recorded.folder) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(true)
    }

    /// Whose a meeting is: the person who recorded it, or the home's.
    pub fn owner(folder: &Path) -> String {
        fs::read_to_string(folder.join(OWNER_FILE))
            .ok()
            .map(|owner| owner.trim().to_string())
            .filter(|owner| !owner.is_empty())
            .unwrap_or_else(|| HOUSEHOLD.to_string())
    }

    pub fn set_owner(folder: &Path, owner: &str) {
        if let Err(error) = fs::write(folder.join(OWNER_FILE), owner) {
            tracing::warn!(target: "meetings", "a meeting's owner is not kept: {error}");
        }
    }

    fn index(&self) -> MutexGuard<'_, Index> {
        self.index.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
