//! What a talk is about now (docs/plans/chat-attach.md, section 9): one memory for the chat, the voice and the marks.
//! A person sends a picture, asks about it, and asks again aloud: the second phrase is about the same picture, though
//! nothing of it came with the phrase.
//!
//! - **What it is.** The things of the last message with files or marks; what an answer or a run showed; the result the
//!   person has open when they speak. The last of them wins. It belongs to the talk (`TalkOf`), so typed and said words
//!   share it.
//! - **What a model gets.** With the first `SEEN_AGAIN` phrases after it, the pictures themselves: a picture, a film's
//!   frames, the places of the marks. Later the thing's name and the tool that looks at it again (`LOOK`). A turn
//!   answered twice, by the fast model and then by the smart one, is one phrase.
//! - **What it never opens.** A file of a folder closed to the model in the cloud stays closed, unless the person sent
//!   it here themselves (`Thing::open`). An app's private pictures are never what a talk is about: they are held
//!   nowhere.
//! - **In memory only.** After a restart the talk's lines name the files, and the tool still finds them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::attach::{AttachedFile, ChatFile, Content};
use super::layer::TalkLayer;
use super::origin::{About, Origin};
use super::result_view::{look_of, Look};
use super::search_sources::RESULTS;
use super::shown;
use super::windows;
use super::works::Work;
use crate::dialog::llm::LlmPicture;
use crate::dialog::{TalkKey, TalkOf};
use crate::utils::preview;
use crate::utils::time::now_ms;

/// The tool that gives the model a look at a thing again.
pub const LOOK: &str = "look_at";
/// The phrases after a thing that come with its pictures.
pub const SEEN_AGAIN: usize = 3;
/// The frames of the films of one phrase, shared between them.
pub const FRAMES: usize = 8;
/// An answer waits this long for a film's frames to be cut; the next one finds them kept.
pub const WAIT: std::time::Duration = std::time::Duration::from_secs(8);
/// The things one talk is about at once.
const THINGS: usize = 5;
/// The talks remembered.
const TALKS: usize = 64;

/// What the history keeps beside a question answered with its pictures: the answer stands though they are gone.
pub const WAS_SEEN: &str =
    "the pictures were before you when you answered this, and what you said of them stands; they \
are not repeated in this history";

/// For a model that got no frame of a film.
pub const FILM_UNSEEN: &str = "[The film itself did not reach you, only its name. What is said in it you can have by \
`look_at` with `hear`: true. If you are asked what is shown in it, say plainly that you do not see it, and do not \
guess.]";

/// Beside a film's frames.
pub const FRAMES_ONLY: &str =
    " A film is only its frames here: for what is said in it call `look_at` with `hear`: true.";

/// Beside the name of a recording of sound: its words are not read, they are heard.
pub const SOUND_HEARD: &str = "[A sound recording: what is said in it `look_at` gives you by the file's name.]";

/// A thing a talk is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thing {
    /// As the tools take it: `files/…`, `results:r-…`, `g-…`.
    pub name: String,
    /// As people call it.
    pub title: String,
    /// Where its bytes lie.
    pub file: PathBuf,
    /// The model may have it whatever its folder's tick says: the person sent it here, or a tool gave it.
    pub open: bool,
}

/// How a thing is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    Picture,
    Film,
    /// Read, not looked at: a text, a table, a sound, an archive.
    None,
}

/// How a file of this name is looked at.
pub fn sight_of(name: &str) -> Sight {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "mp4" | "mov" | "m4v" | "webm" | "mkv" | "avi" => Sight::Film,
        _ if preview::picture(name) => Sight::Picture,
        _ => Sight::None,
    }
}

/// Whether a file of this name is a recording of sound alone.
pub fn sound_of(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    let more = ["aac", "flac", "opus", "oga", "aif", "aiff", "caf", "m4b", "amr", "wma"];
    look_of(name) == Look::Sound || more.contains(&extension.as_str())
}

impl Thing {
    pub fn sight(&self) -> Sight {
        sight_of(&self.file.file_name().unwrap_or_default().to_string_lossy())
    }

    /// A sound: it is heard, not read.
    pub fn is_sound(&self) -> bool {
        sound_of(&self.file.file_name().unwrap_or_default().to_string_lossy())
    }

