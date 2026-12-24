//! Small pictures of the results that have a look of their own: a page, a connection's window, a widget, an app, a game,
//! a theme, a drawing no picture tool reads (docs/plans/task-threads.md, section 17). A phone cannot run eight pages in a
//! list, so the hub gives it a picture as it does of a photograph.
//!
//! **Who takes it.** Only a browser can draw a page, and the DuoWave app has one. While it runs it asks here what to take
//! (`next_shot`), opens a window nobody sees with the panel's own page `#/shot/<ticket>` (panel/src/results/shot.tsx),
//! waits until that page says it is drawn, and gives its picture back (`shot_taken`). A hub with no app, a server or a
//! station, takes none, and its results say nothing of a picture.
//!
//! **What the window may do.** It is not signed in as anybody. The ticket is changed for a key once; the key opens this
//! one version and, for a thing of the Workshop, its example, for as long as the picture is being taken.
//!
//! **Where it is kept.** Beside the versions, `DATA_DIR/results/<id>/small-<version>.jpg`: it goes when the result goes.
//! An empty file: there was nothing to look at, and nobody looks again.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use super::result_view::{look_of, small_of, Look};
use super::results::{name_in, Kept, Results, Version, PAGE, VERSIONS, WINDOW};
use super::works::made;
use crate::core::identity::principal::PrincipalKind;
use crate::core::identity::Principal;
use crate::utils::ids::random_hex;
use crate::utils::preview::{self, Taken};
use crate::utils::time::now_ms;

/// The window's width, CSS px: a phone's.
pub const WIDE: u32 = 390;
/// Its height, and the lowest picture of a thing that is lower than that: no wider a shape than a phone's tile, whose
/// sides would cut the letters otherwise.
pub const TALL: u32 = 520;
pub const LOW: u32 = 300;
/// A result still being changed is left alone this long, ms: an agent writes a page in several goes.
const QUIET_MS: u64 = 3_000;
/// A picture that did not come out is tried so many times while the hub runs.
const TRIES: u32 = 3;
/// The results looked through for one without a picture, the newest first.
const LOOKED: usize = 400;
/// What the key of the window begins with, in `Authorization: Bearer …`.
const KEY: &str = "shot-";

/// What the window's page says once it knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word {
    /// It is drawn, so many CSS px high.
    Drawn(u32),
    /// There is nothing to look at in it.
    Nothing,
    /// It could not be drawn now.
    Failed,
}

/// One picture being taken.
struct Open {
    ticket: String,
    /// What the ticket was changed for.
    key: Option<String>,
    result: String,
    version: u32,
    word: Option<Word>,
}

#[derive(Default)]
struct Now {
    /// Something changed since the results were last looked through.
    stale: bool,
    open: Option<Open>,
    missed: HashMap<(String, u32), u32>,
}

/// The state of the pictures being taken.
pub(super) struct Shots {
    now: Mutex<Now>,
    changed: Condvar,
}

impl Default for Shots {
    fn default() -> Shots {
        Shots { now: Mutex::new(Now { stale: true, ..Now::default() }), changed: Condvar::new() }
    }
}

impl Shots {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A result changed: there may be something to take.
    pub(super) fn wake(&self) {
        self.now().stale = true;
        self.changed.notify_all();
    }

    fn open<T>(&self, is: impl Fn(&Open) -> bool, with: impl FnOnce(&mut Open) -> T) -> Option<T> {
        self.now().open.as_mut().filter(|open| is(open)).map(with)
    }

    /// The picture is over, however it ended.
    fn close(&self, ticket: &str) -> Option<Open> {
        let mut now = self.now();
        now.stale = true;
        now.open.take_if(|open| open.ticket == ticket)
    }
}

/// Whether a result of this kind has a look only a browser can draw. A card and an answer are words, a branch and a
/// skill have no look, and a draft is not a thing yet.
fn has_look(kept: &Kept) -> bool {
    match kept.kind.as_str() {
        PAGE | WINDOW | made::WIDGET | made::GAME | made::THEME | made::APP => true,
        made::FILE => {
            let name = name_in(&kept.of.id);
            matches!(look_of(name), Look::Picture | Look::Pdf) && !small_of(name)
        }
        _ => false,
    }
}

impl Results {
    /// Where the picture of a version lies, made or not.
    fn shot_at(&self, id: &str, version: u32) -> Option<PathBuf> {
        self.folder(id, version).map(|folder| folder.with_file_name(format!("small-{version}.jpg")))
    }

    /// The picture of a version, once there is one.
    pub fn shot(&self, id: &str, version: u32) -> Option<PathBuf> {
        self.shot_at(id, version).filter(|file| std::fs::metadata(file).is_ok_and(|meta| meta.len() > 0))
    }

    /// The version holds something else now: its picture is of what was.
    pub(super) fn drop_shot(&self, id: &str, version: u32) {
        if let Some(file) = self.shot_at(id, version) {
            let _ = std::fs::remove_file(file);
        }
        let mut now = self.shots.now();
        now.missed.remove(&(id.to_string(), version));
        // One being taken this moment is of what was, too.
        now.open.take_if(|open| open.result == id && open.version == version);
    }

