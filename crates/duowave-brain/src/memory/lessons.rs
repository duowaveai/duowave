//! Lessons of work folders (docs/plans/course-and-lessons.md, section 4): short rules about a folder that a person
//! approved, kept as memory records of kind `lesson` with visibility `folder`. Every system that works in the folder
//! gets them: our runner and the systems in the task, the brief of a handoff, Claude Code's hooks, `/mcp/home`.
//!
//! Where a lesson comes from:
//! - the night (sleep/work_lessons.rs) and a system (`/mcp/home`'s `propose_lesson`) propose it: `review` is
//!   `proposed`, it is `guessed`, and nothing uses it before a person says «Принять»;
//! - a person says or writes it («запомни для папки …», the folder's page): approved at once, `said`.
//!
//! How a lesson is kept: its subject is the household's entity, as for any record of the home with nobody else to be
//! about, and its folder is its owner (`visibility_owner`). A `folder` entity was not made: it would stand in the
//! household's graph and lists («Дом»), and its name would be matched in the talk. Its kind (workflow, correction,
//! gotcha, convention, debugging) is the record's `relation`, the record's short label. Every change goes into the
//! memory's log as target `lesson`, so «Отменить» and the night's rollback work for it, and into the event log:
//! `lesson.proposed`, `lesson.review`, `lesson.used`, and `memory.change` from the service's one hook.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::model::{FactKind, LessonKind, Origin, Review, Source, SpeakerKind, Visibility};
use super::service::{MemoryError, MemoryService};
use super::store::{self, Fact, NewChange, NewFact};
use super::text::{self, Lang};
use crate::core::identity::principal::Principal;
use crate::course::{self, kinds, Event, How};
use crate::settings::SettingsService;
use crate::storage::Db;

/// Where lessons went, for the `lesson.used` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Used<'a> {
    /// The course the work belongs to.
    pub course: &'a str,
    /// The work they went into, when one.
    pub work: Option<&'a str>,
    /// `task` (a new work's task), `brief` (a handoff), `hook` (Claude Code's added context), `mcp` (a tool call).
    pub place: &'a str,
}

/// At most this many bytes of lessons go into a task or a brief.
pub const BLOCK_MAX: usize = 2048;

/// A lesson is one or two short sentences.
pub const LESSON_CHARS: usize = 300;
/// Two lessons this alike (both ways) say the same thing.
const SAME_LESSON: f32 = 0.85;
/// The computer's work folders (crates/duowave-pc, `WORK_FOLDERS`): read here as plain JSON by their key, since the
/// Thinking floor cannot take the computer's type.
const WORK_FOLDERS_KEY: &str = "work_folders";
/// Who closes or reviews in the log when no person does: the hub.
const SYSTEM: &str = "system";

/// A work folder as the lessons need it: its id, its names and where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkFolder {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub hidden: bool,
}

/// The work folders of this computer; none on a station.
pub fn work_folders(settings: &SettingsService) -> Vec<WorkFolder> {
    let list = settings.raw(WORK_FOLDERS_KEY).and_then(|value| value.as_array().cloned()).unwrap_or_default();
    list.into_iter().filter_map(|item| serde_json::from_value(item).ok()).collect()
}

/// The work folder that holds `path` (the folder itself or anything in it): the deepest one, when folders nest.
pub fn folder_of_path<'a>(folders: &'a [WorkFolder], path: &str) -> Option<&'a WorkFolder> {
    let path = path.trim().trim_end_matches('/');
    if path.is_empty() {
        return None;
    }
    folders
        .iter()
        .filter(|folder| !folder.hidden)
        .filter(|folder| {
            let root = folder.path.trim_end_matches('/');
            !root.is_empty() && (path == root || path.strip_prefix(root).is_some_and(|rest| rest.starts_with('/')))
        })
        .max_by_key(|folder| folder.path.len())
}

/// The folder a phrase begins with, by its name or another name, in any case form, and the rest of the phrase in its
/// own letters: «Лендинг заголовки без точек» → the folder «лендинг» and «заголовки без точек». The longest name wins.
pub fn folder_named<'a>(folders: &'a [WorkFolder], said: &str) -> Option<(&'a WorkFolder, String)> {
    let words = text::stems(said);
    let mut best: Option<(&WorkFolder, usize)> = None;
    for folder in folders.iter().filter(|folder| !folder.hidden) {
        for name in std::iter::once(&folder.name).chain(folder.names.iter()) {
            let name = text::stems(name);
            let fits = !name.is_empty() && words.len() >= name.len() && words[..name.len()] == name[..];
            if fits && best.is_none_or(|(_, longest)| name.len() > longest) {
                best = Some((folder, name.len()));
            }
        }
    }
    let (folder, taken) = best?;
    let rest = text::words(said)[taken..].join(" ");
    Some((folder, text::original_tail(said, &rest)))
}

