//! Handoff (docs/plans/course-and-lessons.md, section 3): a work goes on with another system, or with its own in its
//! own session, at any time. By voice («передай эту работу Codex», «пусть дальше Claude», «продолжи вчерашнюю
//! работу»), from the work's page («Передать…»), as the answer to a limit's question, and as the offer of a failed or
//! unfinished end.
//!
//! Two ways, the first that works:
//!
//! 1. Native resume: the same system, and it can go on in its own session (our runner's `again`, an agent's
//!    `follow_up`). The note is short: the time passed and the words added since.
//! 2. Brief: another system, or the session is gone. A new work in the target system, with the brief as its task.
//!
//! The brief is built here by code from the work's events and records, never by a model. It is a list of parts, so a
//! later context source is one more part: the marker, the task and the words added, what is done, what is open, the
//! folder's lessons, what to do. At most `BRIEF_MAX` bytes: the oldest steps fold into counts first. Lines that were
//! not seen by the hub carry a mark: a system's own words, a model's guess. The brief is in the language the work was
//! asked in (docs/plans/multilingual-speech.md); what is said to the person, in the language of the phrase.
//!
//! After a handoff the new work has `from_work` and the left work's course; the left one stops, and its record says
//! where it went. The handoff is a `handoff` event.

use std::sync::OnceLock;

use serde::Serialize;
use serde_json::{json, Value};

use super::asked::{Kind, Pending};
use super::executor::Closed;
use super::folder::{FolderAsk, FOLDER_EXECUTOR};
use super::layer::{AgentReach, TalkLayer};
use super::origin::Origin;
use super::pack::{self, fill, HandoffWords};
use super::system::DUOWAVE;
use super::systems::system_of;
use super::work_tools::Refusal;
use super::works::{brief_of_person, NewWork, Offer, Work, WorkResult, WorkState, FOLDER, SYSTEM};
use crate::course::{self, kinds, Event, Filter, How};
use crate::memory::lessons::{block_for, Used};
use crate::utils::time::now_ms;

/// A brief is at most this long, in bytes: the inbox's body limit.
pub const BRIEF_MAX: usize = 16 * 1024;
/// At most this many events of each work of a chain are read for its brief.
const EVENTS: usize = 4000;
/// At most this many works back along `from_work`.
const CHAIN: usize = 12;

/// Who takes a work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taker {
    /// A work system, by its id.
    System(String),
    /// Our runner, with the agent named, or the folder's own.
    Ours(Option<String>),
}

/// A taker as the panel lists it: its id (a system's, or one of our runner's agents) and its title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TakerItem {
    pub id: String,
    pub title: String,
}

/// One step of a work, as the brief tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Read(String),
    Edit(String),
    Search(String),
    Command {
        command: String,
        ok: Option<bool>,
    },
    Tool {
        tool: String,
        what: String,
    },
    /// A line a system or a run said, and how it is known.
    Says {
        text: String,
        how: How,
    },
    Retry(String),
    Denied {
        tool: String,
        why: String,
    },
    /// A run or an earlier work of the chain ended: how, and its line.
    Ended {
        outcome: String,
        text: Option<String>,
    },
}

/// A step from an event of the log; None: not a step the brief tells.
fn step_of(event: &Event) -> Option<Step> {
    let text = || event.text.clone().unwrap_or_default();
    Some(match event.kind.as_str() {
        kinds::STEP_TOOL => {
            let tool = event.field("tool").unwrap_or_default().to_string();
            let path = event.field("path").filter(|path| !path.is_empty()).map(str::to_string);
            if let Some(command) = event.field("command").filter(|command| !command.trim().is_empty()) {
                let ok = event.data.as_ref().and_then(|data| data.get("ok")).and_then(Value::as_bool);
                return Some(Step::Command { command: command.to_string(), ok });
            }
            let lowered = tool.to_lowercase();
            let has = |words: &[&str]| words.iter().any(|word| lowered.contains(word));
            match path {
                Some(path) if has(&["edit", "write", "patch", "create", "replace", "delete", "apply", "move"]) => {
                    Step::Edit(path)
                }
                Some(path) if has(&["read", "view", "open", "cat"]) => Step::Read(path),
                what if has(&["grep", "glob", "search", "find", "list"]) => Step::Search(what.unwrap_or_else(text)),
                what => Step::Tool { tool, what: what.unwrap_or_else(text) },
            }
        }
        kinds::STEP_SAYS | kinds::STEP_CHORE => {
            let said = text();
            if said.trim().is_empty() {
                return None;
            }
            Step::Says { text: said, how: event.how }
        }
        kinds::STEP_RETRY => Step::Retry(event.field("why").map(str::to_string).unwrap_or_else(text)),
        kinds::STEP_DENIED => Step::Denied {
            tool: event.field("tool").unwrap_or_default().to_string(),
            why: event.field("why").map(str::to_string).unwrap_or_else(text),
        },
        kinds::STEP_END => {
            let outcome = event.field("outcome").unwrap_or_default().to_string();
            // A run that ended well says nothing new: the next steps follow it.
            if matches!(outcome.as_str(), "" | "done" | "ready" | "ok" | "success" | "ended") {
                return None;
            }
            Step::Ended { outcome, text: None }
        }
        kinds::WORK_END => Step::Ended {
            outcome: event.field("outcome").unwrap_or_default().to_string(),
            text: event.text.clone().filter(|text| !text.trim().is_empty()),
        },
        _ => return None,
    })
}

/// How long texts are cut when everything folded is still too long.
#[derive(Debug, Clone, Copy)]
struct Cuts {
    task: usize,
    added: usize,
    last: usize,
    files: usize,
}

const WHOLE: Cuts = Cuts { task: usize::MAX, added: usize::MAX, last: usize::MAX, files: 500 };
const SHORT: Cuts = Cuts { task: 6000, added: 300, last: 1500, files: 60 };

/// A brief for whoever takes a work next: its parts, rendered at most `BRIEF_MAX` bytes long.
#[derive(Debug, Clone)]
pub struct Brief {
    lang: &'static str,
    marker: String,
    task: String,
    /// The words the person added on the way, with their times.
    added: Vec<(u64, String)>,
    files: Vec<String>,
    steps: Vec<Step>,
    /// Whether the work's steps were recorded at all.
    recorded: bool,
    last: Option<(String, How)>,
    question: Option<(String, How)>,
    why: Option<String>,
    lessons: Option<String>,
}

impl Brief {
    /// The task as the person gave it: the new work's record keeps it.
    pub fn task(&self) -> &str {
        &self.task
    }

