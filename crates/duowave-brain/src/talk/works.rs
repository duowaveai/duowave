//! The records of works (docs/plans/audio-interface.md, «Запись работы»): one per work, from what was asked to what
//! came of it — the whole wish, what was added on the way, how it ended, the question it waits on, where it was asked.
//! The thread of a conversation is the work itself: nothing to open, nothing to close. For an app the draft's card
//! and the apps' history go on from it; a new version of a finished thing is a new record with the same `target`.
//!
//! What this file keeps for the works to come (docs/plans/audio-interface.md, «Задел на несколько дел»):
//!
//! 1. a work is found only by its id — no list here assumes a device has one work;
//! 2. the thing in focus is computed (`focus`), never kept in a record;
//! 3. the record is flat and grows by fields: a project and a parent work are two more fields of a later migration;
//! 4. an executor starts a work through the same layer a tool does, with an origin of its own;
//! 5. the numbers are here, in one place.
//!
//! The table is `works` (migration 0012). A work that was going on when the gateway stopped becomes `interrupted` at
//! the next start. Then the layer decides (docs/plans/always-on.md, section 10, `TalkLayer::restarted`): one whose
//! executor resumes its own session goes on where it was, a thing of the workshop is asked about once, the rest stay
//! interrupted. Each record written writes its row of the home's search too
//! (search_sources.rs), and a work dropped after a month leaves it. An agent's card of a work is kept with it (`card`,
//! migration 0023, docs/plans/own-agent/result-cards.md).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::origin::{Origin, Via};
use crate::core::danger::Danger;
use crate::storage::Db;
use crate::utils::time::now_ms;

/// The Workshop's own builds going on at once (talk/builds.rs).
pub const AT_ONCE: usize = 2;
/// A new work by voice at most this often from one device.
pub const NEW_EVERY_MS: u64 = 2 * 60_000;
/// New works by voice a day (additions and edits do not count).
pub const NEW_PER_DAY: usize = 10;
/// A wish like a thing of this long ago is a question: edit it, or make a new one? (`windows.rs`)
pub const SIMILAR_MS: u64 = super::windows::SIMILAR;
/// Ended works are kept this long.
const KEPT_MS: u64 = 30 * 24 * 60 * 60_000;
/// What a record keeps of a wish and of a note.
const BRIEF: usize = 4000;
const NOTE: usize = 1000;
const TITLE: usize = 80;

/// What a work is about: an app the workshop makes.
pub const APP: &str = "app";
/// A background tool's call (docs/plans/long-tools.md, point 2): its own count, no day's limit — the service counts
/// the money itself.
pub const TOOL: &str = "tool";
/// The executor's name in the records.
pub const WORKSHOP: &str = "workshop";
/// An app's long task begun in a conversation (docs/plans/long-tools.md, point 4): limited by the app's own budget.
pub const TASK: &str = "task";
/// Background tools' works at once; the next one waits in the queue (the owner's default 2).
pub const TOOLS_AT_ONCE: usize = 3;
/// A work in a work folder (docs/plans/router-and-works.md, 10): an agent in its copy of the folder, for hours.
pub const FOLDER: &str = "folder";
/// Works in folders at once on the helper; the next one waits in the queue (decision 16).
pub const FOLDERS_AT_ONCE: usize = 1;
/// A work a work system leads by its own rules (docs/plans/work-systems.md): Claude Code run by hand, bb, T3 Code.
/// It counts against none of our limits (decision 16): the system keeps its own.
pub const SYSTEM: &str = "system";
/// A command on this Mac's screen (docs/plans/touch.md): «Управление экраном» moves the one mouse there is, so one at a
/// time; the next waits in the queue. No day's limit: every step is allowed or asked by «Что можно на экране».
pub const TOUCH: &str = "touch";
/// Works on the screen at once: one mouse.
pub const TOUCHES_AT_ONCE: usize = 1;

/// Which works count together against the limits: the things made (apps), the background tools, the apps' tasks, the
/// works in folders — those have their own count, and their new ones by voice count with the apps' for the day.
fn pool(kind: &str) -> u8 {
    match kind {
        TOOL => 1,
        TASK => 2,
        FOLDER => 3,
        SYSTEM => 4,
        TOUCH => 5,
        _ => 0,
    }
}

/// Where a work is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkState {
    /// Waits for its turn: the limits held it (two at once, a new one by voice once in two minutes); it starts by
    /// itself (docs/plans/audio-interface.md, «Доводка после проверки руками 14.11», 5).
    Queued,
    Working,
    /// Held by a person (docs/plans/projects-board.md, §6): not going and not ended. It holds no place among the works
    /// at once, a restart leaves it paused, and nothing ends it by itself.
    Paused,
    Ready,
    Unfinished,
    Failed,
    Stopped,
    Interrupted,
    Done,
}

impl WorkState {
    pub fn as_str(self) -> &'static str {
        match self {
            WorkState::Queued => "queued",
            WorkState::Working => "working",
            WorkState::Paused => "paused",
            WorkState::Ready => "ready",
            WorkState::Unfinished => "unfinished",
            WorkState::Failed => "failed",
            WorkState::Stopped => "stopped",
            WorkState::Interrupted => "interrupted",
            WorkState::Done => "done",
        }
    }

    pub fn parse(text: &str) -> Option<WorkState> {
        [
            WorkState::Queued,
            WorkState::Working,
            WorkState::Paused,
            WorkState::Ready,
            WorkState::Unfinished,
            WorkState::Failed,
            WorkState::Stopped,
            WorkState::Interrupted,
            WorkState::Done,
        ]
        .into_iter()
        .find(|state| state.as_str() == text)
    }

    /// The executor is at it now.
    pub fn going(self) -> bool {
        self == WorkState::Working
    }

    /// It waits for its turn.
    pub fn queued(self) -> bool {
        self == WorkState::Queued
    }

    /// A person paused it.
    pub fn paused(self) -> bool {
        self == WorkState::Paused
    }

    /// Its doer's news of it going on are taken: a plan, a step, a question, a thing made. Only a work going or
    /// waiting for its turn takes them. A held one takes none: its run was cut, and what its doer sends after the
    /// hold comes late (the hand checks of 20.12: a held agent went on, asked, and finished every step of a work
    /// the person had stopped); an ended one none either (docs/plans/continuous-talk-b9-fixes.md, layer 1).
    pub fn takes_news(self) -> bool {
        self.going() || self.queued()
    }
}

/// What a thing becomes: a widget of the desk, a skill, a game, a theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Face {
    Widget,
    Skill,
    Game,
    Theme,
}

impl Face {
    pub fn parse(text: &str) -> Option<Face> {
        match text {
            "widget" => Some(Face::Widget),
            "skill" | "plugin" => Some(Face::Skill),
            "game" | "quiz" => Some(Face::Game),
            "theme" => Some(Face::Theme),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Face::Widget => "widget",
            Face::Skill => "skill",
            Face::Game => "game",
            Face::Theme => "theme",
        }
    }

    /// Its place in a pack's `Faces`.
    pub fn index(self) -> usize {
        match self {
            Face::Widget => 0,
            Face::Skill => 1,
            Face::Game => 2,
            Face::Theme => 3,
        }
    }
}

/// Something said to a work on the way: «и ещё кнопку…».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub text: String,
    pub at: u64,
    pub origin: Origin,
    /// When the executor took it in (the agent read it between its steps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_at: Option<u64>,
    /// The journal's request of the turn it was said in (docs/plans/continuous-talk-b9.md, step 5): the person's line
    /// of that request in the chat is marked by what became of it. None — said with no request, or kept before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    /// The number of the plan's entry its doer made of it (step 5): «учтено», and «сделано» once that entry is done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<u32>,
}

impl Note {
    /// The words as the work's doer reads them: with the result they point at.
    pub fn told(&self) -> String {
        self.origin.told(&self.text)
    }
}

/// How a person decided about a thing that is ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum End {
    Desk,
    Fitting,
    Parked,
    Declined,
    /// The thing is gone: its app was removed and its draft deleted, by whoever (TalkLayer::recheck, by its id).
    Removed,
    /// Given back by «Ответить быстро»: the agent was let go and the face answers the phrase itself — a quick answer,
    /// not a stop (the hand check of 11.12, finding 15).
    Handback,
}

/// What came of a work: its line, and what became of the thing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkResult {
    pub line: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<End>,
    /// A tool's or a task's result retold by the model in a sentence or two (signed «пересказ» in the panel).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// The result as it came, for the panel (up to 64 KB).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// The run had ended with it and waited for the person's answer, and was stopped instead: it is what the run came to,
    /// and not why it stopped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub before_stop: bool,
    /// The agent ended and the folder is as it was: whether its task is done, only its words say, so a screen draws no
    /// tick (31.12: «Изменений нет» with a green one, the page asked for was not made).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unchanged: bool,
}

/// A thing a work made or changed (docs/plans/agent-first-decisions.md, stage 1): a draft, a card, a file, a theme, a
/// skill. The list replaces the guess from the one `target` and the last `card`: what is shown at the end is read
/// from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    /// What it is: `draft`, `card`, `file`, `theme`, `skill`, `app`, `branch`.
    pub kind: String,
    /// Its own id where it lives (a draft's id, a file's place); a card's is its work's id.
    pub id: String,
    pub title: String,
    /// When it was made or last changed, ms since the epoch.
    pub at: u64,
}

/// The kinds of things a work makes, as `Made.kind` names them (stage 3 of docs/plans/agent-first-decisions.md: a
/// result is shown by what it is).
pub mod made {
    use super::Face;

    /// A draft of the Workshop's own run (stage 1): its face is the work's.
    pub const DRAFT: &str = "draft";
    pub const CARD: &str = "card";
    /// A draft an agent made or changed at the bench, by its shape.
    pub const WIDGET: &str = "widget";
    pub const GAME: &str = "game";
    pub const THEME: &str = "theme";
    /// An app with phrases for the station, or one with a window of its own: «Включить?», not «На стол?».
    pub const APP: &str = "app";
    /// An agent's skill (src/agent_skills.rs), its id the skill's name: kept off until the person's «да».
    pub const SKILL: &str = "skill";
    /// A file an agent made (docs/plans/landing-chat-tasks.md §8), its id the file's bus address: its card's `file`,
    /// or a new one in the work's folder at the work's end. At the end the chat shows it on a sheet «Открыть».
    pub const FILE: &str = "file";
    /// A folder work's branch, its id the branch's name (docs/plans/projects-board.md, §8): written once it is fetched
    /// into the folder; it opens on the folder work's page.
    pub const BRANCH: &str = "branch";

    /// Whether a thing of this kind is a draft of the Workshop: the gateway checks it, tries it on and puts it on the
    /// desk.
    pub fn is_draft(kind: &str) -> bool {
        matches!(kind, DRAFT | WIDGET | GAME | THEME | APP)
    }

    /// The face a draft of this kind is talked about with; none for a plain `draft` (the work's own face).
    pub fn face(kind: &str) -> Option<Face> {
        match kind {
            WIDGET => Some(Face::Widget),
            GAME => Some(Face::Game),
            THEME => Some(Face::Theme),
            APP => Some(Face::Skill),
            _ => None,
        }
    }
}

/// A line a work has to say on a device (docs/plans/agent-first-decisions.md, stage 1): its «готово» or its failure,
/// and whether it was said. A line not said in time stays here with the reason; before it is said late it is checked,
/// and a stale one is dropped (`line.dropped`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkLine {
    pub device: String,
    pub text: String,
    /// When it was first meant to be said.
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said_at: Option<u64>,
    /// Why it was not said in time (`lines::BUSY`, `lines::UNSAID`): it waits for the device's next talk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missed: Option<String>,
    /// Why it will never be said (`lines::OLD`, `lines::NEWER_WORK`, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped: Option<String>,
}

impl WorkLine {
    /// Not said in time, and still to be said after the device's next talk.
    pub fn waits(&self) -> bool {
        self.said_at.is_none() && self.missed.is_some() && self.dropped.is_none()
    }
}

/// Why a work's line was not said in time, or is not said late.
pub mod lines {
    /// The station was busy (someone with it, ringing, playing) longer than the line waits.
    pub const BUSY: &str = "busy";
    /// The station did not say it to its end: no callback in time, or cut.
    pub const UNSAID: &str = "unsaid";
    /// Older than `LATE_MS` by the device's next talk.
    pub const OLD: &str = "old";
    /// A later work with the same words began since: the line is no longer the news.
    pub const NEWER_WORK: &str = "newer_work";
    /// A newer line of another work waits on the same device: that one is said.
    pub const NEWER_LINE: &str = "newer_line";
    /// The work's line changed or the work was decided meanwhile.
    pub const CHANGED: &str = "changed";
    /// Not said the second time either.
    pub const UNSAID_AGAIN: &str = "unsaid_again";
    /// A line not said in time is said late at most this long after it was meant (`windows.rs`).
    pub const LATE_MS: u64 = crate::talk::windows::LATE;
}

/// An agent's card of a work (docs/plans/own-agent/result-cards.md, «Where the card shows»): what it found, as the
/// parts of a card (`bus/cards.rs`) its format became — the panel draws them under the work's own card. Each new one
/// replaces the last; the last one stays with the work. The card's words are kept beside its parts, made where the
/// parts are known (the apps' `bus::cards`), so the talk reads them without knowing the parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkCard {
    /// The card's own title; none: the work's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub parts: serde_json::Value,
    /// The card said aloud (`bus::cards::speech`, up to five things): «Подробнее» reads it before the whole answer.
    #[serde(default)]
    pub spoken: String,
    /// The card for the model and the home's search (`bus::cards::for_model`): the titles, the values, the links — «что
    /// агент нашёл про кино» finds the work by a film's name, and «дай ссылки» is answered from it.
    #[serde(default)]
    pub words: String,
    /// The words a person answered it with («Сеансы · «Тихий берег»»): the chat folds it into one line with them
    /// (decision 10 of docs/plans/own-agent/home-agent.md). A new card of the work comes without them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replied: Option<String>,
    /// The person answered the work's own question after it was shown (the hand check of 11.12, work 408): the card
    /// is of an earlier moment, and the work's end says the agent's last words, not the card's `say`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answered: bool,
    /// When it was shown, ms since the epoch.
    #[serde(default)]
    pub at: u64,
    /// A server's window at the work (MCP Apps, docs/plans/mcp-apps.md): its view's id, drawn in place of the parts.
    /// A view lives an hour; after it the chat shows the card's words with «Окно закрыто».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
}