/// A lesson as the panel, the tools and the night's report show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lesson {
    pub id: String,
    /// The work folder's id.
    pub folder: String,
    /// The folder's name, while this computer has the folder.
    pub folder_name: Option<String>,
    pub text: String,
    pub kind: LessonKind,
    pub review: Review,
    pub source: Source,
    /// `said` (a person's), `guessed` (the night's or a system's).
    pub how: How,
    pub pinned: bool,
    pub importance: i64,
    /// Closed: no longer so; kept in the history.
    pub closed: bool,
    pub closed_reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl Lesson {
    pub fn of(fact: Fact, folders: &[WorkFolder]) -> Lesson {
        let folder = fact.visibility_owner.clone().unwrap_or_default();
        Lesson {
            folder_name: folders.iter().find(|known| known.id == folder).map(|known| known.name.clone()),
            folder,
            kind: fact.relation.as_deref().and_then(LessonKind::parse).unwrap_or(LessonKind::Workflow),
            review: fact.review.unwrap_or(Review::Proposed),
            how: How::of_memory_source(fact.source.as_str()),
            source: fact.source,
            pinned: fact.pinned,
            importance: fact.importance,
            closed: fact.valid_to.is_some(),
            closed_reason: fact.closed_reason,
            created_at: fact.created_at,
            updated_at: fact.updated_at,
            text: fact.text,
            id: fact.id,
        }
    }
}

/// Whether a record is a lesson of a folder.
pub fn is_lesson(fact: &Fact) -> bool {
    fact.kind == FactKind::Lesson && fact.visibility == Visibility::Folder
}

/// Two lessons say the same thing.
pub fn same(a: &str, b: &str) -> bool {
    text::overlap(a, b) >= SAME_LESSON && text::overlap(b, a) >= SAME_LESSON
}

/// What a new lesson meets in its folder.
#[derive(Debug, Clone, PartialEq)]
pub enum Met {
    /// Nothing like it.
    Fresh,
    /// The same is there already (proposed or approved).
    Same(Fact),
    /// A person rejected the same before: it is never proposed again.
    Refused(Fact),
}

/// What the folder has of a lesson's words already.
pub fn met(c: &rusqlite::Connection, folder: &str, said: &str) -> rusqlite::Result<Met> {
    if let Some(refused) =
        store::lessons(c, Some(folder), Some(Review::Rejected), false)?.into_iter().find(|old| same(&old.text, said))
    {
        return Ok(Met::Refused(refused));
    }
    let current = store::lessons(c, Some(folder), None, true)?;
    Ok(current.into_iter().find(|old| same(&old.text, said)).map(Met::Same).unwrap_or(Met::Fresh))
}

/// A new lesson's record: the household is its subject, the folder its owner, the kind its relation.
pub fn insert(
    c: &rusqlite::Connection,
    folder: &str,
    said: &str,
    kind: LessonKind,
    source: Source,
    review: Review,
    origin: &Origin,
) -> rusqlite::Result<Fact> {
    let home = store::household(c, if text::lang_of(said) == Lang::En { "Home" } else { "Дом" })?;
    store::insert_fact(
        c,
        &NewFact {
            subject_id: home,
            relation: Some(kind.as_str().to_string()),
            object_id: None,
            value: None,
            text: said.to_string(),
            kind: FactKind::Lesson,
            viewpoint: None,
            valid_from: None,
            confidence: if review == Review::Approved { 1.0 } else { 0.7 },
            // A person's own lesson goes before the night's when the rest is equal.
            importance: if How::of_memory_source(source.as_str()) == How::Said { 2 } else { 1 },
            pinned: false,
            source,
            episode_id: None,
            origin: origin.clone(),
            visibility: Visibility::Folder,
            visibility_owner: Some(folder.to_string()),
            owner_id: None,
            review: Some(review),
        },
    )
}

/// A lesson's words as kept: trimmed, one or two sentences.
pub fn words_of(said: &str) -> Result<String, MemoryError> {
    let said = said.trim().to_string();
    if said.is_empty() {
        return Err(MemoryError::Empty);
    }
    if said.chars().count() > LESSON_CHARS {
        return Err(MemoryError::Bad(crate::tr!("Урок слишком длинный: нужно одно-два коротких предложения.")));
    }
    Ok(said)
}

/// The kind a person's words say, without a model: «нет, …» is a correction, «осторожно», «никогда» a trap, «всегда»,
/// «пиши» a rule; the rest is how things are done. The words are the command packs' (`words.lesson_kinds`), every held
/// language's: a lesson is written in any of them.
pub fn kind_of_words(said: &str) -> LessonKind {
    let words = text::words(said);
    let packs = crate::skills::commands::held();
    let kinds = || packs.iter().map(|pack| &pack.words.lesson_kinds);
    let has = |pick: fn(&crate::skills::commands::LessonKindWords) -> &[String]| {
        kinds().any(|kind| words.iter().any(|word| pick(kind).contains(word)))
    };
    if words.first().is_some_and(|first| kinds().any(|kind| kind.correction.contains(first))) {
        return LessonKind::Correction;
    }
    if has(|kind| &kind.gotcha) {
        LessonKind::Gotcha
    } else if has(|kind| &kind.convention) {
        LessonKind::Convention
    } else {
        LessonKind::Workflow
    }
}

/// The lessons first in a task's block: pinned, important, a correction before a trap before a habit, a person's
/// before a guess, the newest.
pub fn ordered(mut lessons: Vec<Fact>) -> Vec<Fact> {
    let rank = |fact: &Fact| fact.relation.as_deref().and_then(LessonKind::parse).map(LessonKind::rank).unwrap_or(9);
    let said = |fact: &Fact| How::of_memory_source(fact.source.as_str()) == How::Said;
    lessons.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then(b.importance.cmp(&a.importance))
            .then(rank(a).cmp(&rank(b)))
            .then(said(b).cmp(&said(a)))
            .then(b.updated_at.cmp(&a.updated_at))
    });
    lessons
}