    /// The next picture to take: the ticket its window opens with. Waits for one, `most` at longest.
    pub fn next_shot(&self, most: Duration) -> Option<String> {
        let now = self.shots.now();
        let waited = self.shots.changed.wait_timeout_while(now, most, |now| !now.stale);
        let (mut now, _) = waited.unwrap_or_else(|poisoned| poisoned.into_inner());
        if !std::mem::take(&mut now.stale) {
            return None;
        }
        drop(now);
        let (kept, version) = self.without_shot()?;
        if now_ms().saturating_sub(version.at) < QUIET_MS {
            // Not yet: the results are looked through again a little later.
            std::thread::sleep(most.min(Duration::from_millis(QUIET_MS)));
            self.shots.wake();
            return None;
        }
        let ticket = random_hex(16);
        let (key, word) = (None, None);
        self.shots.now().open =
            Some(Open { ticket: ticket.clone(), key, result: kept.id, version: version.version, word });
        Some(ticket)
    }

    /// The newest result whose newest version has a look and no picture.
    fn without_shot(&self) -> Option<(Kept, Version)> {
        self.root()?;
        let missed = self.shots.now().missed.clone();
        self.lately(LOOKED).into_iter().filter(has_look).find_map(|kept| {
            let tried = missed.get(&(kept.id.clone(), kept.version)).copied().unwrap_or_default();
            if tried >= TRIES || self.shot_at(&kept.id, kept.version)?.exists() {
                return None;
            }
            let version = self.version(&kept.id, kept.version)?;
            Some((kept, version))
        })
    }

    /// Changes a ticket for the key of its window, once: what to draw, and the key.
    pub fn shot_opened(&self, ticket: &str) -> Option<(Kept, Version, String)> {
        let opened = |open: &mut Open| {
            let key = format!("{KEY}{}", random_hex(24));
            open.key = Some(key.clone());
            (open.result.clone(), open.version, key)
        };
        let (id, version, key) = self.shots.open(|open| open.ticket == ticket && open.key.is_none(), opened)?;
        Some((self.get(&id)?, self.version(&id, version)?, key))
    }

    /// The version a window's key opens.
    pub fn shot_of(&self, key: &str) -> Option<(Kept, Version)> {
        let (id, version) =
            self.shots.open(|open| open.key.as_deref() == Some(key), |open| (open.result.clone(), open.version))?;
        Some((self.get(&id)?, self.version(&id, version)?))
    }

    /// Who the window is for the Workshop: somebody who may look at the example of this one draft, and nothing else.
    pub fn shot_principal(&self, authorization: Option<&str>) -> Option<Principal> {
        let key = authorization?.strip_prefix("Bearer ")?.trim();
        let (kept, _) = key.starts_with(KEY).then(|| self.shot_of(key)).flatten()?;
        let grants = made::is_draft(&kept.kind).then(|| looks_at(&kept.of.id)).into_iter().collect();
        let (id, name) = ("shot".to_string(), "shot".to_string());
        Some(Principal { kind: PrincipalKind::ApiKey, id, name, role: None, grants, denies: Vec::new() })
    }

    /// The window's page says how it went.
    pub fn shot_said(&self, key: &str, word: Word) -> bool {
        let said = self.shots.open(|open| open.key.as_deref() == Some(key), |open| open.word = Some(word));
        self.shots.changed.notify_all();
        said.is_some()
    }

    /// Waits for that word, `most` at longest.
    pub fn shot_word(&self, ticket: &str, most: Duration) -> Word {
        let still = |now: &mut Now| now.open.as_ref().is_some_and(|open| open.ticket == ticket && open.word.is_none());
        let waited = self.shots.changed.wait_timeout_while(self.shots.now(), most, still);
        let (now, _) = waited.unwrap_or_else(|poisoned| poisoned.into_inner());
        now.open.as_ref().filter(|open| open.ticket == ticket).and_then(|open| open.word).unwrap_or(Word::Failed)
    }

    /// The window's picture, `tall` CSS px of it: kept, and everybody who sees the result is told.
    pub fn shot_taken(&self, ticket: &str, picture: Taken, tall: u32) -> Result<(), String> {
        let made = preview::of_window(picture, WIDE, tall.clamp(LOW, TALL));
        let made = made.inspect_err(|_| self.shot_missed(ticket))?;
        self.shot_kept(ticket, &made).ok_or_else(|| "the result is gone or changed".to_string())
    }

    /// There was nothing to look at: it is not opened again.
    pub fn shot_nothing(&self, ticket: &str) {
        self.shot_kept(ticket, &[]);
    }

    /// It did not come out: tried again, a few times.
    pub fn shot_missed(&self, ticket: &str) {
        if let Some(open) = self.shots.close(ticket) {
            *self.shots.now().missed.entry((open.result, open.version)).or_default() += 1;
        }
    }

    fn shot_kept(&self, ticket: &str, bytes: &[u8]) -> Option<()> {
        let open = self.shots.close(ticket)?;
        let kept = self.get(&open.result)?;
        let file = self.shot_at(&kept.id, open.version)?;
        let folder = file.parent()?;
        let new = folder.join(format!(".new-{}", random_hex(4)));
        let written = std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(&new, bytes))
            .and_then(|()| std::fs::rename(&new, &file));
        if let Err(error) = written {
            tracing::warn!(target: "results", "{}: its small picture is not kept: {error}", kept.id);
            let _ = std::fs::remove_file(&new);
            *self.shots.now().missed.entry((open.result, open.version)).or_default() += TRIES;
            return None;
        }
        // As many as there are versions.
        for old in 1..=open.version.saturating_sub(VERSIONS as u32) {
            self.shot_at(&kept.id, old).map(std::fs::remove_file);
        }
        if !bytes.is_empty() {
            self.changed(&kept);
        }
        Some(())
    }
}

/// The right to look at one draft's example.
pub fn looks_at(draft: &str) -> String {
    format!("shot:{draft}")
}