impl WorkCard {
    /// The home's files the card shows (its `file`, its pictures by address): one file stands in one place in the
    /// chat, so these get no file sheet of their own (the hand check of 11.12, finding 23).
    pub fn files(&self) -> Vec<String> {
        fn walk(value: &serde_json::Value, found: &mut Vec<String>) {
            match value {
                serde_json::Value::Object(fields) => {
                    if let Some(address) = fields.get("address").and_then(serde_json::Value::as_str) {
                        if address.starts_with("files/") && !found.iter().any(|known| known == address) {
                            found.push(address.to_string());
                        }
                    }
                    fields.values().for_each(|value| walk(value, found));
                }
                serde_json::Value::Array(values) => values.iter().for_each(|value| walk(value, found)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        walk(&self.parts, &mut found);
        found
    }

    /// Its own phrase for the voice (`say`), when it has one: the work's end says it instead of the work's phrase.
    pub fn say(&self) -> Option<&str> {
        self.parts.get("say").and_then(serde_json::Value::as_str).map(str::trim).filter(|say| !say.is_empty())
    }

    /// It is the work's latest word: nobody replied at it nor answered the work after it. Only then does the work's
    /// end say its `say`.
    pub fn current(&self) -> bool {
        self.replied.is_none() && !self.answered
    }

    /// It asks the person something itself: a button in its parts sends the agent its words (`tap: reply`).
    pub fn asks(&self) -> bool {
        fn walk(value: &serde_json::Value) -> bool {
            match value {
                serde_json::Value::Object(fields) => {
                    fields.get("tap").and_then(serde_json::Value::as_str) == Some("reply") || fields.values().any(walk)
                }
                serde_json::Value::Array(values) => values.iter().any(walk),
                _ => false,
            }
        }
        walk(&self.parts)
    }
}

impl Work {
    /// Held with words of the person's its doer took no step of yet: their mark may still come.
    pub fn awaits_mark(&self) -> bool {
        self.state.paused() && self.notes.iter().any(|note| note.n.is_none())
    }

    /// The work's own question was answered with `reply` (not a question of rights): it holds nothing now, and a card
    /// the work showed before is of an earlier moment (the hand check of 11.12, work 408: the agent showed three
    /// dinners with «Взять этот», asked which, got «куриная грудка», ended with its own words on it — and the end said
    /// the card's «Вот три варианта ужина», the card still offering all three). A card that asks is answered by it, as
    /// a tap at the card answers it: it folds into the person's answer when the answer has words of its own (an
    /// option, the person's words).
    pub fn answered(&mut self, reply: Option<&super::system::Reply>) {
        let own = self.question.as_ref().is_some_and(|question| question.kind == Some(super::asked::Kind::Question));
        let expects = self.question.as_ref().and_then(|question| question.expects.clone());
        self.question = None;
        let Some(card) = self.card.as_mut().filter(|card| own && card.current()) else { return };
        card.answered = true;
        if card.asks() {
            card.replied = reply.and_then(|reply| super::layer::answer_words(reply, expects.as_ref()).0);
        }
    }
}

/// The question a work waits on: its words, what it asks, and until when an answer is taken without the wake word.
/// Silence leaves it in the record: the thing waits on the desk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    /// Which question it is: new for each one asked, so a tap on an old card and a yes to the one before never answer
    /// it (docs/plans/dangerous-yes.md).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub text: String,
    /// What is asked, alone, in its asker's words: `text` says before it who asks, as the voice and the chat say it.
    /// None: `text` names nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bare: Option<String>,
    /// What the voice says instead of `text`: a program's step in a few plain words, never its command as written
    /// (said_step.rs). None: `text` is said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    pub until: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<super::asked::Kind>,
    /// When it was last asked aloud on a device (docs/plans/audio-interface-2.md, «К3»).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked_at: Option<u64>,
    /// Its program shows it in a place of its own, and it is not said aloud before this (aloud.rs). None: at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aloud_at: Option<u64>,
    /// How its asking ended: none — not asked yet, or still awaited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    /// It was asked once more after it ended silent: never a second time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reminded: bool,
    /// What a limit's question offers beyond its first answers (stage 5 of docs/plans/work-systems.md): the panel's
    /// buttons for what was said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<Offer>,
    /// What a work system's question expects besides yes or no (docs/plans/onboarding-computer.md, part I): the
    /// options of a choice, or words. None — yes or no.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expects: Option<super::system::Expects>,
    /// Its «yes» is dangerous: whether it counts is asked of the one rule (`core::danger::counts`, talk/allow.rs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dangerous: bool,
    /// What kind of dangerous: `danger_of` reads both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub danger: Option<Danger>,
    /// The sheet before the action (docs/plans/landing-chat-tasks.md §5): the chat shows it as a line of its own,
    /// «Сейчас» and the pill take its head and total. Its `ask` names the system's question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<serde_json::Value>,
    /// The entry of the work's plan it holds (docs/plans/projects-board.md, §4): a gate. Its number in `plan.entries`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<usize>,
    /// What kind of gate it is: `command`, `send`, `pay`, `publish`, `plan`, `limit`, `other` (§4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
    /// «Не сейчас» was said to it (§4): it stays, its reminders stop; the work is paused where it can be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub later_at: Option<u64>,
    /// Its wait ran out with no answer and it was kept (§4): the work is paused, the sheet still waits, the reminders
    /// go on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_at: Option<u64>,
    /// What the person answered, as they gave it: the option they picked, their own words, yes or no. Set when its
    /// asking ends answered, so the course's one `work.answer` carries the person's answer, not the words the hub
    /// puts it in for the agent (the hand check of 11.12, N40).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<super::system::Reply>,
    /// What a ready thing waits for before its yes (the owner's word of 12.12): asked in the chat, its keys and fields
    /// come first — the chat draws their form, the board says «Ждёт ключа» — and «На стол или примерить?» is asked
    /// once they are filled in (`TalkLayer::filled`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    /// The step a gate holds, as a digest of its exact words (`gates::digest`): a yes given to it once it was kept lets
    /// the next try of this very step through, and no other. The words themselves are the sheet's to show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
}

/// What a ready thing waits for to be filled in: the settings' titles, and whether all of them are keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fill {
    pub needs: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keys: bool,
}

impl Question {
    /// What a yes to it would do, when that is dangerous. A mark with no kind is held as the worst: a command on the
    /// computer itself.
    pub fn danger_of(&self) -> Option<Danger> {
        self.dangerous.then(|| self.danger.unwrap_or(Danger::Computer))
    }

    /// Marked dangerous of this kind; None takes the mark off.
    pub fn risky(mut self, danger: Option<Danger>) -> Question {
        self.dangerous = danger.is_some();
        self.danger = danger;
        self
    }

    /// Whether a reply to a dangerous question agrees to anything: all but a no, and the last of a permission's
    /// options, which is the hub's own no (`lets`). Words may agree, so they count as a yes.
    pub fn agrees(&self, reply: &super::system::Reply) -> bool {
        use super::system::Reply;
        match reply {
            Reply::No => false,
            Reply::Choice(_) if self.kind == Some(super::asked::Kind::Permission) => self.lets(reply),
            _ => true,
        }
    }

    /// Whether a reply to a permission lets more than this one act: an option between its yes and its no («Всегда
    /// можно»).
    pub fn for_good(&self, reply: &super::system::Reply) -> bool {
        use super::system::{Expects, Reply};
        match (reply, &self.expects, self.kind) {
            (Reply::Choice(at), Some(Expects::Choice { options }), Some(super::asked::Kind::Permission)) => {
                *at > 0 && at + 1 < options.len()
            }
            _ => false,
        }
    }

    /// The question as it is read back from the records: one kept before questions had ids gets one of its own words,
    /// the same each time.
    fn read_back(mut self) -> Question {
        if self.id.is_empty() {
            self.id = super::gates::digest(&format!("{}\n{}", self.text, self.until)).chars().take(ID_CHARS).collect();
        }
        self
    }

    /// Kept past its wait, by «Не сейчас» or by silence: its answer goes to the work as words when it goes on.
    pub fn kept(&self) -> bool {
        self.later_at.is_some() || self.held_at.is_some()
    }

    /// Whether a reply lets a gate's step through: a yes, or any of its options but the last. A gate's options are the
    /// hub's own words, and the last of them is the no («Да», «Всегда можно», «Нет»: mcp/home_line.rs, `allow_tool`).
    pub fn lets(&self, reply: &super::system::Reply) -> bool {
        use super::system::{Expects, Reply};
        match (reply, &self.expects) {
            (Reply::Yes, _) => true,
            (Reply::Choice(at), Some(Expects::Choice { options })) => at + 1 < options.len(),
            _ => false,
        }
    }

    /// Words said or typed answer it: it expects a choice or words, and its yes is no dangerous one (that is a tap's,
    /// D3). A yes-or-no question takes a yes or a no, never other words.
    pub fn takes_words(&self) -> bool {
        use super::system::Expects;
        !self.dangerous && matches!(self.expects, Some(Expects::Choice { .. } | Expects::Free))
    }
}

/// Words as the reply to a question that takes them: one of its options when they are that option's own words,
/// else the words themselves.
pub fn reply_of_words(text: &str, expects: Option<&super::system::Expects>) -> super::system::Reply {
    use super::system::{Expects, Reply};
    let said = crate::skills::text::normalize(text);
    if let Some(Expects::Choice { options }) = expects.filter(|_| !said.is_empty()) {
        if let Some(at) = options.iter().position(|option| crate::skills::text::normalize(option) == said) {
            return Reply::Choice(at);
        }
    }
    Reply::Free(text.trim().to_string())
}

/// How long a question's id is.
const ID_CHARS: usize = 8;

/// One more answer a question offers: `switch` to a cheaper set, `hand` to another system; its id and its title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub kind: String,
    pub id: String,
    pub title: String,
}

impl Question {
    /// A question of a finished work, not asked aloud yet.
    pub fn new(text: String, until: u64, kind: super::asked::Kind) -> Question {
        Question {
            id: crate::utils::ids::random_hex(ID_CHARS / 2),
            text,
            bare: None,
            until,
            kind: Some(kind),
            asked_at: None,
            aloud_at: None,
            said: None,
            outcome: None,
            reminded: false,
            offers: Vec::new(),
            expects: None,
            dangerous: false,
            danger: None,
            sheet: None,
            entry: None,
            gate: None,
            later_at: None,
            held_at: None,
            reply: None,
            fill: None,
            step: None,
        }
    }

    /// It in one line of a screen, after a word that somebody asks: the question alone, or the head of its sheet and the
    /// sum. `text` has words for the voice there: who asks, «… Ответьте на экране.».
    pub fn line(&self) -> String {
        match &self.sheet {
            Some(sheet) => super::sheet::line_of(sheet),
            None => self.bare.clone().unwrap_or_else(|| self.text.clone()),
        }
    }

    /// Its words for the voice.
    pub fn voice(&self) -> &str {
        self.said.as_deref().unwrap_or(&self.text)
    }

    /// The question still waits for the person: nobody answered it nor said «not now».
    pub fn waits(&self) -> bool {
        self.outcome != Some(Outcome::Declined)
    }
}

/// How the asking of a question ended (docs/plans/audio-interface-2.md, «К3»): answered — the answer goes where it
/// was meant; declined — «нет», «потом», «хватит»: what was named for it beforehand, nothing more; silent — nobody
/// answered in its time: nothing is done, it waits, and is asked once more after the device's next talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Answered,
    Declined,
    Silent,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Answered => "answered",
            Outcome::Declined => "declined",
            Outcome::Silent => "silent",
        }
    }
}

/// The model's spending on a work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub rounds: u64,
}

/// The line under a task where DuoWave's notes for the agent begin (the wake card, docs/plans/always-on.md, section
/// 9): the agent reads them, a person sees only the words above.
pub const NOTES_MARK: &str = "DuoWave's notes for you, not the person's words:";

/// What a person sees of a work's brief: its words, without DuoWave's notes for the agent under them (the hand check of
/// 05.12: the card showed «Сейчас (знай, не пересказывай без вопроса): …») and without the list of the files attached
/// for it, their places on the disk (26.12; `attach::brief_with`).
pub fn brief_of_person(brief: &str) -> &str {
    let words = brief.split(NOTES_MARK).next().unwrap_or_default();
    super::attach::without_files(words).trim_end()
}

#[allow(clippy::ptr_arg)] // serde's `serialize_with` hands the field as it is.
fn brief_shown<S: serde::Serializer>(brief: &String, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(brief_of_person(brief))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub id: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<Face>,
    pub executor: String,
    /// The work system that leads it (docs/plans/work-systems.md); none — the executor's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub title: String,
    pub state: WorkState,
    #[serde(serialize_with = "brief_shown")]
    pub brief: String,
    /// A new version of a thing there is already (an edit, «доделай»), not a new thing.
    pub again: bool,
    /// Begun outside DuoWave, in its system by hand: quiet unless watched (D1 of docs/plans/work-systems.md).
    pub outside: bool,
    /// «Следи за этой»: a work begun outside is said aloud like ours.
    pub watched: bool,
    pub notes: Vec<Note>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<WorkResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<Question>,
    /// An agent's card of it, when the agent showed one (docs/plans/own-agent/result-cards.md).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<WorkCard>,
    pub origin: Origin,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said_at: Option<u64>,
    pub tokens: Tokens,
    pub started_at: u64,
    pub updated_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
    /// The course it belongs to (docs/plans/course-and-lessons.md): the phrase, message or event it began from. Its
    /// events in the event log carry it; a work handed on passes it to the next.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub course: Option<String>,
    /// The work it continues, when it was handed over from another (a handoff) or followed up.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_work: Option<String>,
    /// The task it is a part of (docs/plans/task-threads.md, section 1): the first work and every work that went on from
    /// it are one task, named by the first one's id. A work that goes on from nothing is a task of its own.
    pub task: String,
    /// The person's own phrase, as said (docs/plans/agent-first-decisions.md, stage 1); `brief` is what the executor
    /// gets. None for a work no phrase began.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// The language it is asked, done and answered in: the phrase's, else the talk's on its device. The one source of
    /// it; kept as `origin.language` in the table.
    pub language: String,
    /// When it is to start, ms since the epoch, for «через минуту …»: a work given with a time later than now waits
    /// in the queue until then (talk/due.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_at: Option<u64>,
    /// What the face gave beside the brief (stage 2 of docs/plans/agent-first-decisions.md).
    #[serde(skip_serializing_if = "Asked::is_empty")]
    pub asked: Asked,
    /// What it made or changed, in the order made (`Works::made`).
    pub made: Vec<Made>,
    /// What it has to say on which device, and whether it was said.
    pub lines: Vec<WorkLine>,
    /// The agent's plan of it (docs/plans/projects-board.md, §1): its entries and their states.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<super::plans::Plan>,
    /// The rule line of a task, which has no project (docs/plans/projects-board.md, §5); none — the home decides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules: Option<serde_json::Value>,
    /// What a paused work was before its pause (docs/plans/projects-board.md, §6): `queued` or `working`, and who
    /// paused it when it was not a person: `:project` with its project, `:stop` by the hub's own stop. «Продолжить»
    /// brings it back to that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused_from: Option<String>,
}