/// Whether the memory is on: lessons go nowhere while it is off.
fn memory_on(db: &Db) -> bool {
    use crate::settings::definitions::MEMORY;
    let stored: Option<String> = db
        .with(|c| {
            use rusqlite::OptionalExtension;
            c.query_row("SELECT value FROM settings WHERE key = ?1", [MEMORY.key], |row| row.get(0)).optional()
        })
        .ok()
        .flatten();
    stored.and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()).and_then(|value| value.as_bool())
        != Some(false)
}

/// The `lesson.used` event: which lessons went where.
fn used_event(db: &Db, folder: &str, ids: &[String], used: Used<'_>) {
    let mut event = Event::new(used.course, kinds::LESSON_USED, course::DUOWAVE, How::Seen)
        .folder(folder)
        .data(json!({ "ids": ids, "where": used.place }));
    if let Some(work) = used.work {
        event = event.work(work);
    }
    db.course().write(event);
}

/// The approved lessons of a folder, the most important first; writes `lesson.used` when there are some.
pub fn approved_for(db: &Db, folder: &str, used: Used<'_>) -> Vec<Fact> {
    if folder.is_empty() || !memory_on(db) {
        return Vec::new();
    }
    let lessons = db.with(|c| store::lessons(c, Some(folder), Some(Review::Approved), true)).unwrap_or_default();
    let lessons = ordered(lessons);
    if !lessons.is_empty() {
        let ids: Vec<String> = lessons.iter().map(|fact| fact.id.clone()).collect();
        used_event(db, folder, &ids, used);
    }
    lessons
}

/// The approved lessons of a folder (its id in the work folders) as a block for a task or a brief, at most
/// `BLOCK_MAX` bytes, the most important first, headed in the task's language (`lang`, a language code: the talk
/// pack's `work.handoff.lessons`); writes `lesson.used`. None when the folder has no approved lessons.
pub fn block_for(db: &Db, folder: &str, lang: &str, used: Used<'_>) -> Option<String> {
    if folder.is_empty() || !memory_on(db) {
        return None;
    }
    let lessons = ordered(db.with(|c| store::lessons(c, Some(folder), Some(Review::Approved), true)).ok()?);
    let mut block = format!("{}\n", crate::talk::pack::of(lang).work.handoff.lessons);
    let mut ids = Vec::new();
    for lesson in &lessons {
        let line = format!("- {}\n", lesson.text.trim());
        if block.len() + line.len() > BLOCK_MAX {
            continue;
        }
        block.push_str(&line);
        ids.push(lesson.id.clone());
    }
    if ids.is_empty() {
        return None;
    }
    used_event(db, folder, &ids, used);
    Some(block)
}

/// A lesson to propose: the night's, a system's.
#[derive(Debug, Clone)]
pub struct Proposal {
    pub folder: String,
    pub text: String,
    pub kind: LessonKind,
    /// `reflection` (the night) or `model` (a system).
    pub source: Source,
    /// Who proposes it, for the log: `duowave`, `agent-<key>`.
    pub who: String,
}

/// What became of a proposal.
#[derive(Debug, Clone, PartialEq)]
pub enum Proposed {
    /// Waits for a person's review now.
    Added(Lesson),
    /// The folder has it already.
    Known(Lesson),
    /// A person rejected the same before.
    Refused(Lesson),
}

/// What a lesson said by voice became.
#[derive(Debug, Clone, PartialEq)]
pub enum Spoken {
    /// No work folder has that name.
    NoFolder,
    /// The folder, and nothing said for it.
    Empty(String),
    /// Kept for the folder (its name), approved.
    Kept(String),
    /// Longer than a lesson may be.
    TooLong,
}

/// The `lesson.proposed` event.
fn proposed_event(db: &Db, fact: &Fact, who: &str) {
    db.course().write(
        Event::new(course::current().unwrap_or_default(), kinds::LESSON_PROPOSED, who, How::Guessed)
            .folder(fact.visibility_owner.clone().unwrap_or_default())
            .text(fact.text.clone())
            .data(json!({ "id": fact.id, "kind": fact.relation })),
    );
}

/// The night's lessons as events, once its transaction is written.
pub fn proposed_events(db: &Db, facts: &[Fact]) {
    for fact in facts {
        proposed_event(db, fact, course::DUOWAVE);
    }
}

/// The `lesson.review` event.
fn review_event(db: &Db, fact: &Fact, who: String) {
    db.course().write(
        Event::new(course::current().unwrap_or_default(), kinds::LESSON_REVIEW, who, How::Said)
            .folder(fact.visibility_owner.clone().unwrap_or_default())
            .data(json!({ "id": fact.id, "review": fact.review.map(Review::as_str) })),
    );
}

/// Who a principal is in the log of changes and the event log.
fn actor_of(actor: Option<&Principal>, origin: &Origin) -> (String, Option<String>, String) {
    match actor {
        Some(principal) => {
            (principal.kind.as_str().to_string(), Some(principal.id.clone()), course::person(&principal.id))
        }
        None if origin.said_by_kind == SpeakerKind::System => (SYSTEM.into(), None, course::DUOWAVE.into()),
        None => ("household".into(), origin.said_by_id.clone(), course::HOUSEHOLD.into()),
    }
}

