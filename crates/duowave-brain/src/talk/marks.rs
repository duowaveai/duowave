//! Marks sent with a message (docs/plans/file-marks.md, sections 1–5): places shown in films, photos, pages, texts and
//! tables, with what to do at each. What a place is, how it is numbered and said in words is `duowave_files::files::mark`;
//! this module is the talk's side of it.
//!
//! - **They come with a phrase** (`POST /api/v1/talk`, `marks`) and are checked all together: one that cannot be taken
//!   refuses the whole message, nothing is sent by half (`given_of`, `TalkLayer::marked`).
//! - **They get their numbers here** and stand with the person's line in the chat (`talk_messages.marks`). The line's
//!   text says the same in words, so whoever knows no marks reads them there. Before the line is written, and while the
//!   words are not kept, the set is held in memory.
//! - **They travel on the phrase's origin** (`Origin::marks`): the set, the things, and all of it in words for whoever
//!   does it. So every way a phrase takes to an agent takes them too: a new work, words added, a work gone on with.
//! - **What became of each** is told by the agent (`marks_done`, crates/duowave-apps/src/mcp/agent_marks.rs), or read
//!   by the numbers of its answer (`run_over`). A tick is never drawn on a guess: `State::Said` says that the answer
//!   stands in the talk.
//! - **Small pictures** of the places lie in `DATA_DIR/talk/marks/<set>/<n>.jpg`, made by the screen that has the frame. The
//!   agent gets copies in its own folder for a week.
//!
//! Rule 4: `marks.sent` and `marks.done` say how many, never the words.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use duowave_files::files::mark::{self, Place, PlaceWords, MARKS_MOST, WORDS_ALL, WORDS_MOST};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::attach::{shares, TalkFiles};
use super::layer::TalkLayer;
use super::pack::{self, fill, MarkWords, Pack};
use super::result_view::look_of;
use super::results::{self, Kept, Results};
use super::threads::Message;
use super::works::{made, Work, WorkState};
use crate::core::identity::Principal;
use crate::core::origin::{About, Marked, Origin};
use crate::course::{self, kinds, Event, How};
use crate::dialog::llm::LlmPicture;
use crate::platform::http::ApiError;
use crate::storage::Db;
use crate::utils::ids::random_hex;
use crate::utils::preview;

/// The folder of the small pictures, in `DATA_DIR/talk`.
const FOLDER: &str = "marks";
/// An agent's copies of them: a folder beside its working copies.
const COPIES: &str = "marks-";
/// The longer side of a small picture.
const SHOT_SIDE: u32 = 640;
/// The small pictures a model gets, at most.
const SEEN_MOST: usize = 8;
/// Marks up to this many are answered line by line; of more the hub says how many are done.
const LINE_BY_LINE: usize = 5;
/// The words of an answer at a mark, and the ready answers to a question.
const SAID_MOST: usize = 500;
const OPTIONS_MOST: usize = 4;
const OPTION_MOST: usize = 60;
/// An agent's copies stay this long.
const COPIES_STAY: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Pictures with no line yet, their message still being answered, are left alone this long.
const NEW_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// Sets held in memory, at most.
const HELD_MOST: usize = 200;

/// How a place is said to an agent: in English, as the rest of its brief.
const EXACTLY: PlaceWords<'static> = PlaceWords {
    spot: "point {x} × {y} % from the left and the top",
    area: "part {x} × {y} % from the left and the top, {w} × {h} % in size",
    page: "page {n}",
    paragraph: "paragraph {n}",
    cell: "cell {cell}",
    cells: "cells {from}–{to}",
    sheet: "sheet “{sheet}”",
};

/// Said to a model that sees no pictures.
pub(super) const BLIND: &str = "(A small picture of the place came with some of the marks. You do not see pictures.)";

/// How marks are done: it goes after them, to whoever they go.
const RULE: &str = "[How: do all of the marks in one go. Save each file in its place under the same name, and change \
nothing that is not marked. What is clear comes first; what is not is asked about at its mark, and nothing waits for the \
answer. Tell what became of each with DuoWave's marks_done as you go: done, asks or left. With no such tool answer in \
lines, each beginning with its mark's number. When there are more than five, do not list them in your answer: say what \
came of it all in a sentence.]";

/// What became of a mark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Nobody said anything of it yet.
    #[default]
    Wait,
    Done,
    /// A question to the person stands at it: `said`.
    Asks,
    /// Not done: `said` tells why.
    Left,
    /// Its run ended, and nothing says that it is done: the answer stands in the talk, `said` when it names this
    /// number.
    Said,
}