    /// The brief's text: whole when it fits; else the oldest steps folded into counts, as few as it takes; else the
    /// long texts cut too. Never longer than `BRIEF_MAX` bytes.
    pub fn text(&self) -> String {
        let whole = self.render(0, WHOLE);
        if whole.len() <= BRIEF_MAX {
            return whole;
        }
        let (mut low, mut high) = (1, self.steps.len());
        let mut best = None;
        while low <= high {
            let middle = low + (high - low) / 2;
            let text = self.render(middle, WHOLE);
            if text.len() <= BRIEF_MAX {
                best = Some(text);
                high = middle - 1;
            } else {
                low = middle + 1;
            }
        }
        if let Some(text) = best {
            return text;
        }
        let short = self.render(self.steps.len(), SHORT);
        if short.len() <= BRIEF_MAX {
            return short;
        }
        // Even so too long: the task gets what room is left.
        let without = self.with_task("").render(self.steps.len(), SHORT);
        let room = BRIEF_MAX.saturating_sub(without.len() + 8);
        let text = self.with_task(&cut_bytes(&self.task, room)).render(self.steps.len(), SHORT);
        cut_bytes(&text, BRIEF_MAX)
    }

    fn with_task(&self, task: &str) -> Brief {
        Brief { task: task.to_string(), ..self.clone() }
    }

    fn words(&self) -> &'static HandoffWords {
        &pack::of(self.lang).work.handoff
    }

    /// The mark of a line the hub did not see itself.
    fn mark(&self, how: How) -> String {
        let words = self.words();
        match how {
            How::Guessed => format!(" {}", words.guessed),
            How::Told => format!(" {}", words.told),
            _ => String::new(),
        }
    }

    fn step_line(&self, step: &Step) -> String {
        let words = self.words();
        match step {
            Step::Read(path) => fill(words.read, &[("path", path)]),
            Step::Edit(path) => fill(words.edited, &[("path", path)]),
            Step::Search(what) => fill(words.searched, &[("what", what)]),
            Step::Command { command, ok } => {
                let ran = fill(words.ran, &[("command", &cut_chars(command, 300))]);
                match ok {
                    Some(true) => format!("{ran}, {}", words.ran_ok),
                    Some(false) => format!("{ran}, {}", words.ran_failed),
                    None => ran,
                }
            }
            Step::Tool { tool, what } if what.is_empty() => tool.clone(),
            Step::Tool { tool, what } => fill(words.used, &[("tool", tool), ("what", &cut_chars(what, 300))]),
            Step::Says { text, how } => format!("{}{}", cut_chars(text, 500), self.mark(*how)),
            Step::Retry(why) => fill(words.retried, &[("why", &cut_chars(why, 300))]),
            Step::Denied { tool, why } => fill(words.denied, &[("tool", tool), ("why", &cut_chars(why, 300))]),
            Step::Ended { outcome, text } => {
                let ended = fill(words.run_ended, &[("outcome", outcome)]);
                match text {
                    Some(text) => format!("{ended}. {}", cut_chars(text, 300)),
                    None => ended,
                }
            }
        }
    }

    /// The counts the oldest `folded` steps fold into: «чтений файлов 37, правок 12 (файлов 9)».
    fn counts(&self, folded: &[Step]) -> String {
        let words = self.words();
        let (mut reads, mut edits, mut commands, mut searches, mut says, mut others) = (0, 0, 0, 0, 0, 0);
        let mut edited: Vec<&str> = Vec::new();
        for step in folded {
            match step {
                Step::Read(_) => reads += 1,
                Step::Edit(path) => {
                    edits += 1;
                    if !edited.contains(&path.as_str()) {
                        edited.push(path);
                    }
                }
                Step::Command { .. } => commands += 1,
                Step::Search(_) => searches += 1,
                Step::Says { .. } => says += 1,
                _ => others += 1,
            }
        }
        let n = |count: usize| count.to_string();
        let mut counts = Vec::new();
        if reads > 0 {
            counts.push(fill(words.reads, &[("n", &n(reads))]));
        }
        if edits > 0 {
            counts.push(fill(words.edits, &[("n", &n(edits)), ("files", &n(edited.len()))]));
        }
        if commands > 0 {
            counts.push(fill(words.commands, &[("n", &n(commands))]));
        }
        if searches > 0 {
            counts.push(fill(words.searches, &[("n", &n(searches))]));
        }
        if says > 0 {
            counts.push(fill(words.says, &[("n", &n(says))]));
        }
        if others > 0 {
            counts.push(fill(words.others, &[("n", &n(others))]));
        }
        counts.join(", ")
    }

    /// The parts, in their order, with the oldest `folded` steps as counts.
    fn render(&self, folded: usize, cuts: Cuts) -> String {
        let words = self.words();
        let mut parts: Vec<String> = vec![self.marker.clone()];
        parts.push(format!("{}\n{}", words.task, cut_chars(self.task.trim(), cuts.task)));
        if !self.added.is_empty() {
            let added: Vec<String> = self
                .added
                .iter()
                .map(|(at, text)| format!("- {}: {}", when(*at), cut_chars(text.trim(), cuts.added)))
                .collect();
            parts.push(format!("{}\n{}", words.added, added.join("\n")));
        }
        let mut done = vec![words.done.to_string()];
        if self.files.is_empty() {
            done.push(words.no_files.to_string());
        } else {
            let mut files: Vec<String> = self.files.iter().take(cuts.files).cloned().collect();
            if self.files.len() > cuts.files {
                files.push(format!("… +{}", self.files.len() - cuts.files));
            }
            done.push(fill(words.files, &[("n", &self.files.len().to_string()), ("files", &files.join(", "))]));
        }
        if !self.recorded {
            done.push(words.no_steps.to_string());
        }
        let folded = folded.min(self.steps.len());
        if folded > 0 {
            done.push(fill(words.folded, &[("counts", &self.counts(&self.steps[..folded]))]));
        }
        // The same line again and again is one line with how many times.
        let mut lines: Vec<(String, usize)> = Vec::new();
        for step in &self.steps[folded..] {
            let line = self.step_line(step);
            match lines.last_mut() {
                Some((last, times)) if *last == line => *times += 1,
                _ => lines.push((line, 1)),
            }
        }
        done.extend(lines.into_iter().map(|(line, times)| match times {
            1 => format!("- {line}"),
            times => format!("- {line} (×{times})"),
        }));
        if let Some((last, how)) = &self.last {
            done.push(format!("{}{}\n{}", words.last, self.mark(*how), cut_chars(last.trim(), cuts.last)));
        }
        parts.push(done.join("\n"));
        let mut open = Vec::new();
        if let Some((question, how)) = &self.question {
            open.push(format!("- {}{}", fill(words.question, &[("text", &cut_chars(question, 500))]), self.mark(*how)));
        }
        if let Some(step) = self.steps.last() {
            open.push(format!("- {}", fill(words.step, &[("text", &self.step_line(step))])));
        }
        if let Some(why) = &self.why {
            open.push(format!("- {}", fill(words.why, &[("why", why)])));
        }
        if !open.is_empty() {
            parts.push(format!("{}\n{}", words.open, open.join("\n")));
        }
        if let Some(lessons) = self.lessons.as_deref().map(str::trim).filter(|lessons| !lessons.is_empty()) {
            parts.push(lessons.to_string());
        }
        parts.push(words.go_on.to_string());
        parts.join("\n\n")
    }
}