    fn same(&self, other: &Thing) -> bool {
        self.name == other.name && self.file == other.file
    }

    /// The thing in words: «the picture “cat.png” (files/home/Chat/cat.png)».
    pub fn words(&self) -> String {
        let what = match self.sight() {
            Sight::Picture => "the picture",
            Sight::Film => "the film",
            Sight::None if self.is_sound() => "the sound",
            Sight::None => "the file",
        };
        format!("{what} «{}» ({})", self.title, self.name)
    }

    /// Whether a model means this thing: by its name, its title or its file's own name.
    pub fn called(&self, name: &str) -> bool {
        let own = self.file.file_name().unwrap_or_default().to_string_lossy();
        self.name == name || self.title == name || own == name
    }

    /// The thing as a file that goes with a task.
    pub fn to_file(&self) -> ChatFile {
        ChatFile {
            name: self.title.clone(),
            place: self.name.clone(),
            address: self.name.clone(),
            path: self.file.clone(),
            at: now_ms(),
            open: self.open,
        }
    }

    pub fn of_file(file: &AttachedFile) -> Thing {
        Thing {
            name: file.address.clone(),
            title: file.name.clone(),
            file: file.path.clone(),
            open: file.content != Content::Withheld,
        }
    }
}

/// A picture for a model, and what it is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shot {
    /// The thing's title, and its name; both empty for a mark's place.
    pub of: String,
    pub name: String,
    pub what: What,
    pub picture: LlmPicture,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// The thing whole.
    Whole,
    /// A film's frame: its second, in hundredths, and the film's length.
    Frame { at: u64, long: Option<u64> },
    /// The place of a mark, by its number.
    Mark(u32),
}

/// A second of a film as people read it: «0:05», «1:02:07»; a part of one, «0:05.5», when it matters.
pub fn clock(hundredths: u64) -> String {
    let seconds = hundredths / 100;
    let part = (hundredths % 100) / 10;
    let part = if part == 0 { String::new() } else { format!(".{part}") };
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}{part}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}{part}"),
    }
}