impl MemoryService {
    /// The lessons of a folder, or of every folder, in one review state or any: the current ones.
    pub fn lessons(&self, folder: Option<&str>, review: Option<Review>) -> Result<Vec<Lesson>, MemoryError> {
        let folders = work_folders(self.settings());
        let found = self.db().with(|c| store::lessons(c, folder, review, true))?;
        Ok(found.into_iter().map(|fact| Lesson::of(fact, &folders)).collect())
    }

    /// A lesson by its id, closed ones too.
    pub fn lesson(&self, id: &str) -> Option<Lesson> {
        let fact = self.db().with(|c| store::fact(c, id)).ok().flatten().filter(is_lesson)?;
        Some(Lesson::of(fact, &work_folders(self.settings())))
    }

    /// The work folders lessons can be for.
    pub fn lesson_folders(&self) -> Vec<WorkFolder> {
        work_folders(self.settings())
    }

    /// A system proposes a lesson (`/mcp/home`): it waits for a person's review. Never one a person rejected before.
    pub fn propose_lesson(&self, proposal: Proposal) -> Result<Proposed, MemoryError> {
        self.writing()?;
        let said = words_of(&proposal.text)?;
        if proposal.folder.trim().is_empty() {
            return Err(MemoryError::Bad(crate::tr!("Такой рабочей папки нет.")));
        }
        let folders = work_folders(self.settings());
        let origin = Origin::system();
        let result = self.db().transaction(|c| {
            match met(c, &proposal.folder, &said)? {
                Met::Same(old) => return Ok(Proposed::Known(Lesson::of(old, &folders))),
                Met::Refused(old) => return Ok(Proposed::Refused(Lesson::of(old, &folders))),
                Met::Fresh => {}
            }
            let fact = insert(c, &proposal.folder, &said, proposal.kind, proposal.source, Review::Proposed, &origin)?;
            store::log_change(
                c,
                NewChange {
                    actor_kind: SYSTEM,
                    actor_id: Some(&proposal.who),
                    action: "propose",
                    target: "lesson",
                    target_id: &fact.id,
                    summary: &fact.text,
                    before: None,
                    after: serde_json::to_string(&fact).ok(),
                    reason: None,
                    run_id: None,
                },
            )?;
            Ok(Proposed::Added(Lesson::of(fact, &folders)))
        })?;
        if let Proposed::Added(lesson) = &result {
            self.changed("propose", "lesson", &lesson.id, None);
            if let Some(fact) = self.db().with(|c| store::fact(c, &lesson.id)).ok().flatten() {
                proposed_event(self.db(), &fact, &proposal.who);
            }
        }
        Ok(result)
    }

    /// A person's lesson (the panel, a voice): approved at once. The same lesson waiting for review is approved
    /// instead; one approved already is left as it is. A folder this computer does not have is refused.
    pub fn add_lesson(
        &self,
        folder: &str,
        said: &str,
        kind: LessonKind,
        source: Source,
        origin: Origin,
        actor: Option<&Principal>,
    ) -> Result<Lesson, MemoryError> {
        // By voice it waits while the memory is paused, as «запомни»; the panel's person decides.
        if source == Source::Voice {
            self.writing()?;
        } else if !self.enabled() {
            return Err(MemoryError::Off);
        }
        let said = words_of(said)?;
        let folders = work_folders(self.settings());
        if !folders.iter().any(|known| known.id == folder) {
            return Err(MemoryError::Bad(crate::tr!("Такой рабочей папки нет.")));
        }
        let (actor_kind, actor_id, who) = actor_of(actor, &origin);
        let written = self.db().transaction(|c| {
            let current = store::lessons(c, Some(folder), None, true)?;
            if let Some(old) = current.into_iter().find(|old| same(&old.text, &said)) {
                if old.review == Some(Review::Approved) {
                    return Ok((None, old));
                }
                store::set_review(c, &old.id, Some(Review::Approved))?;
                let after = store::fact(c, &old.id)?.expect("the lesson is there");
                store::log_change(
                    c,
                    NewChange {
                        actor_kind: &actor_kind,
                        actor_id: actor_id.as_deref(),
                        action: "review",
                        target: "lesson",
                        target_id: &old.id,
                        summary: &old.text,
                        before: serde_json::to_string(&old).ok(),
                        after: serde_json::to_string(&after).ok(),
                        reason: None,
                        run_id: None,
                    },
                )?;
                return Ok((Some("review"), after));
            }
            let fact = insert(c, folder, &said, kind, source, Review::Approved, &origin)?;
            store::log_change(
                c,
                NewChange {
                    actor_kind: &actor_kind,
                    actor_id: actor_id.as_deref(),
                    action: "add",
                    target: "lesson",
                    target_id: &fact.id,
                    summary: &fact.text,
                    before: None,
                    after: serde_json::to_string(&fact).ok(),
                    reason: None,
                    run_id: None,
                },
            )?;
            Ok((Some("add"), fact))
        })?;
        let (action, fact) = written;
        if let Some(action) = action {
            self.changed(action, "lesson", &fact.id, actor);
            if action == "review" {
                review_event(self.db(), &fact, who);
            }
        }
        Ok(Lesson::of(fact, &folders))
    }