/// A time as the brief tells it: «07.12 14:05».
fn when(at: u64) -> String {
    super::chat::at_home(at).map(|at| at.format("%d.%m %H:%M").to_string()).unwrap_or_default()
}

/// At most `max` characters, «…» after a cut.
fn cut_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

/// At most `max` bytes, cut at a character's border.
fn cut_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

/// The language a work's brief, note and lessons are written in: the one it was asked in (`Origin.language`), else
/// its task's as a phrase's is told (`locale::of_phrase`: the letters, else the household's).
fn task_language(work: &Work, task: &str) -> &'static str {
    let code = work
        .origin
        .language
        .as_deref()
        .and_then(crate::locale::normalize)
        .unwrap_or_else(|| crate::locale::of_phrase(None, None, task));
    crate::locale::packs::intern(&code)
}

/// What a new work carries from the work it continues: the brief, the course, the work left. The brief gets the
/// folder's lessons once the new work is there (`text`).
pub struct Carry {
    pub brief: Brief,
    pub course: Option<String>,
    pub from: String,
    bytes: OnceLock<usize>,
}

impl Carry {
    pub fn new(brief: Brief, course: Option<String>, from: String) -> Carry {
        Carry { brief, course, from, bytes: OnceLock::new() }
    }

    /// The brief's text for the new work `work` in `folder`, with the folder's approved lessons (a `lesson.used` event
    /// for this work).
    pub fn text(&self, layer: &TalkLayer, work: &Work, folder: &str) -> String {
        let mut brief = self.brief.clone();
        // Lessons are a folder's; a work with none (`""`) has none.
        brief.lessons = (!folder.is_empty()).then(|| layer.lessons_for(work, folder, brief.lang, "brief")).flatten();
        let text = brief.text();
        let _ = self.bytes.set(text.len());
        text
    }

    /// How long the text given was, in bytes.
    pub fn bytes(&self) -> usize {
        self.bytes.get().copied().unwrap_or(0)
    }
}

/// A name said is an agent's: its id or title, or all the words said are words of its title («claude» — «Claude
/// Code»).
fn agent_named(agents: &[(String, String)], said: &str) -> Option<String> {
    let plain = |text: &str| -> Vec<String> {
        text.to_lowercase()
            .replace('ё', "е")
            .split(|c: char| !crate::locale::word_char(c))
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect()
    };
    let wanted = plain(said);
    if wanted.is_empty() {
        return None;
    }
    agents.iter().find_map(|(id, title)| {
        let (id_words, title_words) = (plain(id), plain(title));
        let fits = wanted == id_words
            || wanted == title_words
            || wanted.iter().all(|word| word.chars().count() > 2 && title_words.contains(word));
        fits.then(|| id.clone())
    })
}

/// Whether two takers are one: our runner with no agent named is ours whatever its agent.
fn same_taker(own: &Taker, taker: &Taker) -> bool {
    match (own, taker) {
        (Taker::System(own), Taker::System(taker)) => own == taker,
        (Taker::Ours(_), Taker::Ours(None)) => true,
        (Taker::Ours(own), Taker::Ours(Some(agent))) => own.as_deref().is_none_or(|own| own == agent),
        _ => false,
    }
}

impl TalkLayer {
    /// A taker said by its name, title or id: a work system that takes a brief, one of our runner's agents, or our
    /// runner itself. Claude Code run by hand cannot begin a work: «клод» is our runner's agent of its title. None: no
    /// such taker.
    pub(super) fn taker_named(&self, said: &str) -> Option<Taker> {
        let said = said.trim();
        if said.is_empty() {
            return None;
        }
        let systems = self.systems();
        if let Some(id) = systems.as_ref().and_then(|systems| systems.named(said)) {
            // One that takes a brief in a folder, or one of «Кто берёт задачи», who takes a work with none.
            if systems.as_ref().is_some_and(|systems| systems.takes_brief(&id) || systems.listed(&id)) {
                return Some(Taker::System(id));
            }
        }
        let agents = self.our_agents();
        if let Some(agent) = agent_named(&agents, said) {
            return Some(Taker::Ours(Some(agent)));
        }
        let lowered = said.to_lowercase();
        if let Some(systems) = &systems {
            if let Some(ours) = systems.registry().get(DUOWAVE) {
                let about = ours.about();
                let names = std::iter::once(&about.id).chain(std::iter::once(&about.title)).chain(about.names.iter());
                if names.map(|name| name.to_lowercase()).any(|name| name == lowered) {
                    return Some(Taker::Ours(None));
                }
            }
            // One turned off in «Программы с ИИ» takes nothing.
            if let Some(id) = systems.said_in(said).filter(|id| systems.given(id)) {
                if systems.takes_brief(&id) {
                    return Some(Taker::System(id));
                }
                // A system that cannot begin works (Claude Code by hand) by its title: our runner's agent of it.
                if let Some(agent) = agent_named(&agents, &systems.title_of(&id)) {
                    return Some(Taker::Ours(Some(agent)));
                }
            }
        }
        (lowered == DUOWAVE).then_some(Taker::Ours(None))
    }

    /// Our runner's agents, by id and title; none without a helper that gives works.
    fn our_agents(&self) -> Vec<(String, String)> {
        self.folders()
            .and_then(|executor| executor.giving().or_else(|| executor.port()))
            .map(|port| port.agents())
            .unwrap_or_default()
    }

    /// Who leads a work now.
    fn own_taker(&self, work: &Work) -> Taker {
        match work.kind.as_str() {
            FOLDER => {
                let port = self.folders().and_then(|executor| executor.port());
                let agent = work.target.as_deref().and_then(|target| port?.told(target)).map(|told| told.agent);
                Taker::Ours(agent.filter(|agent| !agent.is_empty()))
            }
            _ => Taker::System(
                work.system
                    .clone()
                    .or_else(|| work.target.as_deref().and_then(system_of).map(str::to_string))
                    .unwrap_or_default(),
            ),
        }
    }