impl Work {
    pub fn device(&self) -> &str {
        &self.origin.device
    }

    /// The executor is at it now.
    pub fn going(&self) -> bool {
        self.state.going()
    }

    /// It has begun and not ended: going, or paused on its way; not one paused before its turn came.
    pub fn under_way(&self) -> bool {
        let begun = || self.paused_from.as_deref().is_some_and(|from| from.starts_with(super::pause::WORKING));
        self.going() || (self.state.paused() && begun())
    }

    /// Begun by hand in its own program, and nobody asked to follow it: it is listed and answers «как там», and its end
    /// is told to no one (D1 of docs/plans/work-systems.md).
    pub fn quiet(&self) -> bool {
        self.outside && !self.watched
    }

    /// Its run is over: not going, not waiting for its turn, not paused. What its executor tells of it going on comes
    /// too late and is not taken.
    pub fn ended(&self) -> bool {
        !(self.going() || self.state.queued() || self.state.paused())
    }

    /// The draft an agent's work made or changed at the bench last (stage 3 of docs/plans/agent-first-decisions.md):
    /// the thing its end is shown by. None for the Workshop's own works, whose thing is their target.
    pub fn bench_draft(&self) -> Option<&Made> {
        if self.kind != SYSTEM {
            return None;
        }
        self.made.iter().rev().find(|made| made::is_draft(&made.kind))
    }

    /// Its thing is gone (deleted from the desk and the drafts).
    pub fn removed(&self) -> bool {
        self.result.as_ref().is_some_and(|result| result.end == Some(End::Removed))
    }

    /// Its run is over and its own question waits: with the person's answer it goes on, and ends once more (layer 1 of
    /// docs/plans/continuous-talk-b9-fixes.md).
    pub fn ended_asking(&self) -> bool {
        let asks = |question: &Question| question.kind == Some(super::asked::Kind::Question) && question.waits();
        self.state == WorkState::Ready && self.question.as_ref().is_some_and(asks)
    }

    /// Stopped when its run had ended and only its question waited: the stop has nothing of its own to say, for what the
    /// result says was said before it.
    pub fn let_go(&self) -> bool {
        self.state == WorkState::Stopped && self.result.as_ref().is_some_and(|result| result.before_stop)
    }

    /// Ready or not finished, and nobody said what becomes of it yet.
    pub fn awaiting(&self) -> bool {
        matches!(self.state, WorkState::Ready | WorkState::Unfinished)
            && self.result.as_ref().is_none_or(|result| result.end.is_none())
    }

    /// A new work by voice, as the day's limit counts them.
    fn by_voice(&self) -> bool {
        self.origin.via == Via::Voice
    }
}

/// What the face gives an agent beside the person's words (stage 2 of docs/plans/agent-first-decisions.md), each only
/// when the person said it in this talk: the brief itself is never rewritten to hold them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Asked {
    /// When to begin, the person's own words («через минуту», «в 18:30»): words not in the phrase are let go
    /// (`due::said_in`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// Where to show the result: `chat`, `desk` or `speaker`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show: Option<String>,
    /// The work it goes on, by its id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continues: Option<String>,
    /// The folder named: a work folder's own name when one is found, else the name as said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

impl Asked {
    pub fn is_empty(&self) -> bool {
        self == &Asked::default()
    }
}

/// Where a result may be shown, as `work_start` takes it.
pub const SHOWS: &[&str] = &["chat", "desk", "speaker"];

/// A new work, before it has an id.
#[derive(Debug, Clone)]
pub struct NewWork {
    pub kind: &'static str,
    pub face: Option<Face>,
    pub executor: String,
    pub target: Option<String>,
    pub title: String,
    pub brief: String,
    pub origin: Origin,
    /// A new version of a thing: additions and edits do not count against the day's limit.
    pub again: bool,
}

/// Why a new work is not started now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// `AT_ONCE` works go on already.
    Busy,
    /// A new work by voice came from this device less than `NEW_EVERY_MS` ago: in so many ms.
    TooSoon(u64),
    /// `NEW_PER_DAY` new works by voice today.
    Enough,
}

/// How long a gateway keeps the works that ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// Until the person deletes them: a computer, a server.
    Always,
    /// A month: a station, which has little room.
    Month,
}

/// Which works a list of them is read for.
#[derive(Debug, Clone, Copy)]
pub enum Of<'a> {
    Any,
    /// Asked for in this chat.
    Thread(&'a str),
    /// Begun by this timer.
    Timer(&'a str),
}

impl Of<'_> {
    pub fn has(&self, work: &Work) -> bool {
        match self {
            Of::Any => true,
            Of::Thread(thread) => work.origin.thread.as_deref() == Some(*thread),
            Of::Timer(timer) => work.origin.timer.as_deref() == Some(*timer),
        }
    }
}

/// The works, as the table has them; those of the last month in memory: there are few.
pub struct Works {
    db: Option<Arc<Db>>,
    list: Mutex<Vec<Work>>,
    next: AtomicU64,
    /// Started at once: a test raises it (the fifth rule).
    at_once: AtomicU64,
    /// The works the last stop cut, by id: the layer takes them once (`cut_at_start`).
    cut: Mutex<Vec<String>>,
    /// The works of an older version that got their tasks at this start, by id: the layer takes them once.
    older: Mutex<Vec<String>>,
    /// The language of each device's latest phrase (the talk's rules hear it first): what the talk says follows it,
    /// and a work begun keeps it in its origin.
    spoken: Mutex<std::collections::HashMap<String, &'static str>>,
    /// The language of a device before phrases not yet known to be said to the home (`heard_unsure`).
    before: Mutex<std::collections::HashMap<String, Option<&'static str>>>,
    /// The language of a device's character, once the personas stand: the talk's language before any phrase.
    langs: std::sync::OnceLock<super::layer::Langs>,
    /// Each device's latest phrases, as said, and when, the newest first (`PHRASES` at most): a work the phrase hands
    /// over keeps it (`said`), and the picture of the device says what each began (talk/recent.rs).
    phrases: Mutex<std::collections::HashMap<String, Vec<Phrase>>>,
    /// How each device's latest phrase came, when it was heard by ear: the phrase, and the recognition that heard it
    /// («on this home's computer, gigaam-v3»). A typed phrase has none (the hand check of 11.12, V2).
    ears: Mutex<std::collections::HashMap<String, (String, String)>>,
}

/// A phrase as said, when it was heard, and its turn when it is known.
struct Phrase {
    text: String,
    at: u64,
    turn: Option<String>,
}

/// The phrases of a device its picture shows: the latest, and the one before it.
const PHRASES: usize = 2;
/// The phrases of a device kept: as many written ones may be answered side by side.
const PHRASES_KEPT: usize = 16;

/// A device's phrase is the one a work begun now was asked with this long after it was heard (`windows.rs`).
const PHRASE_MS: u64 = super::windows::BEGUN_PHRASE;

pub(super) fn short(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut kept: String = text.chars().take(max - 1).collect();
    kept.push('…');
    kept
}

impl Works {
    /// The works the table keeps: what was going on when the gateway stopped is interrupted now. The program holds
    /// those of the last month; an older one is read from the table when it is asked for (`get`, `in_task`). Without a
    /// database (a check) only memory.
    pub fn open(db: Option<Arc<Db>>) -> Works {
        Works::open_kept(db, Kept::Always)
    }

    /// The same, on a gateway that keeps its works for `kept`.
    pub fn open_kept(db: Option<Arc<Db>>, kept: Kept) -> Works {
        let now = now_ms();
        let old = now.saturating_sub(KEPT_MS) as i64;
        let older = db.as_deref().map(super::older::adopt).unwrap_or_default();
        let mut list = db
            .as_deref()
            .map(|db| read(db, "WHERE ended_at IS NULL OR ended_at >= ?1 ORDER BY started_at, id", &[&old]))
            .unwrap_or_default();
        let mut cut = Vec::new();
        // A work going on, or waiting in the queue, does not outlive the gateway: interrupted, as a person sees it. One
        // that waits for its time (`due_at`) still waits: the layer starts it then (talk/due.rs).
        for work in list.iter_mut().filter(|work| work.going() || (work.state.queued() && work.due_at.is_none())) {
            work.state = WorkState::Interrupted;
            work.ended_at = Some(now);
            work.updated_at = now;
            cut.push(work.clone());
        }
        if let Some(db) = &db {
            let _ = db.with(|c| {
                let changed = match kept {
                    Kept::Month => {
                        let gone =
                            c.execute("DELETE FROM works WHERE ended_at IS NOT NULL AND ended_at < ?1", params![old])?;
                        // The search keeps no work the table dropped, nor who looked at its task.
                        super::search_sources::prune_works(c);
                        super::threads::prune_seen(c)?;
                        gone
                    }
                    // A task stays until the person deletes it (docs/plans/task-threads.md, decision 2). What goes after
                    // a month is the heavy part of an old answer: its words, its card and its talk stay.
                    Kept::Always => c.execute(
                        "UPDATE works SET result = json_remove(result, '$.data')
                         WHERE ended_at < ?1 AND json_valid(result) AND json_type(result, '$.data') IS NOT NULL",
                        params![old],
                    )?,
                };
                Ok(changed)
            });
            for work in &cut {
                save(db, work);
            }
        }
        if !cut.is_empty() {
            tracing::info!(target: "talk", "{} work(s) were going on when the gateway stopped: interrupted", cut.len());
        }
        // The next number is after every work of the table, those the program does not hold too.
        let last = db.as_deref().map(last_id).unwrap_or_default();
        let next = list.iter().filter_map(|work| work.id.parse::<u64>().ok()).max().unwrap_or(0).max(last) + 1;
        let cut = Mutex::new(cut.into_iter().map(|work| work.id).collect());
        Works {
            db,
            list: Mutex::new(list),
            next: AtomicU64::new(next),
            at_once: AtomicU64::new(AT_ONCE as u64),
            cut,
            older: Mutex::new(older),
            spoken: Mutex::new(std::collections::HashMap::new()),
            before: Mutex::new(std::collections::HashMap::new()),
            langs: std::sync::OnceLock::new(),
            phrases: Mutex::new(std::collections::HashMap::new()),
            ears: Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// The works of an older version that got their tasks at this start, told once (`older.rs`).
    pub(super) fn take_older(&self) -> Vec<String> {
        std::mem::take(&mut *self.older.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    /// The language of a device's character, once the personas stand.
    pub fn set_langs(&self, langs: super::layer::Langs) {
        let _ = self.langs.set(langs);
    }

    /// The language the talk speaks on a device (docs/plans/multilingual-speech.md, «The language of a phrase»): its
    /// latest phrase's; none heard yet — the household's; none told either — its character's letters, Russian until the
    /// personas are known. A character's text in English says nothing of the home it speaks in (finding 36 of the hand
    /// checks of 27.12).
    pub fn lang(&self, device: &str) -> &'static str {
        if let Some(spoken) = self.spoken(device) {
            return spoken;
        }
        self.lang_unspoken(device)
    }

    /// The device's language while no phrase was heard there.
    fn lang_unspoken(&self, device: &str) -> &'static str {
        if let Some(home) = crate::locale::text::household_now().as_deref().and_then(crate::locale::normalize) {
            return crate::locale::packs::intern(&home);
        }
        let letters = self.langs.get().map(|langs| langs(device)).unwrap_or(crate::memory::text::Lang::Ru);
        crate::locale::packs::intern(&super::pack::Language::code(letters))
    }

    /// A person's phrase on the device, as said: a work it hands over keeps it.
    pub fn phrase_on(&self, device: &str, text: &str) {
        self.phrase_of_turn(device, text, None);
    }

    /// The same, of the phrase whose origin this is.
    pub fn phrase_said(&self, origin: &super::Origin, text: &str) {
        self.phrase_of_turn(&origin.device, text, origin.turn.clone());
    }

    fn phrase_of_turn(&self, device: &str, text: &str, turn: Option<String>) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let mut phrases = self.phrases.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let kept = phrases.entry(device.to_string()).or_default();
        kept.insert(0, Phrase { text: short(text, BRIEF), at: now_ms(), turn });
        kept.truncate(PHRASES_KEPT);
    }

    /// How the device's latest phrase came: `ear` — heard by ear, by this recognition; none — typed. Said after
    /// `phrase_on`.
    pub fn heard_by(&self, device: &str, text: &str, ear: Option<String>) {
        let mut ears = self.ears.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match ear {
            Some(ear) => ears.insert(device.to_string(), (short(text.trim(), BRIEF), ear)),
            None => ears.remove(device),
        };
    }

    /// The recognition that heard the device's latest phrase by ear, while it is the latest and fresh; none — it was
    /// typed, or nothing is known of it.
    pub fn ear_now(&self, device: &str) -> Option<String> {
        let latest = self.phrase_now(device)?;
        let ears = self.ears.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        ears.get(device).filter(|(text, _)| *text == latest).map(|(_, ear)| ear.clone())
    }

    /// The device's latest phrase, while it is fresh.
    pub fn phrase_now(&self, device: &str) -> Option<String> {
        let phrases = self.phrases.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let latest = phrases.get(device).and_then(|kept| kept.first());
        latest.filter(|phrase| now_ms().saturating_sub(phrase.at) < PHRASE_MS).map(|phrase| phrase.text.clone())
    }

    /// The phrase of this origin as it was said, while it is fresh: its own turn's, whatever was said after it; with no
    /// turn known, the device's latest.
    pub fn phrase_of(&self, origin: &super::Origin) -> Option<String> {
        let phrases = self.phrases.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let its = |phrase: &&Phrase| origin.same_phrase(phrase.turn.as_deref());
        let said = phrases.get(&origin.device)?.iter().find(its);
        said.filter(|phrase| now_ms().saturating_sub(phrase.at) < PHRASE_MS).map(|phrase| phrase.text.clone())
    }

    /// When the phrase of this origin was said, however long ago; none — nothing is known of it.
    pub fn phrase_at(&self, origin: &super::Origin) -> Option<u64> {
        let phrases = self.phrases.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let its = |phrase: &&Phrase| origin.same_phrase(phrase.turn.as_deref());
        phrases.get(&origin.device)?.iter().find(its).map(|phrase| phrase.at)
    }

    /// The device's latest phrases and when they were heard, the newest first.
    pub fn phrases_on(&self, device: &str) -> Vec<(String, u64)> {
        let phrases = self.phrases.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let kept = phrases.get(device).map(|kept| kept.iter().take(PHRASES));
        kept.into_iter().flatten().map(|phrase| (phrase.text.clone(), phrase.at)).collect()
    }

    /// A phrase in this language on the device: the talk's words follow it from now on.
    pub fn heard_in(&self, device: &str, language: &str) {
        let Some(code) = crate::locale::normalize(language) else { return };
        let code = crate::locale::packs::intern(&code);
        self.spoken.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(device.to_string(), code);
    }

    /// The same of a phrase the microphone heard by itself: its rules are read in its language, but a noise or the
    /// room's talk must not change the home's (finding 39 of 27.12: a noise read as «Yeah.» turned a Russian home's next
    /// questions English). `taken` or `let_go` decides; several in a row are one doubt.
    pub fn heard_unsure(&self, device: &str, language: &str) {
        let now = self.spoken(device);
        self.before.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).entry(device.to_string()).or_insert(now);
        self.heard_in(device, language);
    }