/// A mark as the chat keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub n: u32,
    pub result: String,
    pub version: u32,
    /// The thing's name and how it opens, as it was marked: `film`, `picture`, `page`…
    pub title: String,
    pub look: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// The place in the reader's language: «0:28–0:34», «ячейки B4–C5».
    #[serde(default, rename = "where", skip_serializing_if = "Option::is_none")]
    pub said_place: Option<String>,
    pub words: String,
    /// There is a small picture of the place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub small: bool,
    /// It answers the question at this number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<u32>,
    #[serde(default)]
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// The version it was made in, and where the place is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<Now>,
    /// Where the place is now, told before the version was there: `now` takes it at the end of the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    moved: Option<Place>,
    /// The question it answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    asked: Option<String>,
}

/// Where a mark's place is in the version made by it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Now {
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

/// The marks of one message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Set {
    /// `m-` and 12 hex digits.
    pub id: String,
    /// The general words that came with them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    pub marks: Vec<Mark>,
}

/// A mark as a screen sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct Given {
    pub result: String,
    pub version: u32,
    pub place: Option<Place>,
    pub words: String,
    /// The held file that is its small picture.
    pub shot: Option<String>,
    pub answer: Option<u32>,
}

/// What an agent says became of a mark.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub n: u32,
    pub state: State,
    pub words: Option<String>,
    /// Where the place is now.
    pub at: Option<Place>,
    pub options: Vec<String>,
}

/// How far the marks of a run are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Count {
    /// Those something was said of.
    pub done: usize,
    pub of: usize,
}

/// How a run's marks ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Ended {
    pub done: usize,
    pub asks: usize,
    pub left: usize,
    pub of: usize,
}

/// The marks of a run that is over, for the line that says so: the messages they came in, and how they ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunMarks {
    pub lines: Vec<i64>,
    #[serde(flatten)]
    pub ended: Ended,
}

/// A mark of a result with the line it came in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OfResult {
    pub line: i64,
    #[serde(flatten)]
    pub mark: Mark,
}

impl Mark {
    /// As a screen gets it: what is kept for ourselves stays here.
    pub fn shown(mut self) -> Mark {
        (self.moved, self.asked) = (None, None);
        self
    }
}