    /// A taker's title as said: a system's, an agent's, ours.
    fn taker_title(&self, taker: &Taker) -> String {
        let systems = self.systems();
        match taker {
            Taker::System(id) => systems.map(|systems| systems.title_of(id)).unwrap_or_else(|| id.clone()),
            Taker::Ours(Some(agent)) => self
                .our_agents()
                .into_iter()
                .find(|(id, _)| id == agent)
                .map(|(_, title)| title)
                .unwrap_or_else(|| agent.clone()),
            Taker::Ours(None) => systems
                .and_then(|systems| systems.registry().get(DUOWAVE))
                .map(|ours| ours.about().title)
                .unwrap_or_else(|| "DuoWave".to_string()),
        }
    }

    /// A taker's id in the log: a system's id, `duowave` for our runner.
    fn taker_id(taker: &Taker) -> String {
        match taker {
            Taker::System(id) => id.clone(),
            Taker::Ours(_) => DUOWAVE.to_string(),
        }
    }

    /// The work folder a work is in: as the executors know it, else as its start in the event log says (a system's
    /// work after a restart).
    pub(super) fn work_folder(&self, work: &Work) -> Option<String> {
        if let Some(folder) = self.folder_of_work(work) {
            return Some(folder);
        }
        let db = self.works.db()?;
        let filter = Filter {
            work: Some(work.id.clone()),
            kinds: vec![kinds::WORK_START.to_string()],
            limit: 1,
            ..Filter::default()
        };
        course::read(db, &filter).ok()?.into_iter().find_map(|stored| stored.event.folder)
    }

    /// A work folder's name as said.
    fn folder_name_of(&self, folder: &str) -> String {
        let port = self.folders().and_then(|executor| executor.giving().or_else(|| executor.port()));
        if let Some(name) = port.and_then(|port| port.folder_name(folder)) {
            return name;
        }
        let remote = self.systems().map(|systems| systems.remote_folders()).unwrap_or_default();
        remote
            .into_iter()
            .find(|kept| kept.folder == folder)
            .map(|kept| kept.name)
            .unwrap_or_else(|| folder.to_string())
    }

    /// Who a work can be handed to now: the systems that take a brief and our runner's agents, for a work in a folder;
    /// its own system too once it ended (it goes on). A work with no folder goes on only with its own system.
    pub fn takers_of(&self, work: &Work) -> Vec<TakerItem> {
        let mut takers: Vec<TakerItem> = Vec::new();
        if !matches!(work.kind.as_str(), FOLDER | SYSTEM) {
            return takers;
        }
        let own = self.own_taker(work);
        let ended = !work.going() && !work.state.queued();
        let resumes = ended && self.executor(&work.executor).is_some_and(|executor| executor.resumes(work));
        let in_folder = self.work_folder(work).is_some();
        let systems = self.systems();
        if let (Taker::System(id), true) = (&own, resumes) {
            takers.push(TakerItem { id: id.clone(), title: self.taker_title(&own) });
        }
        if !in_folder {
            // A work with no folder goes to an agent that works anywhere: «Кто берёт задачи», ready now (the hand
            // check of 11.12, finding 28: the board offered the hub's agent, and the hand-over did not know it).
            let listed = systems.as_ref().map(|systems| systems.listed_agents()).unwrap_or_default();
            for agent in listed.into_iter().filter(|agent| agent.ready) {
                let own_one = own == Taker::System(agent.id.clone());
                if (own_one && !ended) || takers.iter().any(|taker| taker.id == agent.id) {
                    continue;
                }
                takers.push(TakerItem { id: agent.id, title: agent.title });
            }
            return takers;
        }
        for (id, title) in systems.as_ref().map(|systems| systems.takers()).unwrap_or_default() {
            let own_one = own == Taker::System(id.clone());
            if (own_one && !ended) || takers.iter().any(|taker| taker.id == id) {
                continue;
            }
            takers.push(TakerItem { id, title });
        }
        for (id, title) in self.our_agents() {
            let own_one = same_taker(&own, &Taker::Ours(Some(id.clone())));
            if own_one && !ended {
                continue;
            }
            takers.push(TakerItem { id, title });
        }
        takers
    }

    /// What a failed or unfinished end offers: the first other system that takes a brief; for a system's work, our
    /// runner after them. None: the work is in no folder, or nobody can take it.
    pub(super) fn offer_of(&self, work: &Work) -> Option<Offer> {
        self.work_folder(work)?;
        let own = self.own_taker(work);
        let systems = self.systems();
        let other = systems
            .as_ref()
            .map(|systems| systems.takers())
            .unwrap_or_default()
            .into_iter()
            .find(|(id, _)| own != Taker::System(id.clone()));
        if let Some((id, title)) = other {
            return Some(Offer { kind: "hand".into(), id, title });
        }
        let ours = self.folders().and_then(|executor| executor.giving()).is_some();
        (ours && matches!(own, Taker::System(_))).then(|| Offer {
            kind: "hand".into(),
            id: DUOWAVE.into(),
            title: self.taker_title(&Taker::Ours(None)),
        })
    }

    /// The folder's approved lessons for a work's task or brief (docs/plans/course-and-lessons.md, section 4): a
    /// `lesson.used` event for it. None: no lessons, or no database.
    pub(super) fn lessons_for(&self, work: &Work, folder: &str, lang: &str, place: &str) -> Option<String> {
        let db = self.works.db()?;
        let course = work.course.clone().unwrap_or_else(|| course::NONE.to_string());
        block_for(db, folder, lang, Used { course: &course, work: Some(&work.id), place })
    }

    /// A new work's task with the folder's lessons before it, when it has some.
    pub(super) fn with_lessons(&self, work: &Work, folder: &str, task: &str) -> String {
        match self.lessons_for(work, folder, task_language(work, task), "task") {
            Some(lessons) => format!("{}\n\n{task}", lessons.trim_end()),
            None => task.to_string(),
        }
    }

    /// The works a brief tells of: the work and those it continues, the oldest first. A new version of a work begun by
    /// words after its end continues the newest record of the same thing before it.
    fn chain_of(&self, work: &Work) -> Vec<Work> {
        let order = |work: &Work| (work.started_at, work.id.parse::<u64>().unwrap_or(0));
        let mut chain = vec![work.clone()];
        while chain.len() < CHAIN {
            let Some(last) = chain.last() else { break };
            let before = match &last.from_work {
                Some(from) => self.works.get(from),
                None if last.again => last.target.as_deref().and_then(|target| {
                    self.works
                        .all(None, None)
                        .into_iter()
                        .filter(|known| known.executor == last.executor && known.target.as_deref() == Some(target))
                        .filter(|known| known.id != last.id && order(known) < order(last))
                        .max_by_key(order)
                }),
                None => None,
            };
            match before {
                Some(before) if !chain.iter().any(|known| known.id == before.id) => chain.push(before),
                _ => break,
            }
        }
        chain.reverse();
        chain
    }