    /// «Принять», «Отклонить»: a person's review of a lesson, logged so «Отменить» brings the last one back.
    pub fn review_lesson(&self, id: &str, review: Review, actor: &Principal) -> Result<Lesson, MemoryError> {
        let folders = work_folders(self.settings());
        let written = self.db().transaction(|c| {
            let Some(before) = store::fact(c, id)?.filter(is_lesson) else { return Ok(None) };
            if before.review == Some(review) {
                return Ok(Some((false, before)));
            }
            store::set_review(c, id, Some(review))?;
            let after = store::fact(c, id)?.expect("the lesson is there");
            store::log_change(
                c,
                NewChange {
                    actor_kind: actor.kind.as_str(),
                    actor_id: Some(&actor.id),
                    action: "review",
                    target: "lesson",
                    target_id: id,
                    summary: &after.text,
                    before: serde_json::to_string(&before).ok(),
                    after: serde_json::to_string(&after).ok(),
                    reason: Some(review.as_str()),
                    run_id: None,
                },
            )?;
            Ok(Some((true, after)))
        })?;
        let (changed, fact) = written.ok_or(MemoryError::NotFound)?;
        if changed {
            self.changed("review", "lesson", id, Some(actor));
            review_event(self.db(), &fact, course::person(&actor.id));
        }
        Ok(Lesson::of(fact, &folders))
    }

    /// A lesson that no longer holds: closed, kept in the history, used nowhere.
    pub fn close_lesson(&self, id: &str, actor: &Principal) -> Result<(), MemoryError> {
        let done = self.db().transaction(|c| {
            let Some(lesson) = store::fact(c, id)?.filter(is_lesson) else { return Ok(None) };
            if store::close_fact(c, id, "больше не так", None)? == 0 {
                return Ok(Some(false));
            }
            store::log_change(
                c,
                NewChange {
                    actor_kind: actor.kind.as_str(),
                    actor_id: Some(&actor.id),
                    action: "close",
                    target: "lesson",
                    target_id: id,
                    summary: &lesson.text,
                    before: serde_json::to_string(&lesson).ok(),
                    after: None,
                    reason: None,
                    run_id: None,
                },
            )?;
            Ok(Some(true))
        })?;
        match done {
            None => Err(MemoryError::NotFound),
            Some(closed) => {
                if closed {
                    self.changed("close", "lesson", id, Some(actor));
                }
                Ok(())
            }
        }
    }

    /// «Запомни для папки лендинг: заголовки без точек»: the folder by its name, the rest a person's lesson.
    pub fn lesson_by_voice(&self, said: &str, origin: Origin) -> Result<Spoken, MemoryError> {
        let folders = work_folders(self.settings());
        let Some((folder, rest)) = folder_named(&folders, said) else { return Ok(Spoken::NoFolder) };
        let rest = rest.trim().trim_start_matches([':', ',', '—', '-']).trim();
        if rest.is_empty() {
            return Ok(Spoken::Empty(folder.name.clone()));
        }
        if rest.chars().count() > LESSON_CHARS {
            return Ok(Spoken::TooLong);
        }
        self.add_lesson(&folder.id, rest, kind_of_words(rest), Source::Voice, origin, None)?;
        Ok(Spoken::Kept(folder.name.clone()))
    }

    /// The approved lessons of the work folder that holds `path` (`/mcp/home`'s `folder_lessons`): the folder, and
    /// its lessons the most important first. Writes `lesson.used`.
    pub fn lessons_of_path(&self, path: &str, used: Used<'_>) -> Option<(WorkFolder, Vec<Lesson>)> {
        let folders = work_folders(self.settings());
        let folder = folder_of_path(&folders, path)?.clone();
        let lessons = approved_for(self.db(), &folder.id, used);
        Some((folder, lessons.into_iter().map(|fact| Lesson::of(fact, &folders)).collect()))
    }
}

/// Who the night's lesson changes are in the log.
const NIGHT: &str = "work_lessons";

/// One of the night's lesson actions (sleep/work_lessons.rs), as its part checked it: ids are the records' own.
#[derive(Debug, Clone, PartialEq)]
pub enum NightLesson {
    Propose {
        folder: String,
        kind: LessonKind,
        text: String,
        why: String,
    },
    /// `drop` are closed as said by `keep`; new words put `keep` back to review.
    Merge {
        keep: String,
        drop: Vec<String>,
        text: Option<String>,
        why: String,
    },
    Close {
        lesson: String,
        why: String,
    },
}

/// What a night did to the lessons.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NightDone {
    pub proposed: Vec<Fact>,
    pub merged: usize,
    pub rewritten: usize,
    pub closed: usize,
    /// Actions that did not pass here: the same lesson there, rejected before, pinned, gone.
    pub skipped: usize,
}

/// A lesson the night may touch: there, current, not rejected, not pinned.
fn touchable(c: &rusqlite::Connection, id: &str) -> rusqlite::Result<Option<Fact>> {
    Ok(store::fact(c, id)?.filter(|fact| {
        is_lesson(fact) && fact.valid_to.is_none() && fact.review != Some(Review::Rejected) && !fact.pinned
    }))
}