    /// The device's latest phrase was said to the home: its language stays.
    pub fn taken(&self, device: &str) {
        self.before.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(device);
    }

    /// The device's latest phrase was not said to the home: its language is what it was.
    pub fn let_go(&self, device: &str) {
        let before = self.before.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(device);
        let mut spoken = self.spoken.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match before {
            Some(Some(language)) => drop(spoken.insert(device.to_string(), language)),
            Some(None) => drop(spoken.remove(device)),
            None => {}
        }
    }

    /// The language of the device with no regard to a phrase still in doubt.
    pub fn sure_lang(&self, device: &str) -> &'static str {
        let before = self.before.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(device).copied();
        match before {
            Some(Some(language)) => language,
            Some(None) => self.lang_unspoken(device),
            None => self.lang(device),
        }
    }

    /// The language of the device's latest phrase, if one was heard since the start.
    pub fn spoken(&self, device: &str) -> Option<&'static str> {
        self.spoken.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(device).copied()
    }

    /// The works the last stop cut (docs/plans/always-on.md, section 10), as they are now: once, for the layer that
    /// decides whether each goes on by itself or is asked about.
    pub fn cut_at_start(&self) -> Vec<Work> {
        self.cut_where(|_| true)
    }

    /// Those of them `which` takes; the others are left for later.
    pub(super) fn cut_where(&self, which: impl Fn(&Work) -> bool) -> Vec<Work> {
        let mut cut = self.cut.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let works: Vec<Work> = cut.iter().filter_map(|id| self.get(id)).filter(which).collect();
        cut.retain(|id| !works.iter().any(|work| work.id == *id));
        works
    }

    fn list(&self) -> MutexGuard<'_, Vec<Work>> {
        self.list.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// How many builds the Workshop's own builder takes at once.
    pub fn at_once(&self) -> usize {
        self.at_once.load(Ordering::Relaxed) as usize
    }

    /// Raises (or lowers) how many go on at once: the fifth rule's test runs five.
    pub fn set_at_once(&self, at_once: usize) {
        self.at_once.store(at_once as u64, Ordering::Relaxed);
    }

    /// The Workshop's own places (`AT_ONCE`; a test raises it).
    pub fn workshop_places(&self) -> usize {
        self.at_once()
    }

    /// The builds going on: works of kind `app`, each the Workshop's own (talk/builds.rs).
    pub fn builds_going(&self) -> usize {
        self.list().iter().filter(|work| work.kind == APP && work.going()).count()
    }

    /// Whether a new work may start now from this origin: for a new one by voice how often and how many today. How
    /// many builds go on is the Workshop's own count (talk/builds.rs).
    pub fn may_start(&self, origin: &Origin, again: bool, now: u64) -> Result<(), Refused> {
        self.may_start_kind(APP, origin, again, now)
    }

    /// The same for a work of a kind: the works of its pool only — a background tool never holds an app back.
    pub fn may_start_kind(&self, kind: &str, origin: &Origin, again: bool, now: u64) -> Result<(), Refused> {
        let pool = pool(kind);
        let list: Vec<Work> = self.list().iter().filter(|work| self::pool(&work.kind) == pool).cloned().collect();
        match pool {
            2 | 4 => return Ok(()),
            1 if list.iter().filter(|work| work.going()).count() >= TOOLS_AT_ONCE => return Err(Refused::Busy),
            1 => return Ok(()),
            5 if list.iter().filter(|work| work.going()).count() >= TOUCHES_AT_ONCE => return Err(Refused::Busy),
            5 => return Ok(()),
            _ => {}
        }
        // The things made have the Workshop's places (talk/builds.rs); works in folders one at a time.
        if pool == 3 && list.iter().filter(|work| work.going()).count() >= FOLDERS_AT_ONCE {
            return Err(Refused::Busy);
        }
        if again || origin.via != Via::Voice {
            return Ok(());
        }
        // The day's new works by voice: the apps' and the folders' together (decision 16).
        let list: Vec<Work> =
            self.list().iter().filter(|work| matches!(self::pool(&work.kind), 0 | 3)).cloned().collect();
        let day_ago = now.saturating_sub(24 * 60 * 60_000);
        // What waits in the queue has not started: it holds nothing back, itself least of all.
        let new_by_voice: Vec<&Work> = list
            .iter()
            .filter(|work| work.by_voice() && !work.again && !work.state.queued() && work.started_at > day_ago)
            // A desk's widgets after the first are one wish (shape.rs).
            .filter(|work| !super::shape::follows(&work.brief))
            .collect();
        if new_by_voice.len() >= NEW_PER_DAY {
            return Err(Refused::Enough);
        }
        let last = new_by_voice.iter().filter(|work| work.device() == origin.device).map(|work| work.started_at).max();
        if let Some(last) = last.filter(|last| now.saturating_sub(*last) < NEW_EVERY_MS) {
            return Err(Refused::TooSoon(NEW_EVERY_MS - now.saturating_sub(last)));
        }
        Ok(())
    }

    /// A new record, going on from now.
    pub fn create(&self, new: NewWork) -> Work {
        self.make(new, false)
    }

    /// A work begun outside DuoWave, in its system by hand (`outside`): a course of its own, never the device's
    /// current one — a Claude Code session seen by the gateway has nothing to do with the last phrase (finding 7 of
    /// the hand check of 09.12).
    pub fn create_outside(&self, new: NewWork) -> Work {
        self.make(new, true)
    }

    fn make(&self, new: NewWork, outside: bool) -> Work {
        let now = now_ms();
        // The language it was asked in: its phrase's, else the device's talk's.
        let language = new
            .origin
            .language
            .as_deref()
            .and_then(crate::locale::normalize)
            .map(|code| crate::locale::packs::intern(&code))
            .unwrap_or_else(|| self.lang(&new.origin.device))
            .to_string();
        let id = self.next.fetch_add(1, Ordering::Relaxed).to_string();
        // The same timer's last run keeps the matter's plan (docs/plans/projects-board.md, §2 and §9): this run begins
        // it again, its words kept and its entries pending.
        let plan =
            new.origin.timer.as_deref().and_then(|timer| self.timer_plan(timer)).map(|plan| plan.carried(true, now));
        let work = Work {
            id,
            kind: new.kind.to_string(),
            face: new.face,
            executor: new.executor,
            system: None,
            target: new.target,
            title: short(&new.title, TITLE),
            state: WorkState::Working,
            brief: short(&new.brief, BRIEF),
            again: new.again,
            outside,
            watched: false,
            notes: Vec::new(),
            result: None,
            question: None,
            card: None,
            origin: Origin { language: Some(language.clone()), ..new.origin },
            said_at: None,
            tokens: Tokens::default(),
            started_at: now,
            updated_at: now,
            ended_at: None,
            course: None,
            from_work: None,
            task: String::new(),
            said: None,
            language,
            due_at: None,
            asked: Asked::default(),
            made: Vec::new(),
            lines: Vec::new(),
            plan,
            rules: None,
            paused_from: None,
        };
        // The course of the beginning it came from: this task's, or its device's last phrase; a beginning of its own
        // otherwise (a timer, a work begun outside).
        let course = match &self.db {
            _ if outside => None,
            Some(db) => db.course().now_of(&work.origin.device),
            None => crate::course::current(),
        };
        let course = Some(crate::course::course_or_new(course.as_deref()));
        // The same thing made again (a new version, a folder's work going on) is the same task.
        let before = work.target.as_deref().filter(|_| work.again);
        let before = before.and_then(|target| self.last_of_target(&work.executor, target)).map(|before| before.task);
        let work = Work { course, task: before.unwrap_or_else(|| work.id.clone()), ..work };
        self.list().push(work.clone());
        self.keep(&work);
        work
    }

    /// The database the works are kept in: the event log's writer is its (crate::course).
    pub fn db(&self) -> Option<&Arc<Db>> {
        self.db.as_ref()
    }

    /// Ties a work to the course it belongs to and the work it continues: kept, and its events carry it. `carry`: the
    /// same matter goes on — a hand-over or a resume —, so a work with no plan takes the plan of the one before
    /// (docs/plans/projects-board.md, §2). A follow-up continues a work but is a matter of its own: its plan is its own
    /// agent's (`task_plan`; the hand check of 11.12, finding 11: a shopping list took the recipes' plan).
    pub fn link(&self, id: &str, course: Option<String>, from_work: Option<String>, carry: bool) -> Option<Work> {
        let from = from_work.as_deref().and_then(|from| self.get(from));
        let task = from.as_ref().map(|from| from.task.clone());
        let carried = from.filter(|_| carry).and_then(|from| from.plan);
        self.update(id, |work| {
            if let Some(course) = course.filter(|course| crate::course::valid_course(course)) {
                work.course = Some(course);
            }
            if from_work.is_some() {
                work.from_work = from_work;
            }
            // One task goes on in it: it is seen, talked to and kept as one.
            if let Some(task) = task {
                work.task = task;
            }
            if work.plan.is_none() {
                work.plan = carried.map(|plan| plan.carried(false, now_ms()));
            }
        })
    }

    /// The plan of the newest work the timer began that has one.
    fn timer_plan(&self, timer: &str) -> Option<super::plans::Plan> {
        self.list()
            .iter()
            .filter(|work| work.origin.timer.as_deref() == Some(timer) && work.plan.is_some())
            .max_by_key(|work| (work.started_at, work.id.parse::<u64>().unwrap_or(0)))
            .and_then(|work| work.plan.clone())
    }

    /// A thing the work made or changed: added to its `made`, or, made before (the same kind and id), its title and
    /// time renewed. None when there is no such work.
    pub fn made(&self, id: &str, thing: Made) -> Option<Work> {
        let known = self.get(id)?;
        // A draft is one thing whatever its shape is read as at the time: a widget that became a game stays one entry.
        let (id_of, kind_of) = (thing.id.clone(), thing.kind.clone());
        let same_thing = move |made: &Made| {
            made.id == id_of && (made.kind == kind_of || (made::is_draft(&made.kind) && made::is_draft(&kind_of)))
        };
        let same = known.made.iter().find(|made| same_thing(made));
        if same.is_some_and(|same| same.title == thing.title && same.kind == thing.kind) {
            return Some(known);
        }
        self.update(id, |work| match work.made.iter_mut().find(|made| same_thing(made)) {
            Some(made) => *made = thing,
            None => work.made.push(thing),
        })
    }

    /// Changes a work's spoken lines and keeps it — not a change of the work itself: its `updated_at` stays, so a line
    /// dropped late never brings an old work back into a device's focus. None when there is no such work.
    pub fn change_lines(&self, id: &str, change: impl FnOnce(&mut Vec<WorkLine>)) -> Option<Work> {
        self.hold(id);
        let work = {
            let mut list = self.list();
            let work = list.iter_mut().find(|work| work.id == id)?;
            change(&mut work.lines);
            work.clone()
        };
        self.keep(&work);
        Some(work)
    }

    fn keep(&self, work: &Work) {
        if let Some(db) = &self.db {
            save(db, work);
        }
    }

    /// A work by its id; one the program does not hold (it ended over a month ago) is read from the table.
    pub fn get(&self, id: &str) -> Option<Work> {
        let id = id.trim().trim_start_matches('[').trim_end_matches(']');
        self.held(id).or_else(|| one(self.db.as_deref()?, id))
    }

    fn held(&self, id: &str) -> Option<Work> {
        self.list().iter().find(|work| work.id == id).cloned()
    }

    /// A work about to change is held from now on.
    fn hold(&self, id: &str) {
        if self.held(id).is_some() {
            return;
        }
        if let Some(old) = self.db.as_deref().and_then(|db| one(db, id)) {
            self.list().push(old);
        }
    }

    /// The works of one task, the oldest first: the first one, and every one that went on from it.
    pub fn in_task(&self, task: &str) -> Vec<Work> {
        let mut works: Vec<Work> = self.list().iter().filter(|work| work.task == task).cloned().collect();
        if let Some(db) = self.db.as_deref() {
            let kept = read(db, "WHERE task = ?1 ORDER BY started_at, id", &[&task]);
            works.extend(kept.into_iter().filter(|old| self.held(&old.id).is_none()));
        }
        works.sort_by_key(|work| (work.started_at, work.id.parse::<u64>().unwrap_or(0)));
        works
    }

    /// The task's works the program holds: those of the last month, and any that goes.
    pub fn held_in_task(&self, task: &str) -> Vec<Work> {
        self.list().iter().filter(|work| work.task == task).cloned().collect()
    }

    /// The name of a work's task, as the person sees it in «Задачи»: its first run's.
    pub fn name_of_task(&self, work: &Work) -> String {
        let first = (work.task != work.id).then(|| self.get(&work.task)).flatten();
        first.map_or_else(|| work.title.clone(), |first| first.title)
    }

    /// The task a work is a part of.
    pub fn task_of(&self, id: &str) -> Option<String> {
        self.get(id).map(|work| work.task)
    }

    /// Works that ended before `before` (ms since the epoch, and the id of the work read last among those that ended
    /// then), the newest end first, `limit` at most: what the page of tasks reads as it is scrolled down, held or not.
    pub fn ended_before(&self, before: (u64, &str), limit: usize, of: Of<'_>) -> Vec<Work> {
        let Some(db) = self.db.as_deref() else {
            let mut works = self.all(None, None);
            works.retain(|work| work.ended_at.is_some_and(|at| (at, work.id.as_str()) < before) && of.has(work));
            works.sort_by(|a, b| (b.ended_at, &b.id).cmp(&(a.ended_at, &a.id)));
            works.truncate(limit);
            return works;
        };
        let (field, value) = match of {
            Of::Any => ("'1'", "1"),
            Of::Thread(thread) => ("json_extract(origin, '$.thread')", thread),
            Of::Timer(timer) => ("json_extract(origin, '$.timer')", timer),
        };
        let which =
            format!("WHERE (ended_at, id) < (?1, ?4) AND {field} = ?3 ORDER BY ended_at DESC, id DESC LIMIT ?2");
        read(db, &which, &[&(before.0 as i64), &(limit as i64), &value, &before.1])
    }

    /// The tasks asked for in a chat, by their ids: what goes with a project that is deleted.
    pub fn tasks_of_thread(&self, thread: &str) -> Vec<String> {
        let Some(db) = self.db.as_deref() else {
            let mut tasks: Vec<String> = self
                .all(None, None)
                .into_iter()
                .filter(|work| Of::Thread(thread).has(work))
                .map(|work| work.task)
                .collect();
            tasks.sort();
            tasks.dedup();
            return tasks;
        };
        let read = db.with(|c| {
            let mut statement =
                c.prepare("SELECT DISTINCT task FROM works WHERE json_extract(origin, '$.thread') = ?1")?;
            let rows = statement.query_map([thread], |row| row.get::<_, Option<String>>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        });
        read.unwrap_or_default().into_iter().flatten().collect()
    }

    /// How many tasks each of these chats has.
    pub fn count_tasks(&self, threads: &[String]) -> HashMap<String, usize> {
        let Some(db) = self.db.as_deref().filter(|_| !threads.is_empty()) else { return HashMap::new() };
        let marks = vec!["?"; threads.len()].join(", ");
        let counted = db.with(|c| {
            let mut statement = c.prepare(&format!(
                "SELECT json_extract(origin, '$.thread') AS chat, COUNT(DISTINCT task) FROM works
                 WHERE chat IN ({marks}) GROUP BY chat"
            ))?;
            let rows = statement.query_map(rusqlite::params_from_iter(threads), |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?.max(0) as usize))
            })?;
            rows.collect::<rusqlite::Result<HashMap<_, _>>>()
        });
        counted.unwrap_or_default()
    }

    /// A page of every work of the table, the oldest first: what the search's rows are written from again.
    pub fn page(&self, from: usize, count: usize) -> Vec<Work> {
        let Some(db) = self.db.as_deref() else {
            return self.all(None, None).into_iter().rev().skip(from).take(count).collect();
        };
        read(db, "ORDER BY started_at, id LIMIT ?1 OFFSET ?2", &[&(count as i64), &(from as i64)])
    }

    /// The ids of every work of the table: whose files stay (mcp/agent_media.rs, `sweep`).
    pub fn ids(&self) -> std::collections::HashSet<String> {
        let mut ids: std::collections::HashSet<String> = self.list().iter().map(|work| work.id.clone()).collect();
        if let Some(db) = self.db.as_deref() {
            let kept = db.with(|c| {
                let mut statement = c.prepare("SELECT id FROM works")?;
                let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            });
            ids.extend(kept.unwrap_or_default());
        }
        ids
    }

    /// The works of a task go, with everything the table has of them. The works taken away.
    pub fn forget_task(&self, task: &str) -> Vec<Work> {
        let gone = self.in_task(task);
        self.list().retain(|work| work.task != task);
        if let Some(db) = self.db.as_deref() {
            let _ = db.with(|c| {
                let count = c.execute("DELETE FROM works WHERE task = ?1", [task])?;
                super::search_sources::prune_works(c);
                Ok(count)
            });
        }
        gone
    }

    /// Changes a record as it is, its times too: a test's work of long ago.
    #[cfg(test)]
    pub(crate) fn rewrite(&self, id: &str, change: impl FnOnce(&mut Work)) {
        if let Some(work) = self.list().iter_mut().find(|work| work.id == id) {
            change(work);
        }
    }

    /// The table was changed past `save` at these rows: the records held here are the table's again.
    pub(super) fn reread(&self, rows: &[i64]) {
        let Some(db) = self.db.as_deref() else { return };
        for row in rows {
            let mut list = self.list();
            for work in read(db, "WHERE rowid = ?1", &[row]) {
                if let Some(held) = list.iter_mut().find(|held| held.id == work.id) {
                    *held = work;
                }
            }
        }
        index_again(db, rows);
    }

    /// Changes a record and keeps it; None when there is no such work.
    pub fn update(&self, id: &str, change: impl FnOnce(&mut Work)) -> Option<Work> {
        self.hold(id);
        let work = {
            let mut list = self.list();
            let work = list.iter_mut().find(|work| work.id == id)?;
            change(work);
            work.updated_at = now_ms();
            // A stopped work waits for no answer: its question is not «Ждёт вас» any more (the owner's check 68 of
            // 19.12: the strip kept asking for a work stopped).
            if work.state == WorkState::Stopped {
                work.question = None;
            }
            // A paused work has not ended (docs/plans/projects-board.md, §6).
            let open = work.going() || work.state.paused();
            if !open && work.ended_at.is_none() {
                work.ended_at = Some(work.updated_at);
                // Its end closes its plan as the record has it: done, the entry its ending step did is done too (the
                // hand check of 11.12, finding 26).
                if matches!(work.state, WorkState::Ready | WorkState::Done) {
                    if let Some(plan) = work.plan.as_mut() {
                        if plan.close_done() {
                            plan.at = work.updated_at;
                        }
                    }
                }
            }
            if open {
                work.ended_at = None;
            }
            work.clone()
        };
        self.keep(&work);
        Some(work)
    }

    /// The works of a device (all without one), of a state (any without one), the newest first.
    pub fn all(&self, device: Option<&str>, state: Option<WorkState>) -> Vec<Work> {
        let mut works: Vec<Work> = self
            .list()
            .iter()
            .filter(|work| device.is_none_or(|device| work.device() == device))
            .filter(|work| state.is_none_or(|state| work.state == state))
            .cloned()
            .collect();
        works.sort_by_key(|work| std::cmp::Reverse((work.started_at, work.id.parse::<u64>().unwrap_or(0))));
        works
    }

    /// The newest work of an executor's thing.
    pub fn of_target(&self, executor: &str, target: &str) -> Option<Work> {
        self.all(None, None)
            .into_iter()
            .find(|work| work.executor == executor && work.target.as_deref() == Some(target))
    }

    /// The newest work of an executor's thing, held or not.
    fn last_of_target(&self, executor: &str, target: &str) -> Option<Work> {
        self.of_target(executor, target).or_else(|| {
            let of = "WHERE executor = ?1 AND target = ?2 ORDER BY started_at DESC, id DESC LIMIT 1";
            read(self.db.as_deref()?, of, &[&executor, &target]).pop()
        })
    }

    /// The works of another executor that made or changed this draft at the bench (an agent's), the newest first.
    pub fn made_of(&self, draft: &str) -> Vec<Work> {
        self.all(None, None)
            .into_iter()
            .filter(|work| {
                work.kind == SYSTEM && work.made.iter().any(|made| made::is_draft(&made.kind) && made.id == draft)
            })
            .collect()
    }

    /// All the works of an executor's thing, the newest first.
    pub fn of_thing(&self, executor: &str, target: &str) -> Vec<Work> {
        self.all(None, None)
            .into_iter()
            .filter(|work| work.executor == executor && work.target.as_deref() == Some(target))
            .collect()
    }

    /// The newest work going on an executor's thing — not the newest work of it, if going: a newer record that ended
    /// would hide an older one still going, and the run's end would never reach it (live 19.11).
    pub fn going_on(&self, executor: &str, target: &str) -> Option<Work> {
        self.of_thing(executor, target).into_iter().find(Work::going)
    }

    /// The one work going on in a work system (`<system>/…` targets); none when no work or more than one goes on.
    pub fn going_in_system(&self, system: &str) -> Option<Work> {
        let prefix = format!("{system}/");
        let list = self.list();
        let mut going = list.iter().filter(|work| {
            work.going()
                && work.executor == crate::talk::systems::SYSTEM_EXECUTOR
                && work.target.as_deref().is_some_and(|target| target.starts_with(&prefix))
        });
        let work = going.next()?;
        going.next().is_none().then(|| work.clone())
    }

    /// How many go on now.
    pub fn going(&self) -> usize {
        self.list().iter().filter(|work| work.going()).count()
    }
}