    /// Why a work stopped, in the brief's words.
    fn why_of(&self, work: &Work, words: &HandoffWords, error: Option<&str>, limited: bool) -> String {
        let question = work.question.as_ref().and_then(|question| question.kind);
        let why = || error.map(str::to_string).or_else(|| work.result.as_ref().map(|result| result.line.clone()));
        match work.state {
            _ if work.going() && question == Some(Kind::Wait) => words.why_limit.to_string(),
            _ if work.going() && question == Some(Kind::Account) => words.why_limit.to_string(),
            _ if work.going() && question == Some(Kind::Budget) => words.why_budget.to_string(),
            _ if work.going() && limited => words.why_limit.to_string(),
            _ if work.going() || work.state.queued() => words.why_handed.to_string(),
            WorkState::Failed => fill(words.why_failed, &[("why", &cut_chars(&why().unwrap_or_default(), 300))]),
            WorkState::Unfinished => {
                fill(words.why_unfinished, &[("why", &cut_chars(&why().unwrap_or_default(), 300))])
            }
            WorkState::Stopped => words.why_person.to_string(),
            WorkState::Interrupted => words.why_cut.to_string(),
            _ => words.why_ended.to_string(),
        }
    }

    /// The brief of a work for whoever takes it next, without the folder's lessons (they come with the new work).
    pub(super) async fn brief_of(&self, work: &Work, folder: &str) -> Brief {
        let chain = self.chain_of(work);
        let root = chain.first().unwrap_or(work);
        let task = brief_of_person(&root.brief).trim().to_string();
        let lang = task_language(root, &task);
        let words = &pack::of(lang).work.handoff;
        // The note a native resume begins with, in any language the home holds: not the person's words (the words
        // added it carries are the earlier work's notes, taken below).
        let prompts: Vec<&str> = pack::held().iter().map(|pack| pack.work.folder.resume_prompt).collect();
        let resumed = |brief: &str| prompts.iter().any(|prompt| brief.starts_with(prompt));
        // The words added: the notes of every work of the chain, and the words a work was begun again with after its
        // end (a handoff's own note is DuoWave's, not the person's).
        let mut added: Vec<(u64, String)> = Vec::new();
        for (at, one) in chain.iter().enumerate() {
            let words_again = brief_of_person(&one.brief).trim();
            if at > 0 && one.again && one.from_work.is_none() && !resumed(words_again) {
                added.push((one.started_at, one.origin.told(words_again)));
            }
            added.extend(one.notes.iter().map(|note| (note.at, note.told())));
        }
        added.retain(|(_, text)| !text.trim().is_empty());
        added.sort_by_key(|(at, _)| *at);
        // The events of every work of the chain, in their order.
        let mut events: Vec<Event> = Vec::new();
        if let Some(db) = self.works.db() {
            for one in &chain {
                let filter = Filter { work: Some(one.id.clone()), limit: EVENTS, newest: true, ..Filter::default() };
                events.extend(course::read(db, &filter).unwrap_or_default().into_iter().map(|stored| stored.event));
            }
        }
        events.sort_by_key(|event| event.at);
        let recorded = events.iter().any(|event| kinds::is_step(&event.kind));
        let steps: Vec<Step> = events
            .iter()
            .filter(|event| event.kind != kinds::WORK_END || event.work.as_deref() != Some(&work.id))
            .filter_map(step_of)
            .collect();
        let limited = events
            .iter()
            .rev()
            .find(|event| kinds::is_step(&event.kind))
            .is_some_and(|event| event.kind == kinds::STEP_LIMIT);
        // The last question: the work's own, or the last a system or a run asked.
        let asked = work
            .question
            .as_ref()
            .filter(|question| matches!(question.kind, Some(Kind::Permission | Kind::Question)))
            .map(|question| (question.text.clone(), How::Told))
            .or_else(|| {
                events
                    .iter()
                    .rev()
                    .find(|event| {
                        event.kind == kinds::STEP_ASKS
                            || (event.kind == kinds::WORK_QUESTION && event.field("kind") == Some("permission"))
                    })
                    .and_then(|event| event.text.clone().map(|text| (text, event.how)))
            });
        // The files changed: each work of the chain, in its copy or its folder.
        let port = self.folders().and_then(|executor| executor.port());
        let places: Vec<String> = chain
            .iter()
            .filter_map(|one| match one.kind.as_str() {
                FOLDER => one.target.clone(),
                _ => (!folder.is_empty()).then(|| folder.to_string()),
            })
            .fold(Vec::new(), |mut places, place| {
                if !places.contains(&place) {
                    places.push(place);
                }
                places
            });
        let files = match port {
            Some(port) => tokio::task::spawn_blocking(move || {
                let mut files: Vec<String> = Vec::new();
                for place in places {
                    for file in port.changed_files(&place) {
                        if !files.contains(&file) {
                            files.push(file);
                        }
                    }
                }
                files
            })
            .await
            .unwrap_or_default(),
            None => Vec::new(),
        };
        // The last result: the agent's last message as it told it, else what the hub made of its end.
        let told = self.executor(&work.executor).and_then(|executor| executor.told(work)).unwrap_or_default();
        let last = match work.kind.as_str() {
            FOLDER => told
                .more
                .clone()
                .map(|more| (more, How::Told))
                .or(told.summary.clone().map(|summary| (summary, How::Seen))),
            _ => told.summary.clone().or(told.more.clone()).map(|said| (said, How::Told)),
        }
        .or_else(|| work.result.as_ref().and_then(|result| result.summary.clone()).map(|summary| (summary, How::Seen)))
        .filter(|(last, _)| !last.trim().is_empty());
        let own = self.own_taker(work);
        let marker = format!(
            "[duowave-handoff work={} from={} course={}]",
            work.id,
            Self::taker_id(&own),
            work.course.clone().unwrap_or_else(|| course::NONE.to_string())
        );
        Brief {
            lang,
            marker,
            task: root.origin.told(&task),
            added,
            files,
            steps,
            recorded,
            last,
            question: asked,
            why: Some(self.why_of(work, words, told.error.as_deref(), limited)),
            lessons: None,
        }
    }

    /// Whether this origin may hand the work over: as far as it reaches the work — a work in a folder, or a task with
    /// no folder (`agent_refused`). The words of the refusal; None — it may.
    pub(super) fn hand_refused(&self, origin: &Origin, work: &Work) -> Option<String> {
        let pack = pack::of(self.lang_of_origin(origin));
        let (reach, admin_only) = match self.work_folder(work) {
            Some(_) => (AgentReach::Folder, pack.work.folder.only_admin),
            None => (AgentReach::NoFolder, pack.work.system.agent_admin_only),
        };
        self.agent_refused(origin, reach, admin_only)
    }