impl MemoryService {
    /// The night's lesson actions in one go, each logged with the night's id so «Откатить ночь» undoes them. A
    /// proposal meets the folder's lessons again here: the same one or one a person rejected is skipped.
    pub fn night_lessons(&self, run_id: &str, actions: &[NightLesson]) -> Result<NightDone, MemoryError> {
        let origin = Origin::system();
        let (done, touched) = self.db().transaction(|c| {
            let mut done = NightDone::default();
            let mut touched: Vec<(&'static str, String)> = Vec::new();
            let log = |action: &str, fact: &Fact, before: Option<String>, after: Option<String>, why: &str| {
                store::log_change(
                    c,
                    NewChange {
                        actor_kind: SYSTEM,
                        actor_id: Some(NIGHT),
                        action,
                        target: "lesson",
                        target_id: &fact.id,
                        summary: &fact.text,
                        before,
                        after,
                        reason: (!why.is_empty()).then_some(why),
                        run_id: Some(run_id),
                    },
                )
            };
            for action in actions {
                match action {
                    NightLesson::Propose { folder, kind, text, why } => {
                        if met(c, folder, text)? != Met::Fresh {
                            done.skipped += 1;
                            continue;
                        }
                        let fact = insert(c, folder, text, *kind, Source::Reflection, Review::Proposed, &origin)?;
                        log("propose", &fact, None, serde_json::to_string(&fact).ok(), why)?;
                        touched.push(("propose", fact.id.clone()));
                        done.proposed.push(fact);
                    }
                    NightLesson::Merge { keep, drop, text, why } => {
                        let Some(kept) = touchable(c, keep)? else {
                            done.skipped += 1;
                            continue;
                        };
                        let mut drops = Vec::new();
                        for id in drop.iter().filter(|id| *id != keep) {
                            if let Some(fact) =
                                touchable(c, id)?.filter(|fact| fact.visibility_owner == kept.visibility_owner)
                            {
                                drops.push(fact);
                            }
                        }
                        let words =
                            text.as_deref().map(str::trim).filter(|words| !words.is_empty() && *words != kept.text);
                        // A lesson in use is never put away for one that waits for a person.
                        let waits = kept.review != Some(Review::Approved) || words.is_some();
                        if (drops.is_empty() && words.is_none())
                            || (waits && drops.iter().any(|fact| fact.review == Some(Review::Approved)))
                        {
                            done.skipped += 1;
                            continue;
                        }
                        for fact in &drops {
                            store::close_fact(c, &fact.id, why, Some(&kept.id))?;
                            log("merge", fact, serde_json::to_string(fact).ok(), None, why)?;
                            touched.push(("merge", fact.id.clone()));
                            done.merged += 1;
                        }
                        if let Some(words) = words {
                            store::edit_fact(c, &kept.id, words)?;
                            store::set_review(c, &kept.id, Some(Review::Proposed))?;
                            let after = store::fact(c, &kept.id)?.expect("the lesson is there");
                            let (before, after_json) =
                                (serde_json::to_string(&kept).ok(), serde_json::to_string(&after).ok());
                            log("edit", &after, before, after_json, why)?;
                            touched.push(("edit", kept.id.clone()));
                            done.rewritten += 1;
                        }
                    }
                    NightLesson::Close { lesson, why } => {
                        let Some(fact) = touchable(c, lesson)? else {
                            done.skipped += 1;
                            continue;
                        };
                        store::close_fact(c, &fact.id, why, None)?;
                        log("close", &fact, serde_json::to_string(&fact).ok(), None, why)?;
                        touched.push(("close", fact.id.clone()));
                        done.closed += 1;
                    }
                }
            }
            Ok((done, touched))
        })?;
        for (action, id) in &touched {
            self.changed(action, "lesson", id, None);
        }
        proposed_events(self.db(), &done.proposed);
        Ok(done)
    }

    /// The lessons a night proposed or rewrote, as they stand now: what «За ночь» asks a person about.
    pub fn night_proposals(&self, run_id: &str) -> Vec<Lesson> {
        let folders = work_folders(self.settings());
        let found = self.db().with(|c| {
            let mut seen = Vec::new();
            let mut lessons = Vec::new();
            for change in store::changes_of_run(c, run_id)? {
                let ours = change.target == "lesson" && matches!(change.action.as_str(), "propose" | "edit");
                if !ours || change.undone_at.is_some() || seen.contains(&change.target_id) {
                    continue;
                }
                seen.push(change.target_id.clone());
                if let Some(fact) = store::fact(c, &change.target_id)?.filter(is_lesson) {
                    lessons.push(fact);
                }
            }
            Ok(lessons)
        });
        found.unwrap_or_default().into_iter().map(|fact| Lesson::of(fact, &folders)).collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::config::{Config, Env};
    use crate::core::events::EventBus;
    use crate::core::identity::principal::user_principal;
    use crate::core::identity::roles::Role;
    use crate::course::Filter;
    use crate::dialog::PersonaService;
    use crate::memory::model::Viewer;

    /// A memory with two work folders, as the computer keeps them.
    pub(crate) fn memory_with_folders() -> Arc<MemoryService> {
        let config = Config::for_tests(&Env::default()).dialog;
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let folders = json!([
            { "id": "f-site", "name": "Лендинг", "path": "/home/user/site", "names": ["сайт"] },
            { "id": "f-gw", "name": "duowave", "path": "/home/user/duowave" },
            { "id": "f-gone", "name": "Старое", "path": "/home/user/old", "hidden": true },
        ]);
        db.with(|c| {
            c.execute(
                "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, '2026-12-07T00:00:00.000Z')",
                rusqlite::params![WORK_FOLDERS_KEY, folders.to_string()],
            )
        })
        .unwrap();
        let personas = Arc::new(PersonaService::new(&config, db.clone(), settings.clone(), events.clone()).unwrap());
        Arc::new(MemoryService::new(db, settings, events, personas))
    }

    pub(crate) fn admin() -> Principal {
        user_principal("u1", "Админ", Role::Admin, None)
    }

    fn proposal(folder: &str, text: &str) -> Proposal {
        Proposal {
            folder: folder.into(),
            text: text.into(),
            kind: LessonKind::Workflow,
            source: Source::Model,
            who: course::agent("k1"),
        }
    }

    fn events(memory: &MemoryService, kind: &str) -> Vec<Event> {
        let filter = Filter { kinds: vec![kind.to_string()], ..Filter::default() };
        course::read(memory.db(), &filter).unwrap().into_iter().map(|stored| stored.event).collect()
    }

    fn used() -> Used<'static> {
        Used { course: "c-0123456789ab", work: Some("w1"), place: "task" }
    }

    #[test]
    fn finds_folders_by_path_and_by_name() {
        let folders: Vec<WorkFolder> = serde_json::from_value(json!([
            { "id": "a", "name": "Лендинг", "path": "/p/site", "names": ["сайт дома"] },
            { "id": "b", "name": "docs", "path": "/p/site/docs" },
            { "id": "c", "name": "Старое", "path": "/p/old", "hidden": true },
        ]))
        .unwrap();
        assert_eq!(folder_of_path(&folders, "/p/site/src/main.rs").map(|f| f.id.as_str()), Some("a"));
        assert_eq!(folder_of_path(&folders, "/p/site/docs/x.md").map(|f| f.id.as_str()), Some("b"), "the deepest");
        assert_eq!(folder_of_path(&folders, "/p/site/").map(|f| f.id.as_str()), Some("a"));
        assert!(folder_of_path(&folders, "/p/sites").is_none());
        assert!(folder_of_path(&folders, "/p/old/a").is_none(), "a hidden folder is not one");
        let (folder, rest) = folder_named(&folders, "Лендинга: заголовки без точек").unwrap();
        assert_eq!((folder.id.as_str(), rest.as_str()), ("a", "заголовки без точек"));
        let (folder, rest) = folder_named(&folders, "сайт дома тесты через make check").unwrap();
        assert_eq!((folder.id.as_str(), rest.as_str()), ("a", "тесты через make check"));
        assert!(folder_named(&folders, "погода завтра").is_none());
        assert_eq!(kind_of_words("нет, коммиты на английском"), LessonKind::Correction);
        assert_eq!(kind_of_words("Никогда не трогай ветку desk"), LessonKind::Gotcha);
        assert_eq!(kind_of_words("Тесты запускаются через make check"), LessonKind::Workflow);
    }

    #[tokio::test]
    async fn a_proposal_waits_for_review_and_a_rejected_one_never_comes_back() {
        let memory = memory_with_folders();
        let admin = admin();
        let Proposed::Added(lesson) =
            memory.propose_lesson(proposal("f-gw", "Тесты запускаются через make check")).unwrap()
        else {
            panic!("a new lesson")
        };
        assert_eq!(
            (lesson.review, lesson.how, lesson.folder_name.as_deref()),
            (Review::Proposed, How::Guessed, Some("duowave"))
        );
        // Proposed: used nowhere, seen by nobody's memory.
        assert_eq!(block_for(memory.db(), "f-gw", "ru", used()), None);
        assert!(memory.wake_up(&memory.viewer()).is_empty());
        assert_eq!(memory.overview(&Viewer::default()).unwrap().counts.home, 0);
        assert!(matches!(
            memory.propose_lesson(proposal("f-gw", "тесты запускаются через make check.")).unwrap(),
            Proposed::Known(_)
        ));

        let rejected = memory.review_lesson(&lesson.id, Review::Rejected, &admin).unwrap();
        assert_eq!(rejected.review, Review::Rejected);
        assert!(matches!(
            memory.propose_lesson(proposal("f-gw", "Тесты запускаются через make check")).unwrap(),
            Proposed::Refused(_)
        ));
        assert_eq!(memory.lessons(Some("f-gw"), Some(Review::Rejected)).unwrap().len(), 1);

        // «Отменить» the rejection: proposed again; then approved, it goes into a task.
        let review = memory.changes(10).unwrap().into_iter().find(|c| c.action == "review").unwrap();
        memory.undo(&review.id, &admin).unwrap();
        assert_eq!(memory.lesson(&lesson.id).unwrap().review, Review::Proposed);
        memory.review_lesson(&lesson.id, Review::Approved, &admin).unwrap();
        let block = block_for(memory.db(), "f-gw", "ru", used()).unwrap();
        assert_eq!(block, "Что мы знаем об этой папке:\n- Тесты запускаются через make check\n");
        assert!(block_for(memory.db(), "f-gw", "en", used()).unwrap().starts_with("What we know about this folder:\n"));
        assert_eq!(block_for(memory.db(), "f-site", "ru", used()), None, "another folder's");

        let proposed = events(&memory, kinds::LESSON_PROPOSED);
        assert_eq!(proposed.len(), 1);
        assert_eq!(
            (proposed[0].how, proposed[0].folder.as_deref(), proposed[0].who.as_str()),
            (How::Guessed, Some("f-gw"), "agent-k1")
        );
        let reviews = events(&memory, kinds::LESSON_REVIEW);
        assert_eq!(reviews.len(), 2);
        assert!(reviews.iter().all(|event| event.how == How::Said && event.who == "person-u1"));
        let usedd = events(&memory, kinds::LESSON_USED);
        assert_eq!(usedd.len(), 2);
        assert_eq!((usedd[0].work.as_deref(), usedd[0].field("where")), (Some("w1"), Some("task")));
        assert_eq!(usedd[0].course, "c-0123456789ab");
        let changes = events(&memory, kinds::MEMORY_CHANGE);
        assert!(changes.iter().any(|event| event.field("action") == Some("propose") && event.how == How::Guessed));
        assert!(changes.iter().all(|event| event.text.is_none()), "no record's words in the log");

        // Closed: used nowhere, kept.
        memory.close_lesson(&lesson.id, &admin).unwrap();
        assert_eq!(block_for(memory.db(), "f-gw", "ru", used()), None);
        assert!(memory.lesson(&lesson.id).unwrap().closed);
        let close =
            memory.changes(10).unwrap().into_iter().find(|c| c.action == "close" && c.target == "lesson").unwrap();
        memory.undo(&close.id, &admin).unwrap();
        assert!(!memory.lesson(&lesson.id).unwrap().closed);
    }

    #[tokio::test]
    async fn a_persons_lesson_is_approved_at_once_most_important_first_within_the_block() {
        let memory = memory_with_folders();
        let admin = admin();
        let origin = Origin::panel_user("u1");
        assert!(matches!(
            memory.add_lesson("f-nowhere", "Что-то", LessonKind::Workflow, Source::Panel, origin.clone(), Some(&admin)),
            Err(MemoryError::Bad(_))
        ));
        let waiting = memory.propose_lesson(proposal("f-site", "Сборка через pnpm build")).unwrap();
        let Proposed::Added(waiting) = waiting else { panic!("added") };
        // The same words from a person approve the one waiting.
        let approved = memory
            .add_lesson(
                "f-site",
                "Сборка через pnpm build",
                LessonKind::Workflow,
                Source::Panel,
                origin.clone(),
                Some(&admin),
            )
            .unwrap();
        assert_eq!((approved.id.as_str(), approved.review), (waiting.id.as_str(), Review::Approved));
        let fix = memory
            .add_lesson(
                "f-site",
                "Нет, заголовки без точек",
                LessonKind::Correction,
                Source::Panel,
                origin.clone(),
                Some(&admin),
            )
            .unwrap();
        assert_eq!((fix.review, fix.how), (Review::Approved, How::Said));
        let block = block_for(memory.db(), "f-site", "ru", used()).unwrap();
        let lines: Vec<&str> = block.lines().collect();
        assert_eq!(
            lines,
            vec!["Что мы знаем об этой папке:", "- Нет, заголовки без точек", "- Сборка через pnpm build"]
        );
        // At most 2 KB.
        for n in 0..40 {
            let said =
                format!("Модуль{n} собирается командой сборка{n} с ключом флаг{n} и проверкой тест{n} перед выкладкой");
            memory
                .add_lesson("f-site", &said, LessonKind::Convention, Source::Panel, origin.clone(), Some(&admin))
                .unwrap();
        }
        assert_eq!(memory.lessons(Some("f-site"), Some(Review::Approved)).unwrap().len(), 42);
        let block = block_for(memory.db(), "f-site", "ru", used()).unwrap();
        assert!(block.len() <= BLOCK_MAX && block.len() > BLOCK_MAX - 200, "{}", block.len());
        assert!(block.lines().count() < 43);
        assert!(block.contains("заголовки без точек"), "the correction stays first");

        // By voice: the folder by its name in any case form.
        let voice = Origin::station_voice(Some("kitchen"), Some("alice"));
        assert_eq!(
            memory.lesson_by_voice("лендинга: картинки в webp", voice.clone()).unwrap(),
            Spoken::Kept("Лендинг".into())
        );
        assert_eq!(memory.lesson_by_voice("марса: что угодно", voice.clone()).unwrap(), Spoken::NoFolder);
        assert_eq!(memory.lesson_by_voice("лендинг", voice).unwrap(), Spoken::Empty("Лендинг".into()));
        let spoken =
            memory.lessons(Some("f-site"), None).unwrap().into_iter().find(|l| l.text == "картинки в webp").unwrap();
        assert_eq!((spoken.source, spoken.review), (Source::Voice, Review::Approved));

        // The tools find the folder by a path inside it.
        let mcp = Used { course: course::NONE, work: None, place: "mcp" };
        let (folder, lessons) = memory.lessons_of_path("/home/user/site/src/index.html", mcp).unwrap();
        assert_eq!(folder.id, "f-site");
        assert!(lessons.iter().all(|lesson| lesson.review == Review::Approved));
        assert!(memory.lessons_of_path("/somewhere/else", mcp).is_none());
    }
}