/// Two phrases are about the same task: their words (three letters and more, as `skills::text::normalize` gives them)
/// are the same, or nearly — at least three quarters of all the words of both are shared. «Найди три фильма на вечер»
/// said again is; «а теперь комедии» to it is not.
pub fn same_words(a: &str, b: &str) -> bool {
    let words = |text: &str| -> std::collections::BTreeSet<String> {
        crate::skills::text::normalize(brief_of_person(text))
            .split_whitespace()
            .filter(|word| word.chars().count() >= 3)
            .map(str::to_string)
            .collect()
    };
    let (a, b) = (words(a), words(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let shared = a.intersection(&b).count();
    let all = a.union(&b).count();
    shared * 4 >= all * 3
}

/// Words to a work that only repeat its own task: its phrase as said, or its brief.
pub fn repeats_task(work: &Work, text: &str) -> bool {
    same_words(&work.brief, text) || work.said.as_deref().is_some_and(|said| same_words(said, text))
}

impl Work {
    /// The person's words that wait for its doer: said before it began, or while it stood.
    pub fn unread(&self) -> Vec<String> {
        self.notes.iter().filter(|note| note.read_at.is_none()).map(Note::told).collect()
    }

    /// Its doer took the words that waited.
    pub(super) fn read_notes(&mut self, now: u64) {
        for note in self.notes.iter_mut().filter(|note| note.read_at.is_none()) {
            note.read_at = Some(now);
        }
    }

    /// What its doer begins with: the task and the words added before it began (a work that waits for its turn, its
    /// time or an agent takes words too).
    pub fn brief_to_begin(&self) -> String {
        self.to_begin(&self.brief)
    }

    /// The same for the text its executor made of the task: with the result the person's words point at.
    pub fn to_begin(&self, task: &str) -> String {
        with_added(&self.origin.told(task), &self.unread())
    }
}

/// How a doer reads the words added to a task before it began.
const ADDED_BEFORE: &str = "The person added to it before you began:";

/// A task with the words added before it began.
fn with_added(task: &str, added: &[String]) -> String {
    match super::plans::added_words(added) {
        Some(words) => format!("{task}\n\n{ADDED_BEFORE} {words}"),
        None => task.to_string(),
    }
}

/// A record's note: its text kept short.
pub fn note_of(text: &str, origin: Origin, at: u64) -> Note {
    Note { text: short(text, NOTE), at, origin, read_at: None, request: None, n: None }
}

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".into())
}

fn save(db: &Db, work: &Work) {
    // The work's language is kept as its origin's: one place for it in the table.
    let origin =
        Origin { language: Some(work.language.clone()).filter(|code| !code.is_empty()), ..work.origin.clone() };
    let saved = db.with(|c| {
        c.execute(
            "INSERT INTO works (id, kind, face, executor, target, title, state, brief, notes, result, question, origin,
                 device, said_at, tokens_in, tokens_out, tokens_cache_read, tokens_cache_write, rounds, started_at,
                 updated_at, ended_at, again, system, outside, watched, card, course, from_work, said, due_at, made,
                 lines, asked, plan, rules, paused_from, task)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22,
                 ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38)
             ON CONFLICT (id) DO UPDATE SET face = excluded.face, target = excluded.target, title = excluded.title,
                 system = excluded.system, outside = excluded.outside, watched = excluded.watched,
                 state = excluded.state, brief = excluded.brief, notes = excluded.notes, result = excluded.result,
                 question = excluded.question, card = excluded.card, said_at = excluded.said_at,
                 tokens_in = excluded.tokens_in,
                 tokens_out = excluded.tokens_out, tokens_cache_read = excluded.tokens_cache_read,
                 tokens_cache_write = excluded.tokens_cache_write, rounds = excluded.rounds,
                 updated_at = excluded.updated_at, ended_at = excluded.ended_at, course = excluded.course,
                 from_work = excluded.from_work, origin = excluded.origin, said = excluded.said,
                 due_at = excluded.due_at, made = excluded.made, lines = excluded.lines, asked = excluded.asked,
                 plan = excluded.plan, rules = excluded.rules, paused_from = excluded.paused_from,
                 task = excluded.task",
            params![
                work.id,
                work.kind,
                work.face.map(Face::as_str),
                work.executor,
                work.target,
                work.title,
                work.state.as_str(),
                work.brief,
                json(&work.notes),
                work.result.as_ref().map(json),
                work.question.as_ref().map(json),
                json(&origin),
                work.origin.device,
                work.said_at.map(|at| at as i64),
                work.tokens.input as i64,
                work.tokens.output as i64,
                work.tokens.cache_read as i64,
                work.tokens.cache_write as i64,
                work.tokens.rounds as i64,
                work.started_at as i64,
                work.updated_at as i64,
                work.ended_at.map(|at| at as i64),
                work.again,
                work.system,
                work.outside,
                work.watched,
                work.card.as_ref().map(json),
                work.course,
                work.from_work,
                work.said,
                work.due_at.map(|at| at as i64),
                json(&work.made),
                json(&work.lines),
                (!work.asked.is_empty()).then(|| json(&work.asked)),
                work.plan.as_ref().map(json),
                work.rules.as_ref().map(json),
                work.paused_from,
                work.task,
            ],
        )?;
        // The search's row of the work, on the same connection (docs/architecture/search.md).
        super::search_sources::index_work(c, work);
        Ok(())
    });
    if let Err(error) = saved {
        tracing::warn!(target: "talk", "the work {} is not kept: {error}", work.id);
    }
}