    /// «Передай bb» to a work's question: the work goes to that system, as a native resume or with a brief.
    pub(super) async fn hand_over(&self, origin: Origin, id: &str, to: &str) -> Result<String, Refusal> {
        self.hand(origin, id, Some(to), false).await
    }

    /// A work goes to `to` (a taker's id or name; none — its own system goes on). The same system that can go on in its
    /// session goes on there; else a new work with the brief. A system in the cloud asks first when the folder was
    /// only ever worked on at home, unless `cloud` says the person agreed. Only the home's admin hands a work over.
    /// The words said.
    pub async fn hand(&self, origin: Origin, id: &str, to: Option<&str>, cloud: bool) -> Result<String, Refusal> {
        let work = self.works.get(id).ok_or(Refusal::NoThing)?;
        let pack = pack::of(self.lang_of_origin(&origin));
        let words = &pack.work.handoff;
        if !matches!(work.kind.as_str(), FOLDER | SYSTEM) {
            return Err(Refusal::Said(words.nothing.to_string()));
        }
        let folder = self.work_folder(&work);
        if let Some(refused) = self.hand_refused(&origin, &work) {
            return Err(Refusal::Said(refused));
        }
        let own = self.own_taker(&work);
        // Named by its title, never a bare id (finding 28).
        let none = |to: &str| {
            let name = self.systems().map(|systems| systems.title_of(to)).unwrap_or_else(|| to.to_string());
            Refusal::Said(fill(pack.work.folder.no_system, &[("name", &name)]))
        };
        if let Some(off) = to.and_then(|to| self.systems()?.off_named(to)) {
            return Err(self.off_told(&origin, &off));
        }
        let taker = match to {
            Some(to) => self.taker_named(to).ok_or_else(|| none(to))?,
            None => own.clone(),
        };
        let title = self.taker_title(&taker);
        if same_taker(&own, &taker) {
            if work.going() || work.state.queued() {
                return Err(Refusal::Said(fill(words.same, &[("system", &title)])));
            }
            if let Some(said) = self.resume(origin.clone(), &work, &taker, &title).await? {
                return Ok(said);
            }
        }
        let Some(folder) = folder else {
            return match &taker {
                Taker::System(system) if self.systems().is_some_and(|systems| systems.listed(system)) => {
                    self.hand_anywhere(origin, &work, system, &taker, &title).await
                }
                _ => Err(Refusal::Said(fill(words.no_folder, &[("system", &self.taker_title(&own))]))),
            };
        };
        match &taker {
            Taker::System(system) => {
                let systems = self.systems().ok_or_else(|| none(system))?;
                if !systems.takes_brief(system) {
                    return Err(none(&title));
                }
                if systems.in_cloud(system) && !cloud && self.only_home(&folder) {
                    let question = fill(words.cloud_q, &[("system", &title)]);
                    let pending =
                        Pending { text: system.clone(), question: Some(question.clone()), ..Pending::default() };
                    self.asked.ask_from(&origin, &work.id, Kind::Cloud, pending);
                    return Ok(question);
                }
            }
            Taker::Ours(_) => {
                if self.folders().and_then(|executor| executor.giving()).is_none() {
                    return Err(Refusal::Said(pack.work.folder.no_computer.to_string()));
                }
            }
        }
        let brief = self.brief_of(&work, &folder).await;
        let task = brief.task().to_string();
        let carry = Carry::new(brief, work.course.clone(), work.id.clone());
        // The left work stops first: one work in folders goes at a time, the new one waits for it in the queue. One its
        // system does not let go of is not handed over: two would change the same files.
        if work.going() {
            let label = format!("{}{}", pack.work.label, work.id);
            self.act(&origin, "stop", Some(&label)).await?;
        }
        let folder_name = self.folder_name_of(&folder);
        // The same task: a name somebody gave it goes on with it.
        let name = (!super::folder::titled_by_words(&work)).then(|| work.title.clone());
        let next = match &taker {
            Taker::System(system) => {
                let task = super::folder::NamedTask { words: &task, title: name.as_deref() };
                self.begin_in_system(origin.clone(), system, &folder, &folder_name, task, Some(&carry))?.1
            }
            Taker::Ours(agent) => {
                let (folder, agent) = (folder.clone(), agent.clone());
                let ask = FolderAsk { folder, task, title: name, agent, model: None, set: None, way: None };
                self.start_folder_with(origin.clone(), ask, Some(&carry))?.1
            }
        };
        self.handed_on(&origin, &work, &next, &taker, &title, "brief", carry.bytes(), Some(&folder));
        Ok(fill(pack.work.folder.handed, &[("system", &title), ("title", &work.title)]))
    }

    /// A work with no folder goes to another agent that works anywhere (one of «Кто берёт задачи»): a new work of it
    /// with the brief, on the same course and in the same conversation; the left work stops first.
    async fn hand_anywhere(
        &self,
        origin: Origin,
        work: &Work,
        system: &str,
        taker: &Taker,
        title: &str,
    ) -> Result<String, Refusal> {
        let pack = pack::of(self.lang_of_origin(&origin));
        let brief = self.brief_of(work, "").await;
        let task = brief.task().to_string();
        let carry = Carry::new(brief, work.course.clone(), work.id.clone());
        if work.going() {
            let label = format!("{}{}", pack.work.label, work.id);
            self.act(&origin, "stop", Some(&label)).await?;
        }
        // It stays where the left one was: a project's work is the project's.
        let into = Origin { thread: work.origin.thread.clone().or(origin.thread.clone()), ..origin.clone() };
        let asked = super::works::Asked { continues: None, ..work.asked.clone() };
        let begin =
            super::systems::Begin { title: Some(&work.title), asked, carry: Some(&carry), ..Default::default() };
        let next = self.begin_anywhere(into, system, &task, begin)?;
        self.handed_on(&origin, work, &next, taker, title, "brief", carry.bytes(), None);
        Ok(fill(pack.work.folder.handed, &[("system", title), ("title", &work.title)]))
    }