fn beginning(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

/// The marks of a phrase's body, or why the message cannot go: too many, too long, one with no words.
pub fn given_of(body: &Value) -> Result<Vec<Given>, ApiError> {
    let Some(sent) = body.get("marks").and_then(Value::as_array).filter(|marks| !marks.is_empty()) else {
        return Ok(Vec::new());
    };
    if sent.len() > MARKS_MOST {
        return Err(ApiError::bad_request(crate::tr!(works::marks_too_many, most = MARKS_MOST)));
    }
    let mut all = 0;
    let mut given = Vec::new();
    for (at, mark) in sent.iter().enumerate() {
        let text = |key: &str| mark.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
        let number = |key: &str| mark.get(key).and_then(Value::as_u64).and_then(|number| u32::try_from(number).ok());
        let result = text("result").ok_or_else(|| ApiError::field("marks", "`result`"))?;
        let words = text("words")
            .ok_or_else(|| ApiError::bad_request(crate::tr!(works::mark_without_words, number = at + 1)))?;
        let long = words.chars().count();
        if long > WORDS_MOST {
            let refused = crate::tr!(works::mark_too_long, number = at + 1, most = WORDS_MOST);
            return Err(ApiError::bad_request(refused));
        }
        all += long;
        given.push(Given {
            result: result.to_string(),
            version: number("version").unwrap_or_default(),
            place: mark.get("place").and_then(Place::read),
            words: words.to_string(),
            shot: text("shot").map(str::to_string),
            answer: number("answer").filter(|n| *n > 0),
        });
    }
    if all > WORDS_ALL {
        return Err(ApiError::bad_request(crate::tr!(works::marks_too_long, most = WORDS_ALL)));
    }
    Ok(given)
}

/// The sets of marks a run got: with the words it began by, and with those added.
pub fn sets_of(work: &Work) -> Vec<String> {
    let added = work.notes.iter().filter_map(|note| note.origin.marks.as_ref());
    let mut sets: Vec<String> = work.origin.marks.iter().chain(added).map(|marks| marks.set.clone()).collect();
    sets.dedup();
    sets
}

/// How a thing opens, for a mark's `look`.
fn look(kept: &Kept) -> String {
    let look = (kept.kind == made::FILE).then(|| json!(look_of(&kept.of.id)));
    look.as_ref().and_then(Value::as_str).unwrap_or(&kept.kind).to_string()
}

fn place_words(words: &'static MarkWords) -> PlaceWords<'static> {
    PlaceWords { page: words.page, cell: words.cell, cells: words.cells, sheet: words.sheet, ..EXACTLY }
}

/// A phrase's origin as a model that opens no files reads it: the marks with no paths of this computer, and without the
/// rule for whoever does them.
pub(super) fn for_model(origin: &Origin) -> Origin {
    let mut origin = origin.clone();
    if let Some(marks) = &mut origin.marks {
        let path = |line: &&str| line.strip_prefix("- ").is_some_and(|place| Path::new(place).is_absolute());
        let kept = marks.words.lines().filter(|line| !path(line) && *line != RULE);
        marks.words = kept.collect::<Vec<_>>().join("\n").trim_end().to_string();
    }
    origin
}

/// The marks of a line, as a screen gets them.
pub fn of_message(line: &Message) -> Option<Set> {
    let set = serde_json::from_value::<Set>(line.marks.clone()?).ok()?;
    Some(Set { marks: set.marks.into_iter().map(Mark::shown).collect(), ..set })
}

impl Set {
    /// What a person's line says: their general words, then the marks by their numbers. Longer than `most`, every
    /// mark gives up the same.
    pub fn text(&self, most: usize) -> String {
        let words = self.words.trim();
        let several = self.things().len() > 1;
        let mut lines: Vec<(String, &str)> = Vec::new();
        let mut thing = None;
        for mark in &self.marks {
            let mut head = String::new();
            if several && thing != Some(&mark.result) {
                head = format!("«{}»\n", mark.title);
                thing = Some(&mark.result);
            }
            head.push_str(&format!("{}. ", mark.n));
            if let Some(place) = &mark.said_place {
                head.push_str(&format!("{place}: "));
            }
            lines.push((head, mark.words.as_str()));
        }
        let own = words.chars().count() + 2 + lines.iter().map(|(head, _)| head.chars().count() + 1).sum::<usize>();
        let lengths: Vec<usize> = lines.iter().map(|(_, words)| words.chars().count()).collect();
        let shares = shares(&lengths, most.saturating_sub(own));
        let said = lines.iter().zip(&lengths).zip(&shares).map(|(((head, words), length), share)| {
            if length <= share {
                return format!("{head}{words}");
            }
            let cut: String = words.chars().take(share.saturating_sub(1)).collect();
            format!("{head}{}…", cut.trim_end())
        });
        let said = said.collect::<Vec<_>>().join("\n");
        if words.is_empty() {
            said
        } else {
            format!("{words}\n\n{said}")
        }
    }

    /// The things it is on, in order.
    fn things(&self) -> Vec<&str> {
        let mut things: Vec<&str> = Vec::new();
        for mark in &self.marks {
            if !things.contains(&mark.result.as_str()) {
                things.push(&mark.result);
            }
        }
        things
    }

    /// What it is called where a name is needed and the person gave no words: «Правки: Ролик про дом».
    pub fn title(&self, pack: &'static Pack) -> String {
        match self.things().len() {
            1 => fill(pack.marks.title, &[("title", &self.marks[0].title)]),
            count => fill(pack.marks.title_several, &[("count", &count.to_string())]),
        }
    }
}

/// The marks of the home's messages.
pub struct Marks {
    db: Arc<Db>,
    /// `DATA_DIR/talk/marks`. None: a station keeps no pictures.
    folder: Option<PathBuf>,
    /// The sets whose line is not written: the message is being answered, or the words are not kept.
    held: Mutex<HashMap<String, Set>>,
}

impl Marks {
    /// `talk`: the talk's folder in DATA_DIR.
    pub fn new(db: Arc<Db>, talk: Option<PathBuf>) -> Arc<Marks> {
        Arc::new(Marks { db, folder: talk.map(|talk| talk.join(FOLDER)), held: Mutex::default() })
    }

    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<String, Set>> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn hold(&self, set: Set) {
        let mut held = self.held();
        if held.len() >= HELD_MOST {
            // The oldest message of those with the least to tell is not known: any whose run is long over goes.
            if let Some(id) = held.keys().next().cloned() {
                held.remove(&id);
            }
        }
        held.insert(set.id.clone(), set);
    }

    fn lines(&self, which: &str, with: &[&dyn rusqlite::ToSql]) -> Vec<(i64, String, Set)> {
        let read = self.db.with(|c| {
            let mut asked = c.prepare_cached(&format!(
                "SELECT id, thread_id, marks FROM talk_messages WHERE marks IS NOT NULL AND {which} ORDER BY id"
            ))?;
            let rows = asked.query_map(with, |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        });
        let lines = read.unwrap_or_else(|error| {
            tracing::warn!(target: "talk", "the marks are not read: {error}");
            Vec::new()
        });
        lines
            .into_iter()
            .filter_map(|(line, thread, set)| Some((line, thread, serde_json::from_str(&set).ok()?)))
            .collect()
    }

    /// The set of this id, with the line and the chat it stands in.
    fn found(&self, set: &str) -> Option<(Option<(i64, String)>, Set)> {
        if let Some(held) = self.held().get(set) {
            return Some((None, held.clone()));
        }
        let (line, thread, set) = self.lines("json_extract(marks, '$.id') = ?1", &[&set]).pop()?;
        Some((Some((line, thread)), set))
    }

    pub fn get(&self, set: &str) -> Option<Set> {
        self.found(set).map(|(_, set)| set)
    }

    /// The set as its line is to keep it.
    pub fn for_line(&self, set: &str) -> Option<Value> {
        self.held().get(set).map(|set| json!(set))
    }

    /// Its line is written: it stands there now, and is not held any more.
    pub fn placed(&self, set: &str, written: &Value) {
        let Some(last) = self.held().remove(set) else { return };
        // Told of between the two.
        if json!(last) != *written {
            self.change(set, |set| {
                *set = last;
                true
            });
        }
    }

    /// The message did not go (stopped before a word was said): its marks go back into the person's list.
    pub fn drop_set(&self, set: &str) {
        if self.held().remove(set).is_some() {
            if let Some(folder) = self.set_folder(set) {
                let _ = std::fs::remove_dir_all(folder);
            }
        }
    }

    fn set_folder(&self, set: &str) -> Option<PathBuf> {
        let own =
            set.strip_prefix("m-").is_some_and(|hex| hex.len() == 12 && hex.bytes().all(|c| c.is_ascii_hexdigit()));
        self.folder.as_ref().filter(|_| own).map(|folder| folder.join(set))
    }

    /// A mark's small picture.
    pub fn small(&self, set: &str, n: u32) -> Option<PathBuf> {
        self.set_folder(set).map(|folder| folder.join(format!("{n}.jpg"))).filter(|file| file.is_file())
    }

    /// The marks of a line and the id of their set.
    pub fn of_line(&self, line: i64) -> Option<Set> {
        self.lines("id = ?1", &[&line]).pop().map(|(_, _, set)| set)
    }

    /// Every mark ever made on a result, with its line and its chat, the oldest first.
    pub fn on_result(&self, result: &str) -> Vec<(String, OfResult)> {
        self.lines("instr(marks, ?1) > 0", &[&result])
            .into_iter()
            .flat_map(|(line, thread, set)| {
                let its = set.marks.into_iter().filter(|mark| mark.result == result);
                its.map(move |mark| (thread.clone(), OfResult { line, mark: mark.shown() })).collect::<Vec<_>>()
            })
            .collect()
    }

    /// The number the next mark gets: after the biggest one on any of these results and in this task.
    pub fn next(&self, results: &[String], task: Option<&str>) -> u32 {
        let of = |set: &Set, whole: bool| {
            let its = set.marks.iter().filter(|mark| whole || results.contains(&mark.result));
            its.map(|mark| mark.n).max().unwrap_or_default()
        };
        let held = self.held().values().map(|set| of(set, false)).max().unwrap_or_default();
        let kept = results
            .iter()
            .flat_map(|result| self.lines("instr(marks, ?1) > 0", &[result]))
            .map(|(_, _, set)| of(&set, false));
        let in_task = task.map(|task| self.lines("task = ?1", &[&task])).unwrap_or_default();
        let in_task = in_task.iter().map(|(_, _, set)| of(set, true));
        kept.chain(in_task).max().unwrap_or_default().max(held) + 1
    }

    /// Changes a set where it stands. The chat whose line changed. `change` runs inside the write: what it needs from the
    /// base is read before, or it waits for itself forever.
    fn change(&self, set: &str, change: impl FnOnce(&mut Set) -> bool) -> Option<String> {
        {
            let mut held = self.held();
            if let Some(held) = held.get_mut(set) {
                change(held);
                return None;
            }
        }
        let changed = self.db.transaction(|t| {
            let row = t
                .query_row(
                    "SELECT id, thread_id, marks FROM talk_messages
                     WHERE marks IS NOT NULL AND json_extract(marks, '$.id') = ?1",
                    [set],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)),
                )
                .optional()?;
            let Some((line, thread, kept)) = row else { return Ok(None) };
            let Ok(mut set) = serde_json::from_str::<Set>(&kept) else { return Ok(None) };
            if !change(&mut set) {
                return Ok(None);
            }
            t.execute("UPDATE talk_messages SET marks = ?2 WHERE id = ?1", params![line, json!(set).to_string()])?;
            Ok(Some(thread))
        });
        changed.unwrap_or_else(|error| {
            tracing::warn!(target: "talk", "marks are not written: {error}");
            None
        })
    }

    /// What an agent says of marks by their numbers, in all the sets of its task. The numbers it does not have, and the
    /// chats whose lines changed.
    pub fn told(&self, sets: &[String], told: &[Told]) -> (Vec<u32>, HashSet<String>) {
        let mut unknown: HashSet<u32> = told.iter().map(|one| one.n).collect();
        let mut chats = HashSet::new();
        for set in sets {
            let chat = self.change(set, |set| {
                let mut changed = false;
                for mark in &mut set.marks {
                    let Some(one) = told.iter().rev().find(|one| one.n == mark.n) else { continue };
                    unknown.remove(&mark.n);
                    mark.state = one.state;
                    mark.said = one.words.as_deref().map(|words| beginning(words, SAID_MOST));
                    mark.options = match one.state {
                        State::Asks => one.options.iter().map(|one| beginning(one, OPTION_MOST)).collect(),
                        _ => Vec::new(),
                    };
                    mark.options.retain(|option| !option.is_empty());
                    mark.options.truncate(OPTIONS_MOST);
                    if one.at.is_some() {
                        mark.moved = one.at.clone();
                    }
                    changed = true;
                }
                changed
            });
            chats.extend(chat);
        }
        let mut unknown: Vec<u32> = unknown.into_iter().collect();
        unknown.sort_unstable();
        (unknown, chats)
    }

    /// The questions these answers are to: they wait for the agent again.
    fn answered(&self, sets: &[String], numbers: &[u32]) -> HashSet<String> {
        let waits = |mark: &Mark| mark.state == State::Asks && numbers.contains(&mark.n);
        let again = |set: &String| {
            self.change(set, |set| {
                let asked = set.marks.iter_mut().filter(|mark| waits(mark));
                asked.map(|mark| (mark.state, mark.options) = (State::Wait, Vec::new())).count() > 0
            })
        };
        sets.iter().filter_map(again).collect()
    }

    /// The marks of these sets by their numbers: one that was answered stands once, as it is last.
    fn all(&self, sets: &[String]) -> BTreeMap<u32, Mark> {
        sets.iter().filter_map(|set| self.get(set)).flat_map(|set| set.marks).map(|mark| (mark.n, mark)).collect()
    }

    /// The numbers nothing was said of yet.
    pub fn waiting(&self, sets: &[String]) -> Vec<u32> {
        self.all(sets).into_iter().filter(|(_, mark)| mark.state == State::Wait).map(|(n, _)| n).collect()
    }

    /// How far a run's marks are; none: it got none.
    pub fn count(&self, work: &Work) -> Option<Count> {
        let marks = self.all(&sets_of(work));
        let done = marks.values().filter(|mark| mark.state != State::Wait).count();
        (!marks.is_empty()).then_some(Count { done, of: marks.len() })
    }

    /// How a run's marks ended, when its agent told of them by their numbers.
    pub fn ended(&self, work: &Work) -> Option<Ended> {
        let marks = self.all(&sets_of(work));
        let of = |state: State| marks.values().filter(|mark| mark.state == state).count();
        let ended = Ended { done: of(State::Done), asks: of(State::Asks), left: of(State::Left), of: marks.len() };
        (ended.done + ended.asks + ended.left > 0).then_some(ended)
    }

    /// What a run's end says of its marks; none: it had none, or its agent told nothing of them by their numbers.
    pub fn of_run(&self, work: &Work) -> Option<RunMarks> {
        let sets = sets_of(work);
        if sets.is_empty() {
            return None;
        }
        let ended = self.ended(work)?;
        let lines = sets.iter().filter_map(|set| self.found(set)?.0).map(|(line, _)| line).collect();
        Some(RunMarks { lines, ended })
    }

    /// A run ended: its marks know the version made by it, and those it told nothing of are read from the numbers of
    /// its answer. The chats whose lines changed.
    pub fn run_over(&self, work: &Work, results: &Results) -> HashSet<String> {
        let mut chats = HashSet::new();
        if !matches!(work.state, WorkState::Done | WorkState::Ready) {
            return chats;
        }
        let answer = work.result.as_ref().map(|result| result.data.as_deref().unwrap_or(&result.line)).unwrap_or("");
        let numbered: HashMap<u32, String> = mark::by_numbers(answer).into_iter().collect();
        let made = |mark: Mark| {
            let its = results.versions(&mark.result).into_iter();
            its.filter(|version| version.work.as_deref() == Some(&work.id) && version.version > mark.version)
                .map(|version| (mark.n, version.version))
                .max()
        };
        for set in sets_of(work) {
            let versions: HashMap<u32, u32> =
                self.get(&set).into_iter().flat_map(|set| set.marks).filter_map(made).collect();
            chats.extend(self.change(&set, |set| {
                let mut changed = false;
                for mark in set.marks.iter_mut().filter(|mark| matches!(mark.state, State::Wait | State::Done)) {
                    let version = versions.get(&mark.n).copied();
                    if mark.state == State::Wait {
                        let said = numbered.get(&mark.n).map(|said| beginning(said, SAID_MOST));
                        mark.state = match &said {
                            Some(said) if said.ends_with('?') => State::Asks,
                            Some(_) if version.is_some() => State::Done,
                            _ => State::Said,
                        };
                        mark.said = said;
                        changed = true;
                    }
                    let now = version.filter(|_| mark.state == State::Done);
                    if let Some(version) = now.filter(|_| mark.now.is_none()) {
                        mark.now = Some(Now { version, place: mark.moved.take() });
                        changed = true;
                    }
                }
                changed
            }));
        }
        chats
    }

    /// The marks of a phrase that was answered with no work begun: what the answer says at a number is said of its mark,
    /// and the rest is in the answer.
    pub(super) fn answered_here(&self, set: &str, answer: &str) {
        let numbered: HashMap<u32, String> = mark::by_numbers(answer).into_iter().collect();
        self.change(set, |set| {
            for mark in set.marks.iter_mut().filter(|mark| mark.state == State::Wait) {
                mark.said = numbered.get(&mark.n).map(|said| beginning(said, SAID_MOST));
                mark.state = State::Said;
            }
            true
        });
    }

    /// The small pictures for a model that sees, with their numbers.
    pub fn pictures(&self, set: &str) -> Vec<(u32, LlmPicture)> {
        let Some(set) = self.get(set) else { return Vec::new() };
        let small = set.marks.iter().filter(|mark| mark.small);
        small
            .filter_map(|mark| Some((mark.n, std::fs::read(self.small(&set.id, mark.n)?).ok()?)))
            .take(SEEN_MOST)
            .map(|(n, bytes)| (n, LlmPicture::jpeg(bytes)))
            .collect()
    }

    /// Pictures whose line is gone, and the agents' copies of a week ago.
    pub fn sweep(&self, copies: Option<&Path>) {
        let older = |entry: &std::fs::DirEntry, than: Duration| {
            let made = entry.metadata().and_then(|about| about.modified()).ok();
            made.and_then(|made| SystemTime::now().duration_since(made).ok()).is_some_and(|age| age > than)
        };
        let folders = |of: Option<&Path>| {
            let entries = of.and_then(|of| std::fs::read_dir(of).ok()).into_iter().flatten().flatten();
            entries.map(|entry| (entry.file_name().to_string_lossy().to_string(), entry)).collect::<Vec<_>>()
        };
        for (name, entry) in folders(self.folder.as_deref()) {
            if self.set_folder(&name).is_some() && older(&entry, NEW_FOR) && self.found(&name).is_none() {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        for (name, entry) in folders(copies) {
            if self.set_folder(&name.replacen(COPIES, "m-", 1)).is_some()
                && name.starts_with(COPIES)
                && older(&entry, COPIES_STAY)
            {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

impl TalkLayer {
    /// The home's marks, once the gateway has given them.
    pub fn marks(&self) -> Option<&Arc<Marks>> {
        self.marks.get()
    }

    pub fn set_marks(&self, marks: Arc<Marks>) {
        let _ = self.marks.set(marks);
    }

    /// The things these marks are on, each once, in the order they came. One that is gone or not this person's to see
    /// refuses them all: the words would be about nothing.
    pub fn marked(&self, principal: &Principal, given: &[Given]) -> Result<Vec<Kept>, ApiError> {
        let gone = || ApiError::not_found(crate::tr!(works::marked_is_gone));
        let results = self.results().ok_or_else(gone)?;
        let mut things: Vec<Kept> = Vec::new();
        for mark in given {
            if things.iter().any(|known| known.id == mark.result) {
                continue;
            }
            let kept = results.get(&mark.result).filter(|kept| kept.shown_to(&super::chat::owner_of(principal)));
            let kept = kept.ok_or_else(gone)?;
            if kept.removed_at.is_some() {
                return Err(ApiError::not_found(crate::tr!(works::marked_was_removed, title = kept.title)));
            }
            things.push(kept);
        }
        Ok(things)
    }

    /// The marks of a phrase take their numbers and go with it. `things`: as `marked` gave them.
    pub fn mark(
        &self,
        principal: &Principal,
        origin: &Origin,
        words: &str,
        given: Vec<Given>,
        things: &[Kept],
    ) -> Option<Marked> {
        let (marks, results) = (self.marks()?, self.results()?);
        let pack = pack::of(self.lang_of_origin(origin));
        let files = self.chat().and_then(|chat| chat.files());
        let ids: Vec<String> = things.iter().map(|kept| kept.id.clone()).collect();
        let sets = self.sets_of_task(origin.task.as_deref());
        let asked = marks.all(&sets);
        let (answers, new): (Vec<Given>, Vec<Given>) = given.into_iter().partition(|mark| mark.answer.is_some());
        let first = marks.next(&ids, origin.task.as_deref());
        let numbers = answers.iter().filter_map(|mark| mark.answer).collect::<Vec<u32>>();
        let new = mark::in_order(new, |mark| (mark.result.clone(), mark.place.clone()));
        let numbered = numbers.iter().copied().zip(answers).chain((first..).zip(new));

        let id = format!("m-{}", random_hex(6));
        let folder = marks.set_folder(&id);
        let places = place_words(pack.marks);
        let mut set = Set { id: id.clone(), words: words.trim().to_string(), marks: Vec::new() };
        for (n, mark) in numbered {
            let Some(kept) = things.iter().find(|kept| kept.id == mark.result) else { continue };
            let version = results.version(&kept.id, mark.version).map_or(kept.version, |version| version.version);
            let shot = mark.shot.as_deref().zip(files.as_ref()).zip(folder.as_deref());
            let small =
                shot.is_some_and(|((shot, files), folder)| keep_shot(files.as_ref(), principal, shot, folder, n));
            set.marks.push(Mark {
                n,
                result: kept.id.clone(),
                version,
                title: kept.title.clone(),
                look: look(kept),
                said_place: mark.place.as_ref().and_then(|place| place.for_people(&places)),
                place: mark.place,
                words: mark.words,
                small,
                asked: mark.answer.and_then(|n| asked.get(&n)?.said.clone()),
                answer: mark.answer,
                state: State::Wait,
                said: None,
                options: Vec::new(),
                now: None,
                moved: None,
            });
        }
        let told = self.marks_words(&set, things, results, files.as_deref());
        let on: Vec<About> = set
            .things()
            .into_iter()
            .filter_map(|thing| {
                let version = set.marks.iter().find(|mark| mark.result == thing)?.version;
                Some(About { result: thing.to_string(), version, place: None, words: None })
            })
            .collect();
        self.marks_sent(&set, origin, principal);
        marks.hold(set);
        for chat in marks.answered(&sets, &numbers) {
            self.chat_changed(&chat);
        }
        Some(Marked { set: id, on, words: told })
    }

    /// The marks in words for whoever does them: the things one after another, each mark by its number with its exact
    /// place and its small picture, and where the files lie.
    fn marks_words(&self, set: &Set, things: &[Kept], results: &Results, files: Option<&dyn TalkFiles>) -> String {
        let copies = files.and_then(|files| files.copies_folder());
        let copies = copies.map(|folder| folder.join(set.id.replacen("m-", COPIES, 1)));
        let marks = self.marks();
        let picture = |mark: &Mark| {
            let small = marks.filter(|_| mark.small)?.small(&set.id, mark.n)?;
            let copy = copies.as_ref()?.join(format!("{}.jpg", mark.n));
            std::fs::create_dir_all(copy.parent()?).ok()?;
            std::fs::copy(small, &copy).ok()?;
            Some(copy)
        };
        let mut lines: Vec<String> = Vec::new();
        for kept in things {
            let its: Vec<&Mark> = set.marks.iter().filter(|mark| mark.result == kept.id).collect();
            let Some(first) = its.first() else { continue };
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push(format!("Marks on “{}”, version {} of {}:", kept.title, first.version, kept.version));
            for mark in &its {
                let mut line = format!("{}. ", mark.n);
                if let Some(place) = &mark.place {
                    line.push_str(&format!("{}: ", place.exactly(&EXACTLY)));
                }
                if let Some(question) = &mark.asked {
                    line.push_str(&format!("(the answer to “{question}”) "));
                }
                if mark.version != first.version {
                    line.push_str(&format!("(seen in version {}) ", mark.version));
                }
                line.push_str(&mark.words.replace('\n', " "));
                lines.push(line);
                lines.extend(picture(mark).map(|copy| format!("- {}", copy.display())));
            }
            let about = About { result: kept.id.clone(), version: first.version, place: None, words: None };
            if let Some(thing) = self.pointed(about).words {
                lines.push(format!("[This is {thing}.]"));
            }
            if results::is_file(&kept.kind) {
                lines.extend(results.place_of(&kept.of.id).map(|place| format!("- {}", place.display())));
            }
        }
        lines.extend([String::new(), RULE.to_string()]);
        lines.join("\n")
    }

    /// Marks go to the agent of their task: into its run that goes on, or into a new one. What is said of it.
    pub(super) async fn give_marks(&self, origin: Origin, work: &Work, words: &str) -> String {
        let lang = self.lang_of_origin(&origin);
        let pack = pack::of(lang);
        let set = origin.marks.as_ref().and_then(|marks| self.marks()?.get(&marks.set));
        let count = set.map(|set| set.marks.len()).unwrap_or_default();
        let since = crate::utils::time::now_ms();
        let said = match self.add(origin.clone(), words, Some(&work.id), false).await {
            Ok(said) => said,
            Err(refused) => return refused.for_person(pack),
        };
        // They wait for their turn, or for the end of the agent's answer: that is what is said.
        let taken = self.touched_since(&origin, since).and_then(|id| self.works().get(&id));
        let waits =
            |taken: &Work| taken.state.queued() || (taken.id == work.id && self.read_after(taken, lang).is_some());
        match taken {
            Some(taken) if !waits(&taken) => fill(pack.marks.doing, &[("count", &count.to_string())]),
            _ => said,
        }
    }

    /// The sets of marks of a task: of every run of it.
    fn sets_of_task(&self, task: Option<&str>) -> Vec<String> {
        let runs = task.map(|task| self.works().in_task(task)).unwrap_or_default();
        let mut sets: Vec<String> = Vec::new();
        for set in runs.iter().flat_map(sets_of) {
            if !sets.contains(&set) {
                sets.push(set);
            }
        }
        sets
    }

    /// An agent tells what became of marks of its task (`marks_done`). The numbers there are none of.
    pub fn marks_told(&self, work: &Work, told: &[Told]) -> Vec<u32> {
        let Some(marks) = self.marks() else { return told.iter().map(|one| one.n).collect() };
        let sets = self.sets_of_task(Some(&work.task));
        let (unknown, chats) = marks.told(&sets, told);
        self.marks_moved(work, chats);
        unknown
    }

    /// A run ended, and its things are written down.
    pub(super) fn marks_over(&self, work: &Work) {
        let (Some(marks), Some(results)) = (self.marks(), self.results()) else { return };
        if sets_of(work).is_empty() {
            return;
        }
        let chats = marks.run_over(work, results);
        self.marks_moved(work, chats);
        let ended = marks.ended(work).unwrap_or_default();
        self.marks_event(
            work.course.as_deref(),
            Some(&work.id),
            kinds::MARKS_DONE,
            How::Told,
            work.system.as_deref(),
            json!(ended),
        );
    }

    fn marks_moved(&self, work: &Work, chats: HashSet<String>) {
        for chat in chats {
            self.chat_changed(&chat);
        }
        self.doing_moved(&work.id);
    }

    fn chat_changed(&self, thread: &str) {
        if let Some(chat) = self.chat() {
            chat.changed(thread);
        }
    }

    /// The hub's own line for a run with many marks, each told of by its number: «Сделал 22 из 24. …».
    pub(super) fn marks_line(&self, work: &Work) -> Option<String> {
        let ended = self.marks()?.ended(work).filter(|ended| ended.of > LINE_BY_LINE)?;
        let words = pack::of(self.lang_of_work(work)).marks;
        let count = |pattern: &str, count: usize| {
            fill(pattern, &[("count", &count.to_string()), ("of", &ended.of.to_string())])
        };
        let mut line = count(words.ended, ended.done);
        for (pattern, number) in [(words.ended_asks, ended.asks), (words.ended_left, ended.left)] {
            if number > 0 {
                line.push(' ');
                line.push_str(&count(pattern, number));
            }
        }
        Some(line)
    }

    fn marks_sent(&self, set: &Set, origin: &Origin, principal: &Principal) {
        let mut looks: BTreeMap<&str, usize> = BTreeMap::new();
        for mark in &set.marks {
            *looks.entry(mark.look.as_str()).or_default() += 1;
        }
        let who = course::person(&principal.id);
        let answers = set.marks.iter().filter(|mark| mark.answer.is_some()).count();
        let data =
            json!({ "count": set.marks.len(), "things": set.things().len(), "looks": looks, "answers": answers });
        let work = origin.task.as_deref().and_then(|task| self.works().in_task(task).pop());
        let course = work.and_then(|work| work.course);
        self.marks_event(course.as_deref(), None, kinds::MARKS_SENT, How::Said, Some(&who), data);
    }

    fn marks_event(
        &self,
        course: Option<&str>,
        work: Option<&str>,
        kind: &'static str,
        how: How,
        who: Option<&str>,
        data: Value,
    ) {
        let Some(db) = self.works().db().cloned() else { return };
        let mut event =
            Event::new(course.unwrap_or(course::NONE), kind, who.unwrap_or(course::DUOWAVE).to_string(), how)
                .data(data);
        if let Some(work) = work {
            event = event.work(work.to_string());
        }
        db.course().write(event);
    }
}

/// A small picture a screen made of a place, as we keep it. Whether it is there now.
fn keep_shot(files: &dyn TalkFiles, principal: &Principal, shot: &str, folder: &Path, n: u32) -> bool {
    let made =
        files.held_bytes(principal, shot).and_then(|bytes| preview::of_bytes(&bytes, SHOT_SIDE)).and_then(|jpeg| {
            std::fs::create_dir_all(folder)
                .and_then(|()| std::fs::write(folder.join(format!("{n}.jpg")), jpeg))
                .map_err(|error| error.to_string())
        });
    let _ = files.forget(principal, shot);
    if let Err(error) = &made {
        tracing::info!(target: "talk", "a mark goes with no small picture: {error}");
    }
    made.is_ok()
}