/// One work of the table.
fn one(db: &Db, id: &str) -> Option<Work> {
    read(db, "WHERE id = ?1", &[&id]).pop()
}

/// The works at these rows of the table put into the search again: the table was changed past `save`.
pub(super) fn index_again(db: &Db, rows: &[i64]) {
    for row in rows {
        for work in read(db, "WHERE rowid = ?1", &[row]) {
            let _ = db.with(|c| {
                super::search_sources::index_work(c, &work);
                Ok(())
            });
        }
    }
}

/// The greatest number a work of the table has.
fn last_id(db: &Db) -> u64 {
    db.with(|c| c.query_row("SELECT MAX(CAST(id AS INTEGER)) FROM works", [], |row| row.get::<_, Option<i64>>(0)))
        .ok()
        .flatten()
        .map_or(0, |id| id.max(0) as u64)
}

/// The works of the table that `which` picks (its `WHERE`, order and limit).
fn read(db: &Db, which: &str, values: &[&dyn rusqlite::ToSql]) -> Vec<Work> {
    let read = db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT id, kind, face, executor, target, title, state, brief, notes, result, question, origin, said_at,
                 tokens_in, tokens_out, tokens_cache_read, tokens_cache_write, rounds, started_at, updated_at, ended_at, again,
                 system, outside, watched, card, course, from_work, said, due_at, made, lines, asked, plan, rules,
                 paused_from, task
             FROM works {which}"
        ))?;
        let rows = statement.query_map(values, |row| {
            let number = |index: usize| row.get::<_, i64>(index).map(|value| value.max(0) as u64);
            let maybe = |index: usize| row.get::<_, Option<i64>>(index).map(|value| value.map(|value| value.max(0) as u64));
            let text = |index: usize| row.get::<_, Option<String>>(index);
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                text(2)?,
                row.get::<_, String>(3)?,
                text(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                (text(9)?, text(10)?, row.get::<_, String>(11)?),
                maybe(12)?,
                Tokens { input: number(13)?, output: number(14)?, cache_read: number(15)?, cache_write: number(16)?, rounds: number(17)? },
                (number(18)?, number(19)?, maybe(20)?, row.get::<_, bool>(21)?),
                (text(22)?, row.get::<_, bool>(23)?, row.get::<_, bool>(24)?, text(25)?),
                (text(26)?, text(27)?),
                (text(28)?, maybe(29)?, text(30)?, text(31)?, text(32)?),
                (text(33)?, text(34)?, text(35)?, text(36)?),
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    });
    let rows = match read {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!(target: "talk", "the works are not read: {error}");
            return Vec::new();
        }
    };
    rows.into_iter()
        .filter_map(
            |(
                id,
                kind,
                face,
                executor,
                target,
                title,
                state,
                brief,
                notes,
                (result, question, origin),
                said_at,
                tokens,
                (started_at, updated_at, ended_at, again),
                (system, outside, watched, card),
                (course, from_work),
                (said, due_at, made, lines, asked),
                (plan, rules, paused_from, task),
            )| {
                let origin: Origin = serde_json::from_str(&origin).ok()?;
                // A work kept before its language was its own: the one its origin has, if any; else the device's, later.
                let language = origin.language.clone().unwrap_or_default();
                // A work with no task named is one of its own.
                let task = task.filter(|task| !task.is_empty()).unwrap_or_else(|| id.clone());
                Some(Work {
                    id,
                    task,
                    kind,
                    face: face.as_deref().and_then(Face::parse),
                    executor,
                    system,
                    outside,
                    watched,
                    target,
                    title,
                    state: WorkState::parse(&state)?,
                    brief,
                    again,
                    notes: serde_json::from_str(&notes).unwrap_or_default(),
                    result: result.and_then(|text| serde_json::from_str(&text).ok()),
                    question: question
                        .and_then(|text| serde_json::from_str::<Question>(&text).ok())
                        .map(Question::read_back),
                    card: card.and_then(|text| serde_json::from_str(&text).ok()),
                    origin,
                    said_at,
                    tokens,
                    started_at,
                    updated_at,
                    ended_at,
                    course,
                    from_work,
                    said,
                    language,
                    due_at,
                    asked: asked.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default(),
                    made: made.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default(),
                    lines: lines.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default(),
                    plan: plan.and_then(|text| serde_json::from_str(&text).ok()),
                    rules: rules.and_then(|text| serde_json::from_str(&text).ok()),
                    paused_from,
                })
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::origin::Activator;

    /// Each question has an id of its own, one kept without it gets the same one each time it is read; a mark with no
    /// kind is the worst there is; the last of a permission's options is its no.
    #[test]
    fn a_question_has_its_id_and_its_danger() {
        use crate::talk::system::{Expects, Reply};
        let ask = || Question::new("Удалить папку?".into(), 7, crate::talk::asked::Kind::Permission);
        assert!(ask().id.len() == ID_CHARS && ask().id != ask().id);
        let kept = serde_json::json!({ "text": "Удалить папку?", "until": 7, "kind": "permission", "dangerous": true });
        let read = || serde_json::from_value::<Question>(kept.clone()).unwrap().read_back();
        assert!(read().id.len() == ID_CHARS && read().id == read().id);
        assert_eq!((read().danger_of(), ask().danger_of()), (Some(Danger::Computer), None));
        assert_eq!(ask().risky(Some(Danger::Money)).danger_of(), Some(Danger::Money));
        let mut asked = ask();
        let options = ["Да", "Всегда можно", "Нет"].map(String::from).to_vec();
        asked.expects = Some(Expects::Choice { options });
        let agrees = [Reply::Yes, Reply::Choice(0), Reply::Choice(1), Reply::Choice(2), Reply::No];
        assert_eq!(agrees.map(|reply| asked.agrees(&reply)), [true, true, true, false, false]);
        assert!(asked.agrees(&Reply::Free("ну давай".into())));
    }

    /// Migration 0020 on a copy of a live database (docs/plans/work-systems.md, stage 1), by the same code as the
    /// gateway's start: the works get `system`, `outside` and `watched`; the works there read as before; a work of a
    /// system is kept and read back, and leaves nothing behind. `DUOWAVE_DB_COPY=<the copy's state folder> cargo test
    /// -p duowave-brain --lib talk::works -- --ignored`.
    #[test]
    #[ignore = "on a copy of a live database: DUOWAVE_DB_COPY=<its state folder>"]
    fn the_work_systems_migration_on_a_copy_of_a_live_database() {
        let Some(dir) = std::env::var_os("DUOWAVE_DB_COPY") else { return };
        let db = Arc::new(Db::open(Some(std::path::Path::new(&dir))).expect("the copy opens and migrates"));
        let one = |sql: &str| -> i64 { db.with(|c| c.query_row(sql, [], |row| row.get(0))).unwrap() };
        let columns: Vec<String> = db
            .with(|c| c.prepare("PRAGMA table_info(works)")?.query_map([], |row| row.get::<_, String>(1))?.collect())
            .unwrap();
        assert!(one("SELECT MAX(version) FROM schema_migrations") >= 20, "0020 applied");
        for column in ["system", "outside", "watched"] {
            assert!(columns.contains(&column.to_string()), "no column {column}: {columns:?}");
        }
        let (before, settings, people) = (
            one("SELECT COUNT(*) FROM works"),
            one("SELECT COUNT(*) FROM settings"),
            one("SELECT COUNT(*) FROM users"),
        );
        let works = Works::open(Some(db.clone()));
        assert_eq!(works.all(None, None).len() as i64, before, "every work there reads");
        let mut fresh = new("computer", "Проверка копии", Via::Text);
        fresh.kind = SYSTEM;
        fresh.executor = "system".into();
        let work = works.create(fresh);
        works.update(&work.id, |work| {
            work.system = Some("bb".into());
            work.outside = true;
            work.watched = true;
        });
        let read = Works::open(Some(db.clone())).get(&work.id).expect("kept");
        assert_eq!((read.system.as_deref(), read.outside, read.watched), (Some("bb"), true, true));
        db.with(|c| c.execute("DELETE FROM works WHERE id = ?1", [&work.id])).unwrap();
        assert_eq!(one("SELECT COUNT(*) FROM works"), before, "nothing left behind");
        eprintln!("copy: 0020 applied; works {before}, settings {settings}, people {people}; a work of a system kept");
    }

    /// Migration 0023 on a copy of a live database (docs/plans/own-agent/result-cards.md): the works get `card`; every
    /// work there reads as before, with no card; a work with an agent's card keeps it across a restart and leaves
    /// nothing behind. `DUOWAVE_DB_COPY=<the copy's state folder> cargo test -p duowave-brain --lib talk::works --
    /// --ignored`.
    #[test]
    #[ignore = "on a copy of a live database: DUOWAVE_DB_COPY=<its state folder>"]
    fn the_work_cards_migration_on_a_copy_of_a_live_database() {
        let Some(dir) = std::env::var_os("DUOWAVE_DB_COPY") else { return };
        let db = Arc::new(Db::open(Some(std::path::Path::new(&dir))).expect("the copy opens and migrates"));
        let one = |sql: &str| -> i64 { db.with(|c| c.query_row(sql, [], |row| row.get(0))).unwrap() };
        let columns: Vec<String> = db
            .with(|c| c.prepare("PRAGMA table_info(works)")?.query_map([], |row| row.get::<_, String>(1))?.collect())
            .unwrap();
        assert!(one("SELECT MAX(version) FROM schema_migrations") >= 23, "0023 applied");
        assert!(columns.contains(&"card".to_string()), "no column card: {columns:?}");
        let before = one("SELECT COUNT(*) FROM works");
        let works = Works::open(Some(db.clone()));
        let all = works.all(None, None);
        assert_eq!(all.len() as i64, before, "every work there reads");
        assert!(all.iter().all(|work| work.card.is_none()), "no work had a card before");
        let work = works.create(new("computer", "Проверка копии", Via::Text));
        let card =
            WorkCard {
                parts: serde_json::json!({"items": [{"title": "Тихий берег"}]}), at: 1, ..WorkCard::default()
            };
        works.update(&work.id, |work| work.card = Some(card.clone()));
        let read = Works::open(Some(db.clone())).get(&work.id).expect("kept");
        assert_eq!(read.card, Some(card));
        db.with(|c| c.execute("DELETE FROM works WHERE id = ?1", [&work.id])).unwrap();
        db.with(|c| c.execute("DELETE FROM search_rows WHERE kind = 'works' AND ref = ?1", [&work.id])).unwrap();
        assert_eq!(one("SELECT COUNT(*) FROM works"), before, "nothing left behind");
        eprintln!("copy: 0023 applied; works {before}, none with a card; a work with a card kept and read back");
    }

    /// An agent's card is kept with its work and read back after a restart, with the words a person replied with.
    #[test]
    fn an_agents_card_stays_with_its_work() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(dir.path())).unwrap());
        let works = Works::open(Some(db.clone()));
        let work = works.create(new("computer", "Фильмы на вечер", Via::Text));
        assert_eq!(work.card, None);
        let parts =
            serde_json::json!({"items": [{"title": "Тихий берег", "value": "8,1"}], "say": "Нашёл три фильма."});
        works.update(&work.id, |work| {
            let replied = Some("Сеансы · «Тихий берег»".into());
            work.card = Some(WorkCard { parts: parts.clone(), replied, at: 7, ..WorkCard::default() });
        });
        drop(works);
        let read = Works::open(Some(db)).get(&work.id).unwrap().card.expect("the card");
        assert_eq!(read.say(), Some("Нашёл три фильма."));
        assert_eq!((read.parts, read.replied.as_deref(), read.at), (parts, Some("Сеансы · «Тихий берег»"), 7));
    }

    /// Stage 1 of docs/plans/agent-first-decisions.md: a work keeps the person's phrase, its language, its time, what
    /// it made and its lines across a restart; a work kept before them reads with none.
    #[test]
    fn a_work_keeps_its_phrase_language_time_things_and_lines() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(dir.path())).unwrap());
        let works = Works::open(Some(db.clone()));
        let mut asked = new("kitchen", "Рецепты", Via::Voice);
        asked.origin.language = Some("en".into());
        let work = works.create(asked);
        assert_eq!((work.language.as_str(), work.origin.language.as_deref()), ("en", Some("en")), "the phrase's");
        let draft = |title: &str| Made { kind: made::DRAFT.into(), id: "p-1".into(), title: title.into(), at: 5 };
        works.made(&work.id, draft("Рецепты"));
        works.made(&work.id, draft("Рецепты ужина"));
        let card = Made { kind: made::CARD.into(), id: work.id.clone(), title: "Три рецепта".into(), at: 6 };
        works.made(&work.id, card);
        works.update(&work.id, |work| {
            work.said = Some("find three dinner recipes".into());
            work.due_at = Some(60_000);
            work.lines.push(WorkLine {
                device: "kitchen".into(),
                text: "Recipes: done.".into(),
                at: 7,
                said_at: None,
                missed: Some(lines::UNSAID.into()),
                dropped: None,
            });
        });
        // A work kept before migration 0029: none of them.
        db.with(|c| {
            c.execute(
                "INSERT INTO works (id, kind, executor, title, state, brief, notes, origin, device, started_at, updated_at)
                 VALUES ('90', 'app', 'workshop', 'Старая', 'done', 'старое', '[]', ?1, 'kitchen', 1, 2)",
                [r#"{"activator":"word","device":"kitchen","via":"voice"}"#],
            )
        })
        .unwrap();
        drop(works);
        let works = Works::open(Some(db));
        let read = works.get(&work.id).unwrap();
        assert_eq!(read.said.as_deref(), Some("find three dinner recipes"));
        assert_eq!((read.language.as_str(), read.due_at), ("en", Some(60_000)));
        let made: Vec<(&str, &str)> = read.made.iter().map(|made| (made.kind.as_str(), made.title.as_str())).collect();
        assert_eq!(made, [("draft", "Рецепты ужина"), ("card", "Три рецепта")], "one draft, renamed; then the card");
        assert!(read.lines[0].waits());
        let old = works.get("90").expect("an old work reads");
        assert_eq!((old.said, old.language.as_str(), old.made.len(), old.lines.len()), (None, "", 0, 0));
        let json = serde_json::to_value(&read).unwrap();
        assert_eq!(json["said"], "find three dinner recipes");
        assert_eq!(json["lines"][0]["missed"], "unsaid");
        assert_eq!(json["made"][1]["kind"], "card");
    }

    /// Stage 2 of docs/plans/agent-first-decisions.md: what the face gave beside the brief is kept (migration 0030), and
    /// a work that waits for its time outlives a restart in the queue, while one queued for the limits is cut.
    #[test]
    fn a_work_keeps_what_was_asked_and_waits_for_its_time_across_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(dir.path())).unwrap());
        let works = Works::open(Some(db.clone()));
        let waiting = works.create(new("kitchen", "Рецепты", Via::Voice));
        let asked = Asked {
            when: Some("через минуту".into()),
            show: Some("desk".into()),
            continues: Some("3".into()),
            folder: Some("Сайт".into()),
        };
        works.update(&waiting.id, |work| {
            work.state = WorkState::Queued;
            work.due_at = Some(now_ms() + 60_000);
            work.asked = asked.clone();
        });
        let queued = works.create(new("kitchen", "Часы", Via::Voice));
        works.update(&queued.id, |work| work.state = WorkState::Queued);
        drop(works);
        let works = Works::open(Some(db));
        let read = works.get(&waiting.id).unwrap();
        assert_eq!((read.state, &read.asked), (WorkState::Queued, &asked), "it still waits for its time");
        assert_eq!(works.get(&queued.id).unwrap().state, WorkState::Interrupted);
        assert_eq!(serde_json::to_value(&read).unwrap()["asked"]["show"], "desk");
        assert!(serde_json::to_value(works.get(&queued.id).unwrap()).unwrap().get("asked").is_none(), "none asked");
    }

    /// A work with no language of its phrase takes the talk's on its device: the device's latest phrase's, else its
    /// character's.
    #[test]
    fn a_work_with_no_language_of_its_own_takes_the_talks() {
        let works = Works::open(None);
        assert_eq!(works.create(new("kitchen", "Часы", Via::Voice)).language, "ru", "Russian before the personas");
        works.set_langs(Arc::new(|_: &str| crate::memory::text::Lang::En));
        assert_eq!(works.create(new("kitchen", "Clock", Via::Voice)).language, "en", "the character's");
        works.heard_in("kitchen", "de");
        let work = works.create(new("kitchen", "Uhr", Via::Voice));
        assert_eq!((work.language.as_str(), work.origin.language.as_deref()), ("de", Some("de")));
    }

    /// Finding 7 of the hand check of 09.12: a work begun outside (Claude Code seen by the gateway) has a course of its
    /// own, never the course of the device's last phrase.
    #[test]
    fn a_work_begun_outside_has_a_course_of_its_own() {
        let db = Arc::new(Db::memory());
        let works = Works::open(Some(db.clone()));
        let recipes = crate::course::new_course();
        db.course().open("computer", &recipes);
        let ours = works.create(new("computer", "Рецепты", Via::Text));
        assert_eq!(ours.course.as_deref(), Some(recipes.as_str()), "a phrase's work is on its course");
        let outside = works.create_outside(new("computer", "widget flow update", Via::Text));
        assert!(outside.outside);
        let course = outside.course.expect("a course");
        assert!(crate::course::valid_course(&course) && course != recipes, "its own: {course}");
    }

    /// docs/plans/task-threads.md, section 1: the first work and every one that went on from it are one task, a month
    /// later and after a restart too; deleted, the task takes all of them.
    #[test]
    fn works_that_go_on_from_each_other_are_one_task_for_good() {
        let db = Arc::new(Db::memory());
        let works = Works::open(Some(db.clone()));
        let new = |title: &str| NewWork {
            kind: SYSTEM,
            face: None,
            executor: "system".into(),
            target: None,
            title: title.into(),
            brief: title.into(),
            origin: Origin::computer(crate::talk::Activator::Text),
            again: false,
        };
        let first = works.create(new("Меню"));
        assert_eq!(first.task, first.id, "a work that goes on from nothing is a task of its own");
        let second = works.create(new("Крупнее цены"));
        works.link(&second.id, None, Some(first.id.clone()), false);
        let third = works.create(new("Добавь чай"));
        works.link(&third.id, None, Some(second.id.clone()), false);
        let other = works.create(new("Афиша"));
        let done = |work: &mut Work| {
            work.state = WorkState::Done;
            work.ended_at = Some(1);
        };
        for id in [&first.id, &second.id, &third.id, &other.id] {
            works.update(id, done);
        }
        let works = Works::open(Some(db));
        assert!(works.all(None, None).is_empty(), "the program holds the last month's");
        let titles = |works: Vec<Work>| works.into_iter().map(|work| work.title).collect::<Vec<_>>();
        assert_eq!(titles(works.in_task(&first.id)), ["Меню", "Крупнее цены", "Добавь чай"]);
        assert_eq!(works.task_of(&third.id).as_deref(), Some(first.id.as_str()));
        assert_eq!(titles(works.ended_before((10, ""), 2, Of::Any)).len(), 2);
        assert_eq!(works.page(0, 10).len(), 4);
        // Its next run is held again, and the number after it is new.
        let next = works.create(new("Ещё крупнее"));
        assert_eq!(next.id, "5");
        works.link(&next.id, None, Some(third.id.clone()), false);
        assert_eq!(works.in_task(&first.id).len(), 4);
        works.update(&first.id, |work| work.title = "Меню кофейни".into());
        assert_eq!(works.get(&first.id).unwrap().title, "Меню кофейни");
        assert_eq!(works.forget_task(&first.id).len(), 4);
        assert!(works.in_task(&first.id).is_empty() && works.get(&second.id).is_none());
        assert_eq!(works.ids().into_iter().collect::<Vec<_>>(), [other.id]);
    }

    #[test]
    fn the_same_words_are_the_same_task_and_new_ones_are_not() {
        assert!(same_words("Найди три фильма на вечер", "найди три фильма на вечер."));
        assert!(same_words(
            "Найди три рецепта ужина и поставь их на стол",
            "Найди три рецепта ужина, поставь их на стол"
        ));
        assert!(!same_words("Найди три комедии на вечер", "А можешь более современные комедии?"));
        assert!(!same_words("Найди три рецепта ужина", "А ещё три рецепта десерта"));
        assert!(!same_words("", "найди"));
        let mut work = Works::open(None).create(new("kitchen", "Фильмы", Via::Voice));
        work.brief = format!("Подбери три фильма на вечер\n\n{NOTES_MARK}\nСейчас: вечер");
        work.said = Some("найди три фильма на вечер".into());
        assert!(repeats_task(&work, "подбери три фильма на вечер"), "the brief, without DuoWave's notes");
        assert!(repeats_task(&work, "Найди три фильма на вечер"), "the phrase as said");
        assert!(!repeats_task(&work, "Нажата кнопка «Сеансы»."));
    }

    /// The hand check of 11.12, finding 26: an agent's card ended its work before the agent ticked its last entry, and
    /// the board said «Готово · 2 из 3». A work that ends done closes its plan as the record has it: the entry it was
    /// at is done; a work stopped keeps what is left as left.
    #[test]
    fn a_work_that_ends_done_closes_the_entry_it_was_at() {
        use super::super::plans::{EntryState, Plan, PlanEntry, PlanFrom};
        let works = Works::open(None);
        let plan = |states: &[EntryState]| {
            let given =
                states.iter().enumerate().map(|(n, state)| PlanEntry::new(format!("Шаг {n}"), *state)).collect();
            Plan::made(given, None, PlanFrom::Tool, None, None, 1).unwrap()
        };
        let counts = |work: &Work| work.plan.as_ref().map(|plan| (plan.done, plan.total));
        let (done, pending) = (EntryState::Done, EntryState::Pending);
        let card = works.create(new("pc", "Карточка", Via::Text));
        works.update(&card.id, |work| work.plan = Some(plan(&[done, done, pending])));
        let ended = works.update(&card.id, |work| work.state = WorkState::Ready).unwrap();
        assert_eq!(counts(&ended), Some((3, 3)), "the entry its card did is done");
        let later = works.update(&card.id, |work| work.said_at = Some(5)).unwrap();
        assert_eq!(counts(&later), Some((3, 3)), "closed once, at its end");

        let left = works.create(new("pc", "Много шагов", Via::Text));
        works.update(&left.id, |work| work.plan = Some(plan(&[done, EntryState::Working, pending])));
        let ended = works.update(&left.id, |work| work.state = WorkState::Done).unwrap();
        let states: Vec<EntryState> = ended.plan.as_ref().unwrap().entries.iter().map(|entry| entry.state).collect();
        assert_eq!(states, [done, done, pending], "the working entry is done; the one after it is really left");

        let stopped = works.create(new("pc", "Остановлена", Via::Text));
        works.update(&stopped.id, |work| work.plan = Some(plan(&[done, pending])));
        works.update(&stopped.id, |work| {
            work.question =
                Some(serde_json::from_value(serde_json::json!({ "text": "Рядом или заменить?", "until": 1 })).unwrap())
        });
        let ended = works.update(&stopped.id, |work| work.state = WorkState::Stopped).unwrap();
        assert_eq!(counts(&ended), Some((1, 2)), "a stopped work's entries left stay left");
        assert!(ended.question.is_none(), "a stopped work waits for no answer");
    }

    fn new(device: &str, title: &str, via: Via) -> NewWork {
        let origin = match via {
            Via::Voice => Origin::station(device, true),
            Via::Text => Origin::computer(Activator::Text),
        };
        NewWork {
            kind: APP,
            face: Some(Face::Widget),
            executor: "workshop".into(),
            target: None,
            title: title.into(),
            brief: format!("{title}: всё желание"),
            origin,
            again: false,
        }
    }

    /// Stage 3 of docs/plans/agent-first-decisions.md: a draft an agent's work made at the bench is one entry by its
    /// id whatever its shape is found to be later; the work shows its last draft, and the draft names the works that
    /// made it.
    #[test]
    fn an_agents_work_knows_the_drafts_it_made_by_what_they_are() {
        let works = Works::open(None);
        let task = |target: &str| NewWork {
            kind: SYSTEM,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: Some(target.into()),
            ..new("pc", "Задача", Via::Text)
        };
        let thing =
            |kind: &str, id: &str, title: &str| Made { kind: kind.into(), id: id.into(), title: title.into(), at: 1 };
        let work = works.create(task("agent-a1/dw-1"));
        assert!(work.bench_draft().is_none(), "nothing made yet");
        works.made(&work.id, thing(made::WIDGET, "p-1", "Часы"));
        // Its manifest said it is an app with a window: the same entry, now an app.
        let work = works.made(&work.id, thing(made::APP, "p-1", "Часы")).unwrap();
        assert_eq!(work.made.len(), 1, "{:?}", work.made);
        assert_eq!(work.bench_draft().map(|made| made.kind.as_str()), Some(made::APP));
        let work = works.made(&work.id, thing(made::SKILL, "coffee", "Как заказать кофе")).unwrap();
        assert_eq!(work.bench_draft().map(|made| made.id.as_str()), Some("p-1"), "a skill is no draft");
        let again = works.create(task("agent-a1/dw-2"));
        works.made(&again.id, thing(made::WIDGET, "p-1", "Часы"));
        let ids: Vec<String> = works.made_of("p-1").into_iter().map(|work| work.id).collect();
        assert_eq!(ids.len(), 2, "both works made it: {ids:?}");
        assert!(works.made_of("p-2").is_empty());
        assert_eq!((made::face(made::THEME), made::face(made::SKILL)), (Some(Face::Theme), None));
    }

    /// An agent's rounds through the model door are summed into the task it is on: the one work going on in its
    /// system; two at once leave the deal the agent's alone.
    #[test]
    fn finds_the_one_work_going_on_in_a_system() {
        let works = Works::open(None);
        let task = |target: &str| NewWork {
            kind: SYSTEM,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: Some(target.into()),
            ..new("pc", "Задача", Via::Text)
        };
        assert!(works.going_in_system("agent-a1").is_none());
        let one = works.create(task("agent-a1/dw-1"));
        works.create(task("agent-b2/dw-1"));
        assert_eq!(works.going_in_system("agent-a1").map(|work| work.id), Some(one.id.clone()));
        let two = works.create(task("agent-a1/dw-2"));
        assert!(works.going_in_system("agent-a1").is_none(), "two at once: none");
        works.update(&two.id, |work| work.state = WorkState::Ready);
        assert_eq!(works.going_in_system("agent-a1").map(|work| work.id), Some(one.id));
    }

    #[test]
    fn keeps_a_work_from_the_wish_to_its_end_and_a_restart_interrupts_what_went_on() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(dir.path())).unwrap());
        let works = Works::open(Some(db.clone()));
        let spanish = works.create(new("kitchen", "Испанский: слова дня", Via::Voice));
        let done = works.create(new("kitchen", "Полив", Via::Voice));
        assert_eq!((spanish.id.as_str(), done.id.as_str()), ("1", "2"));
        works.update(&spanish.id, |work| {
            work.target = Some("golos-vidzhet-1".into());
            work.notes.push(note_of("и ещё кнопку произношения", Origin::station("kitchen", true), 5));
        });
        works.update(&done.id, |work| {
            work.state = WorkState::Done;
            work.result =
                Some(WorkResult {
                    line: "Полив: готово.".into(), end: Some(End::Desk), ..WorkResult::default()
                });
        });
        assert_eq!(works.going(), 1);
        assert!(works.get("2").unwrap().ended_at.is_some(), "an ended work knows when");
        assert_eq!(works.get("[1]").unwrap().notes.len(), 1, "a label finds it too");
        drop(works);

        // The gateway restarted: what went on is interrupted; nothing restarts; new ids go on after the old ones.
        let works = Works::open(Some(db));
        let spanish = works.get("1").unwrap();
        assert_eq!(spanish.state, WorkState::Interrupted);
        assert!(spanish.ended_at.is_some());
        assert_eq!(
            (spanish.target.as_deref(), spanish.notes[0].text.as_str()),
            (Some("golos-vidzhet-1"), "и ещё кнопку произношения")
        );
        assert_eq!(works.get("2").unwrap().result.unwrap().end, Some(End::Desk));
        assert_eq!(works.create(new("hall", "Часы", Via::Voice)).id, "3");
        assert_eq!(works.of_target("workshop", "golos-vidzhet-1").unwrap().id, "1");
        assert_eq!(works.all(Some("hall"), None).len(), 1);
        assert_eq!(works.all(None, Some(WorkState::Interrupted)).len(), 1);
        // The layer takes the works the stop cut once (always-on.md, section 10).
        let cut: Vec<String> = works.cut_at_start().into_iter().map(|work| work.id).collect();
        assert_eq!(cut, ["1"]);
        assert!(works.cut_at_start().is_empty(), "once");
    }

    #[test]
    fn two_go_on_at_once_one_by_voice_every_two_minutes_and_ten_a_day() {
        let works = Works::open(None);
        let kitchen = Origin::station("kitchen", true);
        let now = now_ms();
        assert_eq!(works.may_start(&kitchen, false, now), Ok(()));
        let first = works.create(new("kitchen", "Раз", Via::Voice));
        assert!(
            matches!(works.may_start(&kitchen, false, now), Err(Refused::TooSoon(ms)) if ms > 0 && ms <= NEW_EVERY_MS)
        );
        assert_eq!(works.may_start(&kitchen, true, now), Ok(()), "an edit of a thing is not a new one");
        assert_eq!(works.may_start(&Origin::station("hall", true), false, now), Ok(()), "another device");
        assert_eq!(works.may_start(&kitchen, false, now + NEW_EVERY_MS + 1000), Ok(()));
        works.create(new("hall", "Два", Via::Voice));
        // Two go on: the places are the Workshop's to count (talk/builds.rs), not the limits'.
        assert_eq!(works.may_start(&Origin::computer(Activator::Text), false, now), Ok(()), "typed is not by voice");
        assert_eq!(works.builds_going(), 2);
        works.update(&first.id, |work| work.state = WorkState::Ready);
        assert_eq!(works.builds_going(), 1);
        for n in 0..8 {
            let work = works.create(new(&format!("room-{n}"), "Ещё", Via::Voice));
            works.update(&work.id, |work| work.state = WorkState::Done);
        }
        assert_eq!(
            works.may_start(&Origin::station("attic", true), false, now + NEW_EVERY_MS + 1000),
            Err(Refused::Enough)
        );
    }
}