    /// The same system goes on in its own session (native resume): a new record of the same work, with a short note
    /// of what happened since. None: it cannot go on there.
    async fn resume(&self, origin: Origin, work: &Work, taker: &Taker, title: &str) -> Result<Option<String>, Refusal> {
        let Some(executor) = self.executor(&work.executor) else { return Ok(None) };
        if !executor.resumes(work) {
            return Ok(None);
        }
        let note = self.resume_note(work);
        let next = match work.kind.as_str() {
            FOLDER => self.resume_folder(origin.clone(), work, &note).await?,
            _ => match self.follow_up_linked(work, &note, None, origin.clone(), true) {
                Some(followed) => followed?.1,
                None => return Ok(None),
            },
        };
        let folder = self.work_folder(work);
        self.handed_on(&origin, work, &next, taker, title, "resume", note.len(), folder.as_deref());
        let lang = self.lang_of_origin(&origin);
        // Another work goes in the folders, or another run of its task: it goes on after that one.
        if next.state.queued() {
            return Ok(Some(self.said_waiting(&next, None, lang)));
        }
        let words = &pack::of(lang).work.handoff;
        Ok(Some(fill(words.resumed, &[("system", title), ("title", &work.title)])))
    }

    /// A work in a folder goes on in its agent's session: a new record of it, `again`, tied to this one.
    async fn resume_folder(&self, origin: Origin, work: &Work, note: &str) -> Result<Work, Refusal> {
        let executor = self.executor(FOLDER_EXECUTOR).ok_or_else(|| Refusal::Failed("its executor is gone".into()))?;
        let target = work.target.clone().ok_or_else(|| Refusal::Failed("there is no thing yet".into()))?;
        let opened = executor.open(&target, false).await.map_err(|closed| match closed {
            Closed::BuiltIn(title) => Refusal::BuiltIn(title),
            Closed::Failed(why) => Refusal::Failed(why),
        })?;
        let busy = self.works.may_start_kind(FOLDER, &origin, true, now_ms()).is_err();
        let next = self.works.create(NewWork {
            kind: FOLDER,
            face: None,
            executor: FOLDER_EXECUTOR.into(),
            target: Some(opened.target.clone()),
            title: if opened.title.is_empty() { work.title.clone() } else { opened.title },
            brief: note.to_string(),
            origin,
            again: true,
        });
        let next = self.works.link(&next.id, work.course.clone(), Some(work.id.clone()), true).unwrap_or(next);
        self.supersede(&next);
        if busy {
            self.enqueue(&next, None);
            return Ok(self.works.get(&next.id).unwrap_or(next));
        }
        self.launch(next)
    }

    /// What a native resume tells the system: go on, that the task's tools work again (its agent's calls were refused
    /// while it stood, fix 16 of docs/plans/continuous-talk-b9-fixes.md), the time passed, the words added that it has
    /// not read.
    pub(super) fn resume_note(&self, work: &Work) -> String {
        let pack = pack::of(task_language(work, brief_of_person(&work.brief)));
        let words = &pack.work.handoff;
        let mut note = vec![pack.work.folder.resume_prompt.to_string(), words.resume_tools.to_string()];
        let ago = now_ms().saturating_sub(work.ended_at.unwrap_or(work.updated_at));
        if ago >= 60_000 {
            note.push(fill(words.resume_since, &[("ago", &pack.work.say.duration(ago))]));
        }
        for added in work.notes.iter().filter(|added| added.read_at.is_none()) {
            note.push(fill(words.resume_added, &[("text", added.told().trim())]));
        }
        note.join(" ")
    }

    /// Whether a folder was only ever worked on at home: no work of a system in the cloud was in it.
    fn only_home(&self, folder: &str) -> bool {
        let Some(systems) = self.systems() else { return true };
        let cloud = |system: &str| systems.in_cloud(system);
        let known = self
            .works
            .all(None, None)
            .into_iter()
            .filter(|work| work.system.as_deref().is_some_and(cloud))
            .any(|work| self.work_folder(&work).as_deref() == Some(folder));
        if known {
            return false;
        }
        let Some(db) = self.works.db() else { return true };
        let filter = Filter {
            folder: Some(folder.to_string()),
            kinds: vec![kinds::WORK_START.to_string()],
            limit: 2000,
            newest: true,
            ..Filter::default()
        };
        !course::read(db, &filter)
            .unwrap_or_default()
            .iter()
            .any(|stored| stored.event.system.as_deref().is_some_and(cloud))
    }