/// Which picture is which, in words; none for one thing shown whole: there is nothing to tell apart.
pub fn order(shots: &[Shot]) -> Option<String> {
    if shots.is_empty() || (shots.len() == 1 && shots[0].what == What::Whole) {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    let mut at = 0;
    while at < shots.len() {
        let kind = |shot: &Shot| std::mem::discriminant(&shot.what);
        let alike = shots[at..].iter().take_while(|shot| shot.name == shots[at].name && kind(shot) == kind(&shots[at]));
        let run = &shots[at..at + alike.count()];
        let numbers = match run.len() {
            1 => format!("{}", at + 1),
            many => format!("{}–{}", at + 1, at + many),
        };
        let are = if run.len() == 1 { "is" } else { "are" };
        let of = &run[0].of;
        parts.push(match &run[0].what {
            What::Whole => format!("{numbers} {are} «{of}»"),
            What::Frame { long, .. } => {
                let seconds = run.iter().filter_map(|shot| match shot.what {
                    What::Frame { at, .. } => Some(clock(at)),
                    _ => None,
                });
                let long = long.map(|long| format!(", {} long,", clock(long))).unwrap_or_default();
                format!("{numbers} {are} of the film «{of}»{long} at {}", seconds.collect::<Vec<_>>().join(", "))
            }
            What::Mark(_) => {
                let marks = run.iter().filter_map(|shot| match shot.what {
                    What::Mark(n) => Some(n.to_string()),
                    _ => None,
                });
                format!("{numbers} {are} the place of the person's mark {}", marks.collect::<Vec<_>>().join(", "))
            }
        });
        at += run.len();
    }
    let film = shots.iter().any(|shot| matches!(shot.what, What::Frame { .. }));
    let film = if film { FRAMES_ONLY } else { "" };
    Some(format!("The pictures, in order: {}.{film}", parts.join("; ")))
}

/// What a talk is about, as it is kept.
#[derive(Debug, Clone, Default)]
struct Subject {
    things: Vec<Thing>,
    /// The marks it was last spoken of with, by their set.
    marks: Option<String>,
    /// When it came to be spoken of.
    at: u64,
    /// The phrases that had its pictures.
    had: Vec<String>,
}

/// What the talks are about now.
#[derive(Default)]
pub struct Subjects {
    kept: Mutex<HashMap<TalkOf, Subject>>,
}

impl Subjects {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<TalkOf, Subject>> {
        self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The talk is about these things from now on.
    fn set(&self, of: &TalkOf, things: Vec<Thing>, marks: Option<String>, now: u64) {
        if things.is_empty() {
            return;
        }
        let mut kept = self.lock();
        kept.retain(|_, subject| now.saturating_sub(subject.at) < windows::SUBJECT);
        if kept.len() >= TALKS && !kept.contains_key(of) {
            let oldest = kept.iter().min_by_key(|(_, subject)| subject.at).map(|(of, _)| of.clone());
            oldest.and_then(|oldest| kept.remove(&oldest));
        }
        let mut things = things;
        // Shown again by its name, a file the person sent here stays open to the model.
        if let Some(before) = kept.get(of) {
            for thing in things.iter_mut() {
                thing.open |= before.things.iter().any(|known| known.file == thing.file && known.open);
            }
        }
        things.truncate(THINGS);
        kept.insert(of.clone(), Subject { things, marks, at: now, had: Vec::new() });
    }

    /// A run brought these by itself: what the person spoke of just now stays beside them.
    fn join(&self, of: &TalkOf, things: Vec<Thing>, now: u64) {
        if things.is_empty() {
            return;
        }
        let just = windows::near(windows::Channel::Typed);
        let before = self.lock().get(of).filter(|subject| now.saturating_sub(subject.at) < just).cloned();
        let Subject { things: known, marks, .. } = before.unwrap_or_default();
        let mut all = things;
        for thing in known {
            if !all.iter().any(|new| new.same(&thing)) {
                all.push(thing);
            }
        }
        self.set(of, all, marks, now);
    }

    /// The person has this open as they speak: the talk is about it, unless it is already.
    fn point(&self, of: &TalkOf, thing: Thing, now: u64) {
        let known = self.lock().get(of).is_some_and(|subject| {
            subject.things.iter().any(|known| known.same(&thing)) && now.saturating_sub(subject.at) < windows::SIGHT
        });
        if !known {
            self.set(of, vec![thing], None, now);
        }
    }

    /// What the answer to a phrase has of it: the things, the marks, and whether their pictures go with it.
    fn take(&self, of: &TalkOf, phrase: Option<&str>, now: u64) -> Option<(Vec<Thing>, Option<String>, bool)> {
        let mut kept = self.lock();
        let subject = kept.get_mut(of)?;
        let age = now.saturating_sub(subject.at);
        if age >= windows::SUBJECT {
            kept.remove(of);
            return None;
        }
        let again = phrase.is_some_and(|phrase| subject.had.iter().any(|had| had == phrase));
        let seen = again || (subject.had.len() < SEEN_AGAIN && age < windows::SIGHT);
        if seen && !again {
            subject.had.push(phrase.unwrap_or_default().to_string());
        }
        Some((subject.things.clone(), subject.marks.clone(), seen))
    }

    fn forget(&self, of: &TalkOf) {
        self.lock().remove(of);
    }
}

/// What an answer gets of the thing its talk is about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Before {
    /// After the person's words.
    pub words: String,
    pub pictures: Vec<LlmPicture>,
}

/// Where the dialog takes it from: a talk's key, the phrase's origin, whether the model sees pictures.
pub type SubjectSource =
    Arc<dyn Fn(&TalkKey, Option<&Origin>, bool) -> futures::future::BoxFuture<'static, Option<Before>> + Send + Sync>;

impl TalkLayer {
    /// The talk is about the files and the marks of this message now.
    pub(super) fn spoken_of(&self, key: &TalkKey, files: &[AttachedFile], origin: &Origin) {
        let mut things: Vec<Thing> = files.iter().map(Thing::of_file).collect();
        for about in origin.marks.iter().flat_map(|marks| &marks.on) {
            let thing = self.thing_about(about).filter(|thing| things.iter().all(|known| !known.same(thing)));
            things.extend(thing);
        }
        let marks = origin.marks.as_ref().map(|marks| marks.set.clone());
        for key in key.kept_in() {
            self.subjects.set(&key.of, things.clone(), marks.clone(), now_ms());
        }
    }

    /// The talk is about what was shown in it now.
    pub(super) fn shown_now(&self, of: &TalkOf, things: &[shown::Thing]) {
        let things = things.iter().filter_map(|thing| self.thing_shown(thing)).collect();
        self.subjects.set(of, things, None, now_ms());
    }

    /// A run ended: its talks are about what it leaves to be looked at.
    pub(super) fn left_by(&self, work: &Work) {
        let Some(results) = self.results() else { return };
        let versions = results.of_works(std::slice::from_ref(&work.id));
        let things = versions.iter().filter_map(|version| {
            let about = About { result: version.result.clone(), version: version.version, place: None, words: None };
            self.thing_about(&about).filter(|thing| thing.sight() != Sight::None)
        });
        let things: Vec<Thing> = things.collect();
        for of in [self.talk_of(&Origin { task: None, ..work.origin.clone() }), TalkOf::Task(work.task.clone())] {
            self.subjects.join(&of, things.clone(), now_ms());
        }
    }

    /// The model looked at these again: the next phrases are about them.
    pub fn looked_at(&self, origin: &Origin, things: Vec<Thing>) {
        let of = self.talk_of(origin);
        self.subjects.set(&of, things, None, now_ms());
        self.subjects.take(&of, origin.turn.as_deref(), now_ms());
    }

    pub(crate) fn subject_over(&self, key: &TalkKey) {
        self.subjects.forget(&key.of);
    }

    /// The things the phrases of this talk are about now, for who gives a task: a file goes with it by its name.
    pub fn about_now(&self, of: &TalkOf) -> Vec<Thing> {
        let kept = self.subjects.lock();
        let subject = kept.get(of).filter(|subject| now_ms().saturating_sub(subject.at) < windows::SUBJECT);
        subject.map(|subject| subject.things.clone()).unwrap_or_default()
    }

    /// A result's file at a version.
    fn thing_about(&self, about: &About) -> Option<Thing> {
        let results = self.results()?;
        let known = results.get(&about.result).filter(|known| known.removed_at.is_none())?;
        let file = results.file_of(&known, &results.version(&known.id, about.version)?)?;
        let open = self.sent_here(&known.of.id);
        Some(Thing { name: format!("{RESULTS}:{}", known.id), title: known.title, file, open })
    }

    pub fn thing_shown(&self, thing: &shown::Thing) -> Option<Thing> {
        match thing {
            shown::Thing::Piece { id, title } => {
                let chat = self.chat()?;
                let given = chat.given()?;
                let piece = given.get(id)?;
                let title = title.clone().unwrap_or_else(|| piece.name.clone());
                Some(Thing { name: piece.id.clone(), title, file: given.file(&piece)?, open: true })
            }
            shown::Thing::Result { id } => {
                let version = self.results()?.get(id)?.version;
                self.thing_about(&About { result: id.clone(), version, place: None, words: None })
            }
            shown::Thing::File { address, .. } => {
                let file = self.results()?.place_of(address)?;
                let title = file.file_name()?.to_string_lossy().to_string();
                Some(Thing { name: address.clone(), title, file, open: self.sent_here(address) })
            }
        }
    }

    /// Whether the person sent the file of this address in a chat for the model to have: with a phrase being answered
    /// now too, whose line the chat gets once its answer ends.
    pub fn sent_here(&self, address: &str) -> bool {
        self.sent_now(address) || self.chat().is_some_and(|chat| chat.sent_open(address))
    }

    /// Whether the chat's model may have a thing now: open to it, or in a folder that is.
    pub fn may_have(&self, thing: &Thing) -> bool {
        let files = || self.chat()?.files();
        thing.open || files().is_some_and(|files| files.may_read(&thing.file))
    }

    /// Whether a thing may go to a hearing in a cloud: open to the chat's model, or in a folder open to clouds.
    pub fn may_leave(&self, thing: &Thing) -> bool {
        let files = || self.chat()?.files();
        thing.open || files().is_some_and(|files| files.may_leave(&thing.file))
    }

    /// The pictures of these things for a model that sees, those that could be had; `at`: seconds of the films asked
    /// for, none — evenly over them. Reads and draws files: never on an async worker.
    pub fn shots_of(&self, things: &[Thing], at: &[f64], frames: usize) -> Vec<Shot> {
        let seen: Vec<&Thing> = things.iter().filter(|thing| self.may_have(thing)).collect();
        let films = seen.iter().filter(|thing| thing.sight() == Sight::Film).count().max(1);
        let each = (frames / films).max(2);
        let mut shots = Vec::new();
        for thing in seen {
            let (of, name) = (thing.title.clone(), thing.name.clone());
            match thing.sight() {
                Sight::Picture => match preview::for_model(&thing.file) {
                    Ok(bytes) => shots.push(Shot { of, name, what: What::Whole, picture: LlmPicture::jpeg(bytes) }),
                    Err(error) => tracing::warn!(target: "talk", "a picture does not go to the model: {error}"),
                },
                Sight::Film => {
                    let Some(files) = self.chat().and_then(|chat| chat.files()) else { continue };
                    let film = files.film(&thing.file, at, each);
                    let hundredths = |seconds: f64| (seconds.max(0.0) * 100.0).round() as u64;
                    let long = film.seconds.map(hundredths);
                    shots.extend(film.frames.into_iter().map(|(at, jpeg)| {
                        let what = What::Frame { at: hundredths(at), long };
                        Shot { of: of.clone(), name: name.clone(), what, picture: LlmPicture::jpeg(jpeg) }
                    }));
                }
                Sight::None => {}
            }
        }
        shots
    }

    /// The small pictures of a set of marks.
    pub(super) fn shots_of_marks(&self, set: Option<&str>) -> Vec<Shot> {
        let marks = set.zip(self.marks()).map(|(set, marks)| marks.pictures(set)).unwrap_or_default();
        let shot = |(n, picture)| Shot { of: String::new(), name: String::new(), what: What::Mark(n), picture };
        marks.into_iter().map(shot).collect()
    }

    /// What the answer to a phrase gets of the thing its talk is about. None: it is about nothing, or the message
    /// brings its own.
    pub fn before(&self, key: &TalkKey, said: Option<&Origin>, sees: bool) -> Option<Before> {
        let now = now_ms();
        if let Some(thing) = said.and_then(|said| self.thing_about(said.about.as_ref()?)) {
            self.subjects.point(&key.of, thing, now);
        }
        let phrase = said.and_then(|said| said.turn.as_deref());
        let (things, marks, seen) = self.subjects.take(&key.of, phrase, now)?;
        let looks = things.iter().any(|thing| thing.sight() != Sight::None);
        let shots = match seen && sees {
            true => {
                self.shots_of(&things, &[], FRAMES).into_iter().chain(self.shots_of_marks(marks.as_deref())).collect()
            }
            false => Vec::new(),
        };
        let named = things.iter().map(Thing::words).collect::<Vec<_>>().join(", ");
        let closed = things.iter().all(|thing| !self.may_have(thing));
        let state = match (&shots[..], looks) {
            _ if closed => "Its folder is closed to a model in the cloud, so you have not seen it: say so when asked \
                            what is in it."
                .to_string(),
            (_, false) => format!("`{LOOK}` gives you what is in it, when you need it."),
            (_, true) if !sees => "You do not see pictures: say so when asked what is in it.".to_string(),
            ([], true) => format!(
                "Its pictures are not before you now. What you said of it when you saw it stands; to look again, call \
                 `{LOOK}`."
            ),
            (shots, true) => {
                let film = shots.iter().any(|shot| matches!(shot.what, What::Frame { .. }));
                let another =
                    if film { format!(" For another second of a film call `{LOOK}`.") } else { String::new() };
                let order = order(shots).map(|order| format!(" {order}")).unwrap_or_default();
                format!("You see it with this message.{order}{another}")
            }
        };
        let words = format!(
            "[What this talk is about now: {named}. {state} If the person's words are about something else, leave it \
             aside and do not speak of it.]"
        );
        Some(Before { words, pictures: shots.into_iter().map(|shot| shot.picture).collect() })
    }
}

#[cfg(test)]
#[path = "subject_tests.rs"]
mod tests;