#[cfg(test)]
mod folders {
    use super::*;
    use crate::talk::origin::Activator;

    /// A work in a folder has its own count (decision 16, router-and-works stage 5): while it goes on the workshop
    /// still makes its two, and a second work in folders waits; the day's new works by voice count the folders' and
    /// the things' together.
    #[test]
    fn a_work_in_a_folder_holds_back_only_another_and_counts_with_the_things_for_the_day() {
        let works = Works::open(None);
        let typed = Origin::computer(Activator::Text);
        let now = now_ms();
        let folder = |device: &str| NewWork {
            kind: FOLDER,
            face: None,
            executor: "folder".into(),
            target: None,
            title: "Опечатка".into(),
            brief: "поправь опечатку".into(),
            origin: Origin::station(device, true),
            again: false,
        };
        let thing = |title: &str| NewWork {
            kind: APP,
            face: Some(Face::Widget),
            executor: "workshop".into(),
            target: None,
            title: title.into(),
            brief: title.into(),
            origin: Origin::computer(Activator::Text),
            again: false,
        };
        works.create(folder("kitchen"));
        assert_eq!(works.may_start_kind(FOLDER, &typed, false, now), Err(Refused::Busy), "one in folders at a time");
        assert_eq!(works.may_start(&typed, false, now), Ok(()));
        works.create(thing("Часы"));
        assert_eq!(works.may_start(&typed, false, now), Ok(()), "the workshop's second");
        works.create(thing("Погода"));
        assert_eq!(works.builds_going(), 2, "the workshop's two go on");
        assert_eq!(works.may_start_kind(TOOL, &typed, false, now), Ok(()), "a background tool is not held");
        let ids: Vec<String> = works.list().iter().map(|work| work.id.clone()).collect();
        for id in ids {
            works.update(&id, |work| work.state = WorkState::Done);
        }
        // Nine new works by voice today — one in a folder among them —, then a tenth in a folder: the next, of either
        // kind, is refused.
        for n in 0..8 {
            let work = works.create(NewWork { origin: Origin::station(&format!("room-{n}"), true), ..thing("Ещё") });
            works.update(&work.id, |work| work.state = WorkState::Done);
        }
        let attic = Origin::station("attic", true);
        assert_eq!(works.may_start_kind(FOLDER, &attic, false, now), Ok(()));
        let ninth = works.create(folder("hall"));
        works.update(&ninth.id, |work| work.state = WorkState::Done);
        assert_eq!(works.may_start_kind(FOLDER, &attic, false, now), Err(Refused::Enough));
        assert_eq!(works.may_start(&attic, false, now), Err(Refused::Enough));
    }
}