    /// After a handoff: the left work's record says where it went (a brief; a resume is the same work going on), and
    /// the handoff is an event of its course.
    #[allow(clippy::too_many_arguments)]
    fn handed_on(
        &self,
        origin: &Origin,
        left: &Work,
        next: &Work,
        taker: &Taker,
        title: &str,
        way: &str,
        bytes: usize,
        folder: Option<&str>,
    ) {
        let words = &pack::of(self.lang_of_work(left)).work.handoff;
        let line = fill(words.left, &[("system", title), ("id", &next.id)]);
        if way == "brief" {
            let changed = self.works.update(&left.id, |work| {
                // An offer it asked («Передать bb?») is answered: the line keeps what came before it.
                let asked = work.question.take().is_some_and(|question| question.kind == Some(Kind::Hand));
                let result = work.result.get_or_insert_with(WorkResult::default);
                let mut before = result.line.trim_end().to_string();
                if asked {
                    if let Some((head, _)) = before.rsplit_once(". ") {
                        before = format!("{head}.");
                    }
                }
                result.line = if before.is_empty() { line.clone() } else { format!("{before} {line}") };
            });
            if let Some(changed) = changed {
                self.told(&changed, "handed");
            }
        }
        let Some(db) = self.works.db() else { return };
        let who = origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.to_string());
        let course = left.course.clone().unwrap_or_else(|| course::NONE.to_string());
        let mut data = json!({ "to_work": next.id, "to_system": Self::taker_id(taker), "way": way, "bytes": bytes });
        if let Taker::Ours(Some(agent)) = taker {
            data["agent"] = json!(agent);
        }
        let mut event = Event::new(course, kinds::HANDOFF, who, How::Seen).work(left.id.clone()).text(line).data(data);
        if let Some(system) = left.system.clone().or_else(|| (left.kind == FOLDER).then(|| DUOWAVE.to_string())) {
            event = event.system(system);
        }
        if let Some(folder) = folder {
            event = event.folder(folder.to_string());
        }
        db.course().write(event);
        tracing::info!(target: "talk", "work {}: handed to {} as work {} ({way}, {bytes} bytes)", left.id, Self::taker_id(taker), next.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(kind: &str, data: Value) -> Event {
        Event::new(course::new_course(), kind, course::system("duowave"), How::Seen).data(data)
    }

    fn brief(steps: Vec<Step>) -> Brief {
        Brief {
            lang: "ru",
            marker: "[duowave-handoff work=7 from=duowave course=c-0123456789ab]".into(),
            task: "сделай тёмную тему".into(),
            added: vec![(1_765_000_000_000, "и кнопку переключения".into())],
            files: vec!["src/theme.ts".into(), "src/toggle.tsx".into()],
            steps,
            recorded: true,
            last: Some(("Тёмная тема готова наполовину.".into(), How::Told)),
            question: Some(("Можно удалить старые стили?".into(), How::Told)),
            why: Some("кончился лимит".into()),
            lessons: Some("Что известно об этой папке:\n- тесты запускаются через make check".into()),
        }
    }

    /// The brief's parts in their order: the marker, the task and the words added, what is done (the files, the
    /// steps, the last result marked as the system's own words), what is open, the lessons, what to do.
    #[test]
    fn a_brief_has_its_parts_in_order_and_marks_what_the_hub_did_not_see() {
        let steps = vec![
            Step::Read("src/theme.ts".into()),
            Step::Edit("src/theme.ts".into()),
            Step::Edit("src/theme.ts".into()),
            Step::Command { command: "npm test".into(), ok: Some(false) },
            Step::Retry("rate limit".into()),
            Step::Says {
                text: "Кажется, стили лежат в двух местах.".into(), how: How::Guessed
            },
        ];
        let text = brief(steps).text();
        let order = [
            "[duowave-handoff work=7 from=duowave course=c-0123456789ab]",
            "Задача, как её дал человек:\nсделай тёмную тему",
            "Что человек добавил по ходу:\n- ",
            ": и кнопку переключения",
            "Что уже сделано:\nИзменённые файлы (2): src/theme.ts, src/toggle.tsx",
            "- Чтение: src/theme.ts",
            "- Правка: src/theme.ts (×2)",
            "- Команда: npm test, с ошибкой",
            "- Повтор после ошибки: rate limit",
            "- Кажется, стили лежат в двух местах. (догадка)",
            "Последний результат: (со слов системы)\nТёмная тема готова наполовину.",
            "Что осталось:\n- Последний вопрос: Можно удалить старые стили? (со слов системы)",
            "- Почему остановилась: кончился лимит",
            "Что известно об этой папке:\n- тесты запускаются через make check",
            "Продолжи задачу. Не переделывай то, что уже сделано. Сначала проверь состояние файлов.",
        ];
        let mut from = 0;
        for part in order {
            let at = text[from..].find(part).unwrap_or_else(|| panic!("«{part}» after {from} in:\n{text}"));
            from += at + part.len();
        }
        assert!(text.ends_with("Сначала проверь состояние файлов."));
        let mut bare = brief(Vec::new());
        bare.recorded = false;
        bare.files.clear();
        let text = bare.text();
        assert!(
            text.contains("Изменённых файлов не видно.") && text.contains("Шаги этой работы не записаны."),
            "{text}"
        );
        let mut english = brief(Vec::new());
        english.lang = "en";
        assert!(english
            .text()
            .ends_with("Continue the task. Do not redo what is done. Check the state of the files first."));
    }

    /// At most 16 KB: the oldest steps fold into counts, as few as it takes, and the newest stay as they were; a task
    /// too long for anything is cut, the marker and what to do stay.
    #[test]
    fn a_brief_too_long_folds_its_oldest_steps_into_counts() {
        let mut steps = Vec::new();
        for n in 0..1500 {
            steps.push(Step::Read(format!("src/module{n}/read.ts")));
            steps.push(Step::Edit(format!("src/file{}.ts", n % 9)));
        }
        steps.push(Step::Command { command: "make check".into(), ok: Some(true) });
        let text = brief(steps.clone()).text();
        assert!(text.len() <= BRIEF_MAX, "{} bytes", text.len());
        assert!(text.contains("Раньше: чтений файлов "), "{text}");
        assert!(text.contains("(файлов 9)"), "the edits count their files");
        assert!(text.contains("- Команда: make check, прошла"), "the newest step stays");
        assert!(!text.contains("src/module0/read.ts"), "the oldest is folded");
        assert!(text.contains("src/module1499/read.ts"), "the newest reads stay");
        // As few as it takes: one step less folded does not fit.
        let folded = (1..=steps.len()).find(|&n| brief(steps.clone()).render(n, WHOLE).len() <= BRIEF_MAX).unwrap();
        assert_eq!(text, brief(steps.clone()).render(folded, WHOLE));

        let mut huge = brief(steps);
        huge.task = "сделай всё ".repeat(5000);
        let text = huge.text();
        assert!(text.len() <= BRIEF_MAX, "{} bytes", text.len());
        assert!(text.starts_with("[duowave-handoff work=7"));
        assert!(text.ends_with("Сначала проверь состояние файлов."));
    }

    #[test]
    fn steps_are_read_from_the_events_of_the_log() {
        let tool = |tool: &str, path: &str| step(kinds::STEP_TOOL, json!({ "tool": tool, "path": path }));
        assert_eq!(step_of(&tool("Read", "a.ts")), Some(Step::Read("a.ts".into())));
        assert_eq!(step_of(&tool("MultiEdit", "a.ts")), Some(Step::Edit("a.ts".into())));
        assert_eq!(step_of(&tool("write_file", "b.ts")), Some(Step::Edit("b.ts".into())));
        assert_eq!(step_of(&tool("Grep", "")), Some(Step::Search(String::new())));
        let ran = step(kinds::STEP_TOOL, json!({ "tool": "Bash", "command": "cargo test", "ok": false }));
        assert_eq!(step_of(&ran), Some(Step::Command { command: "cargo test".into(), ok: Some(false) }));
        let said =
            Event::new(course::new_course(), kinds::STEP_SAYS, course::system("bb"), How::Told).text("правлю футер");
        assert_eq!(step_of(&said), Some(Step::Says { text: "правлю футер".into(), how: How::Told }));
        assert_eq!(step_of(&step(kinds::STEP_RETRY, json!({ "why": "429" }))), Some(Step::Retry("429".into())));
        assert_eq!(step_of(&step(kinds::STEP_END, json!({ "outcome": "done" }))), None, "a good end says nothing");
        assert_eq!(step_of(&step(kinds::WORK_START, json!({}))), None);
    }

    #[test]
    fn a_name_said_is_an_agent_by_its_title_words() {
        let agents =
            vec![("claude-code".to_string(), "Claude Code".to_string()), ("droid".into(), "Factory Droid".into())];
        assert_eq!(agent_named(&agents, "Claude").as_deref(), Some("claude-code"));
        assert_eq!(agent_named(&agents, "claude-code").as_deref(), Some("claude-code"));
        assert_eq!(agent_named(&agents, "factory droid").as_deref(), Some("droid"));
        assert_eq!(agent_named(&agents, "t3 code"), None, "one word alike is not the name");
        assert!(same_taker(&Taker::Ours(Some("droid".into())), &Taker::Ours(None)));
        assert!(!same_taker(&Taker::Ours(Some("droid".into())), &Taker::Ours(Some("claude-code".into()))));
        assert!(!same_taker(&Taker::System("bb".into()), &Taker::Ours(None)));
    }
}