/// The first rule of «Задел на несколько дел»: a work is found only by its id — with the limit raised, five works go
/// on at once, and each gets its own words added on the way.
#[cfg(test)]
mod many {
    use std::sync::{Arc, Mutex, OnceLock, Weak};

    use futures::future::BoxFuture;

    use super::*;
    use crate::core::events::EventBus;
    use crate::talk::executor::{Closed, Doing, Executor, Reporter, Started};
    use crate::talk::layer::TalkLayer;
    use crate::talk::origin::Activator;
    use crate::talk::works::WORKSHOP;

    /// An executor that keeps what it was given.
    #[derive(Default)]
    struct Keeper {
        added: Mutex<Vec<(String, String)>>,
        /// Each «на стол»: whether it was said at home.
        put_home: Mutex<Vec<bool>>,
        /// Set — a work is ready, and asked about, before its beginning was said.
        quick: OnceLock<Weak<TalkLayer>>,
    }

    impl Executor for Keeper {
        fn name(&self) -> &'static str {
            WORKSHOP
        }
        fn listen(&self, _reports: Reporter) {}
        fn start(&self, work: &Work) -> Result<Started, String> {
            if let Some(layer) = self.quick.get().and_then(Weak::upgrade) {
                layer.asked.ask(work.device(), &work.id, crate::talk::asked::Kind::Ready, false);
            }
            Ok(Started { target: format!("thing-{}", work.id), title: work.title.clone(), note: None })
        }
        fn add(&self, work: &Work, text: &str) -> bool {
            self.added.lock().unwrap().push((work.target.clone().unwrap_or_default(), text.to_string()));
            true
        }
        fn thing(&self, _name: &str) -> Option<Started> {
            None
        }
        fn open<'a>(&'a self, target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
            Box::pin(async move { Ok(Started { target: target.to_string(), title: target.to_string(), note: None }) })
        }
        fn status(&self, _work: &Work) -> Option<Doing> {
            Some(Doing::Writing)
        }
        fn details(&self, _work: &Work) -> Option<String> {
            None
        }
        fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, crate::talk::executor::Facts> {
            Box::pin(async { crate::talk::executor::Facts::default() })
        }
        fn put<'a>(
            &'a self,
            _work: &'a Work,
            _end: End,
            by: crate::talk::executor::ByVoice,
        ) -> BoxFuture<'a, Result<crate::talk::executor::Put, String>> {
            self.put_home.lock().unwrap().push(by.home);
            Box::pin(async { Ok(crate::talk::executor::Put::Parked) })
        }
        fn stop(&self, _work: &Work) -> bool {
            true
        }
    }

    /// Self-host, stage 1: «на стол» carries whether it was said at home, so a new app's rights are agreed to at home
    /// only. A typed phrase from outside, a program's and one read back from the records are not at home; a station's
    /// room is.
    #[tokio::test]
    async fn the_desk_knows_whether_the_yes_was_said_at_home() {
        let layer = TalkLayer::new(None, EventBus::new());
        let keeper = Arc::new(Keeper::default());
        layer.add_executor(keeper.clone());
        layer.start(Origin::computer(Activator::Text), "сделай часы", None, Some("Часы"), true).unwrap();
        let id = layer.works().all(None, None)[0].id.clone();
        let work = layer.works().update(&id, |work| work.state = WorkState::Ready).unwrap();
        let outside = Origin::computer(Activator::Text);
        let at_home = Origin::computer(Activator::Text).at_home(true);
        let station = Origin::station("kitchen", false);
        for origin in [&outside, &at_home, &station] {
            layer.desk(origin, &work).await.unwrap();
        }
        assert_eq!(*keeper.put_home.lock().unwrap(), vec![false, true, true]);
        let read: Origin = serde_json::from_value(serde_json::to_value(&at_home).unwrap()).unwrap();
        assert!(!read.home, "read back from the records, a phrase is not at home");
    }

    #[tokio::test]
    async fn five_works_go_on_at_once_and_each_gets_its_own_notes() {
        let layer = TalkLayer::new(None, EventBus::new());
        let keeper = Arc::new(Keeper::default());
        layer.add_executor(keeper.clone());
        layer.works().set_at_once(5);
        let typed = || Origin::computer(Activator::Text);
        let titles = ["Часы", "Погода в Лиссабоне", "Курс доллара", "Слова дня", "Полив цветов"];
        for title in titles {
            let said = layer.start(typed(), &format!("сделай {title}"), None, Some(title), true).unwrap();
            assert!(said.starts_with("Делаю: "), "{said}");
        }
        assert_eq!(layer.works().going(), 5);
        let sixth = layer.start(typed(), "ещё одно", None, Some("Ещё"), true).unwrap();
        assert!(crate::talk::taken::tests::waits(&sixth, "Ещё"), "the sixth waits in the queue: {sixth}");
        assert_eq!(layer.works().all(None, Some(WorkState::Queued)).len(), 1);
        for (n, title) in titles.iter().enumerate() {
            let label = format!("р{}", n + 1);
            let said = layer.add(typed(), &format!("и ещё {n}"), Some(&label), false).await.unwrap();
            assert!(crate::talk::taken::tests::names(&said, title), "the work the words went to: {said}");
        }
        for work in layer.works().all(None, None).into_iter().filter(|work| !work.state.queued()) {
            assert_eq!(work.notes.len(), 1, "{}", work.title);
            let n = work.id.parse::<usize>().unwrap() - 1;
            assert_eq!(work.notes[0].text, format!("и ещё {n}"));
        }
        let added = keeper.added.lock().unwrap().clone();
        let expected: Vec<(String, String)> =
            (0..5).map(|n| (format!("thing-{}", n + 1), format!("и ещё {n}"))).collect();
        assert_eq!(added, expected);
        // Several going on and none named: the person is asked which, of three at most, the one talked about last first
        // (layer 2 of docs/plans/continuous-talk-b9-fixes.md).
        let asked = layer.add(typed(), "покрупнее", None, false).await.unwrap_err();
        let crate::talk::work_tools::Refusal::Which(things) = asked else { panic!("{asked:?}") };
        let labels: Vec<&str> = things.iter().map(|(_, label)| label.as_str()).collect();
        assert_eq!(labels, ["р5", "р4", "р3"]);
    }

    /// A work quicker than the words of its beginning (24.12, a test under load): «На стол или примерить?» was asked
    /// first, «Что-то ещё добавить?» came after and took its place, so «да» was answered «Что добавить?».
    #[tokio::test]
    async fn a_work_ready_before_its_beginning_was_said_keeps_its_own_question() {
        use crate::talk::asked::Kind;
        use crate::talk::origin::COMPUTER;

        let layer = TalkLayer::new(None, EventBus::new());
        let keeper = Arc::new(Keeper::default());
        let _ = keeper.quick.set(Arc::downgrade(&layer));
        layer.add_executor(keeper);
        let said = layer.start(Origin::computer(Activator::Text), "сделай часы", None, Some("Часы"), true).unwrap();
        assert!(said.starts_with("Делаю: "), "{said}");
        let id = layer.works().all(None, None)[0].id.clone();
        let open = layer.asked.open(COMPUTER).map(|question| (question.work, question.kind));
        assert_eq!(open, Some((id, Kind::Ready)));
    }

    /// 20.11: «Делаю: … Что-то ещё добавить?» is the device's question. «Нет, не надо» answers it — the work goes on;
    /// a lone «да» asks what; «и ещё…» goes into the work; «как там» stays a question about it; only «останови» stops.
    #[tokio::test]
    async fn the_answer_no_to_anything_else_lets_the_work_go_on_and_only_a_stop_stops_it() {
        use crate::talk::asked::Kind;
        use crate::talk::origin::COMPUTER;
        use crate::talk::rules::{Heard, TalkRules};

        let layer = TalkLayer::new(None, EventBus::new());
        let keeper = Arc::new(Keeper::default());
        layer.add_executor(keeper.clone());
        let rules = TalkRules::new(&layer);
        let typed = || Origin::computer(Activator::Answer);
        let said = layer.start(typed(), "сделай часы", None, Some("Часы"), true).unwrap();
        assert!(said.ends_with("Что-то ещё добавить?"), "{said}");
        let id = layer.works().all(None, None)[0].id.clone();
        assert_eq!(layer.asked.open(COMPUTER).map(|question| question.kind), Some(Kind::Extra));
        let answer = |text: &str| rules.answer_on(&crate::skills::text::normalize(text), COMPUTER);

        for no in ["Нет, не надо", "Нет, не надо ничего больше добавлять", "Ничего", "Так оставь"]
        {
            layer.asked.ask(COMPUTER, &id, Kind::Extra, false);
            let heard = answer(no).expect(no);
            assert_eq!(rules.act(heard, typed()).await.as_deref(), Some("Хорошо, продолжаю."), "{no}");
            assert!(layer.works().get(&id).is_some_and(|work| work.going()), "{no}: the work goes on");
        }
        assert!(keeper.added.lock().unwrap().is_empty(), "nothing was added");

        layer.asked.ask(COMPUTER, &id, Kind::Extra, false);
        assert_eq!(rules.act(answer("Да").unwrap(), typed()).await.as_deref(), Some("Что добавить?"));
        assert_eq!(layer.asked.open(COMPUTER).map(|question| question.kind), Some(Kind::Extra), "asked again");
        // An addition has no fixed words since 05.12 (docs/plans/works-context.md): the reader reads it.
        assert_eq!(answer("И ещё секундную стрелку"), None);
        // Other words — a wish, talk in the room — are not the answer: the reader tells them apart.
        layer.asked.ask(COMPUTER, &id, Kind::Extra, false);
        assert_eq!(answer("А что на ужин?"), None);
        assert_eq!(answer("Да, сделай фон синим"), None);

        layer.asked.ask(COMPUTER, &id, Kind::Extra, false);
        assert_eq!(answer("Как там?"), None, "a question about the work is not the answer");
        assert!(!matches!(answer("Останови"), Some(Heard::Answer { answer: crate::talk::ready::Answer::No, .. })));
        let said = rules.act(answer("Останови").unwrap(), typed()).await.unwrap_or_default();
        // The executor was asked to stop; its report ends the record.
        assert!(said.starts_with("Остановлено"), "{said}");
    }
}
