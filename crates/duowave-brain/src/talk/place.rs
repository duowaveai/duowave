//! Where a phrase is said, and whose short memory it goes to (docs/plans/task-threads.md, section 4).
//!
//! **The place is settled once, where the phrase comes in, before anything reads it** (`settle`): the door's switch for
//! what is heard (thinking/switch.rs), the panel's route for what is typed. In this order:
//!
//! 1. the task or the project it was typed in;
//! 2. the project its words name («в проекте переезд …»);
//! 3. said on this computer or on a phone: the task or the project open on that very screen (`Chat::set_focus`, ten
//!    minutes), and the result or the regular task open in front of the person;
//! 4. the general chat of whoever said it.
//!
//! The place then goes with the phrase (`Origin::thread`, `Origin::task`, `Origin::about`, `Origin::timed`): the short
//! memory, «Чутьё», the desk, the project's leader and folder, the agent's words and the written line read it from there
//! and decide nothing again.
//! Settling a place twice gives the same place.
//!
//! **The short memory's key** (`TalkKey`) is made here and nowhere else: `key_of` a phrase, `talk_of` a work's origin. A
//! person's project named aloud at a speaker is not read out there: anyone in the room may be asking, so the speaker's
//! own talk answers, and the project remembers the words.
//!
//! What a project's or a task's talk had before the program started is made from the chat's lines (`past_of`), and what
//! was shown in a talk between two answers from the works (`shown_in`).

use std::sync::Arc;

use super::chat::{owner_of, Chat};
use super::layer::TalkLayer;
use super::origin::{is_phone, About, Origin, COMPUTER};
use super::recent::Reader;
use super::results::{self, Kept, Whose};
use super::search_sources::RESULTS;
use super::threads::{Message, Thread, ThreadKind, Who, HOUSEHOLD};
use super::works::{brief_of_person, Work};
use super::{pack, Turn};
use crate::core::identity::Principal;
use crate::dialog::dialog_history::{Line, Shown};
use crate::dialog::{TalkKey, TalkOf};
use crate::door::Phrase;

/// The lines of a project read back for its short memory, at most: its last exchanges with the works' lines among them.
const PROJECT_LINES: usize = 60;
/// The lines of a task read back, at most: a longer talk is folded by the history anyway.
const TASK_LINES: usize = 400;
/// What a work's own line keeps in the short memory, in characters.
const SHOWN_CHARS: usize = 1200;
/// What the picture keeps of the words a task began with, or of words said inside one.
const ASKED_CHARS: usize = 160;
const TITLE_CHARS: usize = 60;
/// The tasks whose last words the chat's picture names, at most.
const INSIDE: usize = 3;
/// The results of a task or of a project a model is told of, at most.
const MADE: usize = 6;

/// Where a phrase is said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// The chat: a project's, or a general one. None — not settled yet, or the home has no chat.
    pub thread: Option<String>,
    /// The task whose talk it is said in.
    pub task: Option<String>,
    /// Its own words named the project: the talk it was said at remembers it too.
    pub named: bool,
    /// The result open there, in front of the person.
    pub about: Option<About>,
    /// The regular task open there, by its timer.
    pub timed: Option<String>,
}

/// Settles the place of a phrase that came through the door.
pub type Places = Arc<dyn Fn(&mut Phrase) + Send + Sync>;

/// The place of a phrase of the door, settled in it.
pub fn settle(chat: &Chat, principal: &Principal, phrase: &mut Phrase) {
    let context = &phrase.context;
    let said =
        Place { thread: context.thread.clone(), task: context.task.clone(), named: context.named, ..Place::default() };
    let place = chat.place_of(principal, &phrase.place.device, &phrase.text, said);
    phrase.context.thread = place.thread;
    phrase.context.task = place.task;
    phrase.context.named = place.named;
    let open = place.about.map(|about| serde_json::json!(about));
    phrase.context.about = phrase.context.about.take().or(open);
    phrase.context.timed = phrase.context.timed.take().or(place.timed);
}

/// The place of a turn typed in the panel, settled in it.
pub fn settle_turn(chat: &Chat, principal: &Principal, turn: &mut Turn) {
    let (thread, task) = (turn.origin.thread.take(), turn.origin.task.take());
    let said = Place { thread, task, named: turn.named, ..Place::default() };
    let place = chat.place_of(principal, &turn.origin.device, &turn.text, said);
    turn.origin.thread = place.thread;
    turn.origin.task = place.task;
    turn.origin.about = turn.origin.about.take().or(place.about);
    turn.origin.timed = turn.origin.timed.take().or(place.timed);
    turn.named = place.named;
}

/// A device in a room that hears whoever is there and tells nobody apart: a speaker.
pub(super) fn in_a_room(device: &str) -> bool {
    device != COMPUTER && !is_phone(device)
}

impl Chat {
    /// Where a phrase is said (the head of this file): `said` is what came with it, the place typed in.
    pub fn place_of(&self, principal: &Principal, device: &str, text: &str, said: Place) -> Place {
        if let Some(place) = said.task.as_deref().and_then(|task| self.in_task(principal, task)) {
            return place;
        }
        let said = Place { task: None, ..said };
        if self.known(said.thread.as_deref()).is_some_and(|thread| thread.kind == ThreadKind::Project) {
            return said;
        }
        let words = pack::of(self.talk().lang(device));
        if let Some(project) = self.project_in_words(words, text) {
            return Place { thread: Some(project.id), named: true, ..Place::default() };
        }
        if said.thread.is_none() && !in_a_room(device) {
            if let Some(open) = self.open_now(device) {
                return open;
            }
        }
        let thread = said.thread.or_else(|| self.main_of(principal).ok().map(|thread| thread.id));
        Place { thread, ..Place::default() }
    }

    /// A task's talk, for whoever sees the chat it came from: its chat goes with it.
    pub fn in_task(&self, principal: &Principal, task: &str) -> Option<Place> {
        let thread = self.thread_of_task(task)?;
        self.sees(principal, &thread).then(|| Place {
            thread: Some(thread.id),
            task: Some(task.to_string()),
            ..Place::default()
        })
    }

    /// The chat a task belongs to: its first work's.
    pub fn thread_of_task(&self, task: &str) -> Option<Thread> {
        let first = self.talk().works().get(task)?;
        self.known(first.origin.thread.as_deref()).or_else(|| self.household().ok())
    }

    /// A project's or a task's talk as its lines keep it, the oldest first, in the words the short memory would have
    /// kept (dialog/dialog_history.rs, `begin`). Any other talk ends by itself and is not read back.
    pub fn past_of(&self, key: &TalkKey) -> Vec<Line> {
        let lines = match &key.of {
            TalkOf::Project(thread) => self.lines(std::slice::from_ref(thread), None, PROJECT_LINES),
            TalkOf::Task(task) => self.lines_of_task(task, None, TASK_LINES),
            _ => return Vec::new(),
        };
        // The newest first, as the chat gives them.
        let mut lines = lines.unwrap_or_default();
        lines.sort_by_key(|line| (line.at, line.id));
        let several = {
            let mut people: Vec<&str> = lines.iter().filter_map(|line| line.said_by.as_deref()).collect();
            people.sort_unstable();
            people.dedup();
            people.len() > 1
        };
        lines.iter().filter_map(|line| past(line, several)).collect()
    }
}

/// A line of the chat as the short memory keeps it; None — nothing the model needs. `several` people wrote there: each
/// phrase goes with who said it.
fn past(line: &Message, several: bool) -> Option<Line> {
    let kind = line.card.as_ref().and_then(|card| card.get("kind")).and_then(serde_json::Value::as_str);
    let mut text = line.text.trim().to_string();
    match line.who {
        Who::Person => {
            let files = line.card.as_ref().map(super::attach::names_of).unwrap_or_default();
            if !files.is_empty() {
                text = format!("{text}\n(Files with it: {}.)", files.join(", ")).trim().to_string();
            }
            let who = line.said_by.as_deref().filter(|who| several && !who.is_empty());
            if let Some(who) = who.filter(|_| !text.is_empty()) {
                text = format!("({who}) {text}");
            }
            let about = line.about.clone().and_then(|about| serde_json::from_value::<About>(about).ok());
            if let Some(about) = about.filter(|_| !text.is_empty()) {
                text = about.told(&text);
            }
            (!text.is_empty()).then_some(Line::Asked { at: line.at, text })
        }
        // The face's own answer to a phrase. A correction under it and a window are no answers.
        Who::Character
            if line.request.is_some() && !matches!(kind, Some(super::chat::CORRECTION | super::chat::VIEW)) =>
        {
            (!text.is_empty()).then_some(Line::Answered { at: line.at, text })
        }
        Who::Character => {
            let text = cut(&text, SHOWN_CHARS);
            let shown = match kind {
                _ if text.is_empty() => return None,
                Some(super::chat::CORRECTION) => format!("(Corrected after this answer: «{text}».)"),
                _ => format!("(After this answer, shown in this talk: «{text}».)"),
            };
            Some(Line::Shown(Shown { at: line.at, text: shown }))
        }
        Who::System => None,
    }
}

/// A result by its name, its kind and its version, for a model.
fn named(kept: &Kept) -> String {
    format!("«{}», {}, version {}", cut(&kept.title, TITLE_CHARS), kept.kind, kept.version)
}

/// Results by the refs a model opens them with; none of them: nothing to say.
fn to_open(made: &[Kept]) -> Option<String> {
    let listed: Vec<String> = made.iter().map(|kept| format!("{RESULTS}:{} {}", kept.id, named(kept))).collect();
    (!listed.is_empty()).then(|| format!("{}; `open_found` gives one whole.", listed.join("; ")))
}

fn cut(text: &str, chars: usize) -> String {
    if text.chars().count() <= chars {
        return text.to_string();
    }
    let mut kept: String = text.chars().take(chars.saturating_sub(1)).collect();
    kept.push('…');
    kept
}

impl TalkLayer {
    /// The short memory a turn goes to. `principal` said it.
    pub fn key_of(&self, turn: &Turn, principal: &Principal) -> TalkKey {
        self.key_at(&turn.origin, turn.named, principal)
    }

    /// The origin with its place settled, for who makes origins itself (a station's session).
    pub fn placed(&self, origin: Origin, principal: &Principal, text: &str) -> Origin {
        let Some(chat) = self.chat() else { return origin };
        let said = Place { thread: origin.thread.clone(), task: origin.task.clone(), ..Place::default() };
        let place = chat.place_of(principal, &origin.device, text, said);
        Origin {
            thread: place.thread,
            task: place.task,
            about: origin.about.clone().or(place.about),
            timed: origin.timed.clone().or(place.timed),
            ..origin
        }
    }

    /// The short memory of words said here. `named`: they named the project themselves; at a speaker nothing else puts
    /// them in one.
    pub fn key_at(&self, origin: &Origin, named: bool, principal: &Principal) -> TalkKey {
        let room = in_a_room(&origin.device);
        // Where it was said, its own matter aside: a person's general chat, or the speaker's talk.
        let at = if room { TalkOf::Device(origin.device.clone()) } else { TalkOf::Person(owner_of(principal)) };
        let project = || {
            let thread = self.chat()?.known(origin.thread.as_deref())?;
            (thread.kind == ThreadKind::Project).then_some(thread)
        };
        let (of, beside) = match (&origin.task, project()) {
            (Some(task), _) => (TalkOf::Task(task.clone()), None),
            // A person's own project named in a room: the room's talk answers, the project remembers.
            (None, Some(thread)) if room && !thread.shared() => (at, Some(TalkOf::Project(thread.id))),
            (None, Some(thread)) => (TalkOf::Project(thread.id), (named || room).then_some(at)),
            (None, None) => (at, None),
        };
        let person = (!room).then_some(principal.id.as_str());
        TalkKey { beside, ..TalkKey::new(of).on(&origin.device).by(person) }
    }

    /// The talk a work was asked for in, by its origin: what its lines are shown in and what stays while it goes.
    pub fn talk_of(&self, origin: &Origin) -> TalkOf {
        if let Some(task) = &origin.task {
            return TalkOf::Task(task.clone());
        }
        let thread = self.chat().and_then(|chat| chat.known(origin.thread.as_deref()));
        match thread {
            Some(thread) if thread.kind == ThreadKind::Project => TalkOf::Project(thread.id),
            _ if in_a_room(&origin.device) => TalkOf::Device(origin.device.clone()),
            Some(thread) => TalkOf::Person(thread.owner),
            None => TalkOf::Person(HOUSEHOLD.to_string()),
        }
    }

    /// What was shown in a talk after `since` outside its own answers, the oldest first: the ends of the works it is
    /// about, in the short memory's words (`recent::said_since`). A task shows its own works, a project those asked for
    /// in it, a general chat those of the general chats its person sees, a speaker what it said.
    pub fn shown_in(&self, key: &TalkKey, since: u64) -> Vec<Shown> {
        let Some(device) = key.device.as_deref() else { return Vec::new() };
        let mut works = self.works().all(None, None);
        works.retain(|work| self.shows(&key.of, work));
        let label = pack::of(self.lang(device)).work.label;
        super::recent::said_since(&works, &key.of, device, since, label)
    }

    /// The works the picture of a talk is made of: those of the last month, and all of a task's own.
    pub(super) fn pictured(&self, talk: &TalkOf) -> Vec<Work> {
        let mut works = self.works().all(None, None);
        if let TalkOf::Task(task) = talk {
            let own = self.works().in_task(task);
            works.extend(own.into_iter().filter(|old| works.iter().all(|work| work.id != old.id)).collect::<Vec<_>>());
        }
        works
    }

    /// The own line of a talk about one matter in its picture: what «it» and «this» are about. A project's is for the
    /// face, which answers in it; «Чутьё» decides by the project's works.
    pub(super) fn head_of(&self, talk: &TalkOf, label: &str, reader: Reader) -> Option<String> {
        match talk {
            TalkOf::Task(task) => self.head_of_task(task, label),
            TalkOf::Project(thread) if reader == Reader::Face => self.head_of_project(thread),
            _ => None,
        }
    }

    fn head_of_project(&self, thread: &str) -> Option<String> {
        let project = self.chat()?.known(Some(thread))?;
        let made = to_open(&self.made_in_project(thread, None));
        let made = made.map(|made| format!(" What was made in it, the newest first: {made}")).unwrap_or_default();
        Some(format!(
            "- This talk is inside the project «{}»: «the project», «it», «here» are about it.{made}",
            cut(&project.title, TITLE_CHARS)
        ))
    }

    fn head_of_task(&self, task: &str, label: &str) -> Option<String> {
        let works = self.works().in_task(task);
        let (first, last) = (works.first()?, works.last()?);
        let asked = first.said.as_deref().unwrap_or_else(|| brief_of_person(&first.brief));
        let led = last.system.as_deref().and_then(|system| self.agent_at_home(system));
        let led = led.map(|agent| format!(", led by «{}»", agent.title)).unwrap_or_default();
        // A thing made here (a widget, a folder's work) gets its next version from whoever makes it.
        let more = match last.kind.as_str() {
            super::works::APP | super::works::FOLDER => format!("work_add, work {}", last.id),
            _ => format!("work_start, continues {}", last.id),
        };
        let made = to_open(&self.made_in_task(task));
        let made = made.map(|made| format!(" What it made, the newest first: {made}")).unwrap_or_default();
        Some(format!(
            "- This talk is inside one task, [{label}{}] «{}», {}{led}: «it», «this», «here» are about it. It began \
             with: «{}».{made} Answer a question about it yourself; a change of what it made, or more of its work, \
             goes to this same task ({more}); a new task (work_start, continues `new`) only when a separate one is \
             asked for in words.",
            last.id,
            first.title,
            last.state.as_str(),
            cut(asked.trim(), ASKED_CHARS),
        ))
    }

    /// The results of a task a model is told of, the newest first.
    fn made_in_task(&self, task: &str) -> Vec<Kept> {
        let mut made = self.results().map(|results| results.of_task(task)).unwrap_or_default();
        made.truncate(MADE);
        made
    }

    /// The same of a project; `but`: that task's own left out.
    fn made_in_project(&self, thread: &str, but: Option<&str>) -> Vec<Kept> {
        let Some(results) = self.results() else { return Vec::new() };
        let own = but.map_or(0, |task| results.of_task(task).len());
        let asked = results::Asked { limit: MADE + own, ..results::Asked::default() };
        let mut made = results.page(Whose::Thread(thread), &asked).0;
        made.retain(|kept| but.is_none_or(|task| kept.task.as_deref() != Some(task)));
        made.truncate(MADE);
        made
    }

    /// What the other tasks of a work's project made, the newest first, a line each for its doer: a file with its place
    /// in the project's folder, and the ref `open_found` takes.
    pub(super) fn made_beside(&self, work: &Work, project: &Thread) -> Vec<String> {
        let folder = project.folder_name().map(|name| format!("files/project/{name}/"));
        let place = |kept: &Kept| {
            let path = folder.as_deref().and_then(|folder| kept.of.id.strip_prefix(folder))?;
            Some(format!(", {path} in its folder"))
        };
        self.made_in_project(&project.id, Some(&work.task))
            .iter()
            .map(|kept| format!("{}{} [{RESULTS}:{}]", named(kept), place(kept).unwrap_or_default(), kept.id))
            .collect()
    }

    /// The task a phrase is said in, as «Чутьё» reads it: what it is, where it stands, who leads it, what it made.
    pub fn inside(&self, task: &str) -> Option<serde_json::Value> {
        let works = self.works().in_task(task);
        let (first, last) = (works.first()?, works.last()?);
        let agent = last.system.as_deref().and_then(|system| self.agent_at_home(system)).map(|agent| agent.title);
        let state = self.live_of_task(task).map_or(last.state, |live| live.state);
        Some(serde_json::json!({
            "title": cut(&first.title, TITLE_CHARS),
            "state": state.as_str(),
            "agent": agent,
            "results": self.made_in_task(task).iter().map(named).collect::<Vec<_>>(),
        }))
    }

    /// What was asked inside the tasks of a chat lately, a line each: the chat does not show it, and its face knows
    /// of it (docs/plans/task-threads.md, section 4).
    pub(super) fn said_inside(&self, talk: &TalkOf, label: &str) -> Vec<String> {
        let Some(chat) = self.chat() else { return Vec::new() };
        let threads = match talk {
            TalkOf::Project(thread) => vec![thread.clone()],
            TalkOf::Person(person) => [person.as_str(), HOUSEHOLD]
                .into_iter()
                .filter_map(|owner| chat.general_of(owner))
                .map(|thread| thread.id)
                .collect(),
            _ => return Vec::new(),
        };
        let now = crate::utils::time::now_ms();
        let lately = now.saturating_sub(super::windows::SAID);
        let said = super::threads::said_inside(chat.db(), &threads, lately, INSIDE).unwrap_or_default();
        said.iter()
            .filter_map(|line| {
                let works = self.works().in_task(line.task.as_deref()?);
                let last = works.last()?;
                Some(format!(
                    "- Said inside the task [{label}{}] «{}» {}: «{}»; the task is {} now.",
                    last.id,
                    cut(&last.title, TITLE_CHARS),
                    super::recent::ago(now.saturating_sub(line.at)),
                    cut(line.text.trim(), ASKED_CHARS),
                    last.state.as_str()
                ))
            })
            .collect()
    }

    /// Whether a work's end is shown in a talk.
    pub(super) fn shows(&self, talk: &TalkOf, work: &Work) -> bool {
        match talk {
            TalkOf::Task(task) => work.task == *task,
            // What a speaker said aloud, whichever chat its work is of: the room heard it.
            TalkOf::Device(_) => true,
            TalkOf::Project(_) => self.talk_of(&work.origin) == *talk,
            TalkOf::Person(person) => match self.talk_of(&work.origin) {
                TalkOf::Person(whose) => whose == *person || whose == HOUSEHOLD || person == HOUSEHOLD,
                // Begun at a speaker, its end is said there and stands in the home's shared chat.
                TalkOf::Device(_) => true,
                _ => false,
            },
            TalkOf::Own(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::principal::user_principal;
    use crate::core::identity::Role;
    use crate::talk::threads::NewMessage;
    use crate::talk::works::{NewWork, WorkResult, WorkState};
    use crate::talk::Activator;

    fn line(who: Who, text: &str, request: Option<&str>, card: Option<serde_json::Value>) -> Message {
        Message {
            id: 1,
            thread: "t-1".into(),
            at: 5,
            who,
            text: text.into(),
            card,
            channel: None,
            device: None,
            said_by: (who == Who::Person).then(|| "Аня".to_string()),
            request: request.map(str::to_string),
            episode_id: None,
            meta: None,
            task: None,
            side: false,
            about: None,
            marks: None,
        }
    }

    #[test]
    fn a_line_is_read_back_as_the_words_it_was() {
        let asked = past(&line(Who::Person, "сделай страницу", Some("r1"), None), false);
        assert_eq!(asked, Some(Line::Asked { at: 5, text: "сделай страницу".into() }));
        let asked = past(&line(Who::Person, "сделай страницу", Some("r1"), None), true);
        assert_eq!(asked, Some(Line::Asked { at: 5, text: "(Аня) сделай страницу".into() }), "several people write");
        let answered = past(&line(Who::Character, "Передаю агенту.", Some("r1"), None), false);
        assert_eq!(answered, Some(Line::Answered { at: 5, text: "Передаю агенту.".into() }));
        let correction = serde_json::json!({ "kind": super::super::chat::CORRECTION });
        for (card, begins) in [
            (Some(correction), "(Corrected after this answer:"),
            (Some(serde_json::json!({ "kind": "work", "work": "7" })), "(After this answer, shown in this talk:"),
        ] {
            let request = card.as_ref().filter(|card| card["kind"] == "correction").map(|_| "r1");
            let Some(Line::Shown(shown)) = past(&line(Who::Character, "Готово.", request, card), false) else {
                panic!("a note")
            };
            assert!(shown.text.starts_with(begins), "{}", shown.text);
        }
        assert_eq!(past(&line(Who::Character, " ", Some("r1"), None), false), None, "words not kept");
        assert_eq!(past(&line(Who::System, "12 декабря: …", None, None), false), None);
    }

    #[test]
    fn a_speaker_is_a_room_and_a_phone_is_a_person() {
        assert!(in_a_room("kitchen") && !in_a_room(COMPUTER) && !in_a_room("phone:e-1"));
    }

    fn home() -> (Arc<Chat>, Principal) {
        let db = Arc::new(crate::storage::Db::memory());
        let events = EventBus::new();
        let talk = TalkLayer::new(Some(db.clone()), events.clone());
        (Chat::new(db, events, talk, None), user_principal("u-1", "Аня", Role::Admin, None))
    }

    fn work(chat: &Chat, title: &str, origin: Origin, end: Option<&str>) -> Work {
        let works = chat.talk().works();
        let work = works.create(NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: title.into(),
            brief: title.into(),
            origin,
            again: false,
        });
        let Some(line) = end else { return work };
        let done = works.update(&work.id, |work| {
            work.state = WorkState::Done;
            work.result = Some(WorkResult { line: line.into(), ..WorkResult::default() });
        });
        done.unwrap()
    }

    fn typed(anna: &Principal, thread: &str) -> Origin {
        Origin::computer(Activator::Text).of(anna).in_thread(Some(thread.to_string()))
    }

    #[test]
    fn a_phrase_is_said_where_it_is_typed_else_where_its_words_name_else_where_is_open_else_in_the_general_chat() {
        let (chat, anna) = home();
        let mine = chat.main_of(&anna).unwrap().id;
        let cafe = chat.create_project(&anna, "Кофейня").unwrap().id;
        let moving = chat.create_project(&anna, "Переезд").unwrap().id;
        let task = work(&chat, "Страница про чай", typed(&anna, &moving), None).id;
        let said = |device: &str, text: &str, thread: Option<&str>, task: Option<&str>| {
            let (thread, task) = (thread.map(str::to_string), task.map(str::to_string));
            let came = Place { thread, task, ..Place::default() };
            let place = chat.place_of(&anna, device, text, came);
            assert_eq!(chat.place_of(&anna, device, text, place.clone()), place, "settled twice, it is the same");
            place
        };
        let in_project = |thread: &str, named: bool| Place { thread: Some(thread.into()), named, ..Place::default() };
        let in_task = Place { thread: Some(moving.clone()), task: Some(task.clone()), ..Place::default() };
        let general = in_project(&mine, false);

        let naming = "Для кофейни купи стаканы";
        assert_eq!(said(COMPUTER, naming, None, Some(&task)), in_task, "typed in a task: it is about the task");
        assert_eq!(said(COMPUTER, naming, Some(&moving), None), in_project(&moving, false), "typed in a project");
        assert_eq!(said(COMPUTER, naming, Some(&mine), None), in_project(&cafe, true), "the words name another");
        assert_eq!(said("phone:e-1", naming, None, None), in_project(&cafe, true));
        assert_eq!(said(COMPUTER, "Который час?", None, None), general);

        // What is open on this computer is where its ear says a phrase; typed in the general chat, it is said there.
        let shown = |device: &str, thread: Option<&str>, task: Option<&str>| {
            let place =
                Place { thread: thread.map(str::to_string), task: task.map(str::to_string), ..Place::default() };
            chat.set_focus(&anna, device, place).unwrap()
        };
        shown(COMPUTER, Some(&moving), None);
        assert_eq!(said(COMPUTER, "Что дальше?", None, None), in_project(&moving, false));
        assert_eq!(said(COMPUTER, "Что дальше?", Some(&mine), None), general);
        assert_eq!(said("phone:e-1", "Что дальше?", None, None), general, "a phone does not see this screen");
        assert_eq!(said("kitchen", "Что дальше?", None, None), general, "a speaker sees none");
        shown("phone:e-1", None, Some(&task));
        assert_eq!(said("phone:e-1", "Крупнее заголовок", None, None), in_task, "it has a screen of its own");
        assert_eq!(said("phone:e-2", "Крупнее заголовок", None, None), general);
        assert_eq!(said(COMPUTER, "Что дальше?", None, None), in_project(&moving, false));
        shown("phone:e-1", None, None);
        assert_eq!(said("phone:e-1", "Что дальше?", None, None), general);
        shown(COMPUTER, None, Some(&task));
        assert_eq!(said(COMPUTER, "Крупнее заголовок", None, None), in_task);
        assert_eq!(said(COMPUTER, naming, None, None), in_project(&cafe, true), "the words win over what is open");
        shown(COMPUTER, None, None);
        assert_eq!(said(COMPUTER, "Что дальше?", None, None), general);

        // A task of a chat somebody does not see is none to them.
        let boris = user_principal("u-2", "Борис", Role::Member, None);
        assert_eq!(chat.in_task(&boris, &task), None);
        let shown = Place { task: Some(task.clone()), ..Place::default() };
        assert!(chat.set_focus(&boris, COMPUTER, shown).is_err());
    }

    /// The hand check of 23.12, 41: words said with a regular task open are about that one. The face is told which, by
    /// its id; another person's is not theirs to speak of.
    #[test]
    fn words_said_at_an_open_regular_task_are_about_it() {
        use crate::clock::rhythm::{Days, When};
        use crate::clock::{Clock, NewTimer, TimerKind};
        let (chat, anna) = home();
        let inbox = crate::inbox::Inbox::new(chat.db().clone(), false);
        let clock = Clock::new(chat.db().clone(), inbox, Arc::new(|| chrono_tz::Europe::Lisbon), Arc::new(|| true));
        let set = |person: &str, title: &str| {
            let rhythm = When::At { at: "07:30".into(), days: Days::Weekdays };
            let new = NewTimer::every("agent-k1", "agent-k1", TimerKind::Every, rhythm, "Собери погоду");
            clock.set(NewTimer { title: title.into(), root: format!("person-{person}"), ..new }).unwrap().id
        };
        let (weather, other) = (set("u-1", "Погода в Лиссабоне"), set("u-1", "Погода в Порту"));
        let mine = chat.main_of(&anna).unwrap().id;
        let open = |who: &Principal, timer: &str| {
            let shown = Place { timed: Some(timer.to_string()), ..Place::default() };
            chat.set_focus(who, COMPUTER, shown).unwrap()
        };
        open(&anna, &weather);
        let place = chat.place_of(&anna, COMPUTER, "По средам и субботам в девять", Place::default());
        assert_eq!((place.thread.as_deref(), place.timed.as_deref()), (Some(mine.as_str()), Some(weather.as_str())));
        let origin = chat.talk().placed(Origin::computer(Activator::Button).of(&anna), &anna, "В девять");
        assert_eq!(origin.timed.as_deref(), Some(weather.as_str()));
        let front = chat.talk().in_front(&origin, None).expect("what is open");
        assert!(front.contains(&format!("«Погода в Лиссабоне» (every, По будням в 07:30), id {weather}")), "{front}");
        assert!(front.contains("change_timer") && !front.contains(&other), "{front}");
        // A page left, and a page of somebody else's.
        chat.set_focus(&anna, COMPUTER, Place::default()).unwrap();
        assert_eq!(chat.place_of(&anna, COMPUTER, "В девять", Place::default()).timed, None);
        let boris = user_principal("u-2", "Борис", Role::Member, None);
        open(&boris, &weather);
        assert_eq!(chat.place_of(&boris, COMPUTER, "В девять", Place::default()).timed, None, "not his");
    }

    #[test]
    fn each_talk_has_a_short_memory_of_its_own_and_the_words_keep_their_person() {
        let (chat, anna) = home();
        let mine = chat.main_of(&anna).unwrap().id;
        let cafe = chat.create_project(&anna, "Кофейня").unwrap().id;
        let household = crate::core::identity::principal::household_principal(Role::Member, None);
        let shared = chat.create_project(&household, "Дача").unwrap().id;
        let talk = chat.talk();
        let key = |origin: Origin, named: bool| talk.key_at(&origin, named, &anna);
        let general = key(typed(&anna, &mine), false);
        assert_eq!((&general.of, general.person.as_deref()), (&TalkOf::Person("u-1".into()), Some("u-1")));
        let project = key(typed(&anna, &cafe), false);
        assert_eq!((&project.of, &project.beside), (&TalkOf::Project(cafe.clone()), &None));
        assert_eq!(project.person.as_deref(), Some("u-1"), "the home's memory knows whose words they are");
        let named = key(typed(&anna, &cafe), true);
        assert_eq!(named.beside, Some(TalkOf::Person("u-1".into())), "the next phrase there knows what it is about");
        let task = key(typed(&anna, &cafe).in_task(Some("7".into())), false);
        assert_eq!((&task.of, task.device.as_deref()), (&TalkOf::Task("7".into()), Some(COMPUTER)));

        // At a speaker anyone in the room may be asking.
        let room = |thread: &str| Origin::station("kitchen", true).in_thread(Some(thread.to_string()));
        let kitchen = TalkOf::Device("kitchen".into());
        let plain = talk.key_at(&room(&mine), false, &household);
        assert_eq!((&plain.of, &plain.person), (&kitchen, &None));
        let own = talk.key_at(&room(&cafe), true, &household);
        assert_eq!((&own.of, &own.beside), (&kitchen, &Some(TalkOf::Project(cafe))), "a person's own is not read out");
        let ours = talk.key_at(&room(&shared), true, &household);
        assert_eq!((&ours.of, &ours.beside), (&TalkOf::Project(shared), &Some(kitchen)));

        // The voice with no name at the computer and the home's shared chat are one talk.
        let voice = Origin::computer(Activator::Button);
        assert_eq!(talk.key_at(&voice, false, &household).of, talk.talk_of(&voice));
    }

    #[test]
    fn a_projects_past_and_a_tasks_are_read_from_their_lines_and_a_general_chats_is_not() {
        let (chat, anna) = home();
        let cafe = chat.create_project(&anna, "Кофейня").unwrap().id;
        let page = work(&chat, "Меню", typed(&anna, &cafe), Some("Готово: меню на стене."));
        let add = |at: u64, who: Who, text: &str, request: Option<&str>, task: Option<&str>, side: bool| {
            let line = NewMessage {
                thread: cafe.clone(),
                at,
                who: Some(who),
                text: text.into(),
                request: request.map(str::to_string),
                task: task.map(str::to_string),
                side,
                ..NewMessage::default()
            };
            crate::talk::threads::append(chat.db(), line).unwrap();
        };
        add(1, Who::Person, "Сделай меню", Some("r1"), Some(&page.task), false);
        add(2, Who::Character, "Передаю агенту.", Some("r1"), Some(&page.task), false);
        add(3, Who::Character, "Готово: меню на стене.", None, Some(&page.task), false);
        add(4, Who::Person, "Сколько там позиций?", Some("r2"), Some(&page.task), true);
        add(5, Who::Character, "Двенадцать.", Some("r2"), Some(&page.task), true);
        add(6, Who::Person, "Когда открытие?", Some("r3"), None, false);
        let asked = |lines: &[Line]| -> Vec<String> {
            let asked = |line: &Line| match line {
                Line::Asked { text, .. } => Some(text.clone()),
                _ => None,
            };
            lines.iter().filter_map(asked).collect()
        };
        let project = chat.past_of(&TalkKey::new(TalkOf::Project(cafe.clone())));
        assert_eq!(asked(&project), ["Сделай меню", "Когда открытие?"], "words said inside a task are the task's");
        assert!(matches!(&project[2], Line::Shown(shown) if shown.text.contains("меню на стене")));
        let task = chat.past_of(&TalkKey::new(TalkOf::Task(page.task.clone())));
        assert_eq!(asked(&task), ["Сделай меню", "Сколько там позиций?"]);
        assert_eq!(task.len(), 5);
        assert!(chat.past_of(&TalkKey::new(TalkOf::Person("u-1".into()))).is_empty());
    }

    /// Section 4, «Who knows what»: a project and a task see their own matter first, wherever it was touched, and a
    /// task's newest result stands whole however old; the chat knows in a line what was asked inside a task, and a
    /// project knows nothing of another's.
    #[test]
    fn a_talks_picture_is_about_its_own_matter() {
        let (chat, anna) = home();
        let mine = chat.main_of(&anna).unwrap().id;
        let cafe = chat.create_project(&anna, "Кофейня").unwrap().id;
        let talk = chat.talk();
        let menu = work(&chat, "Меню кофейни", typed(&anna, &cafe), Some("Готово: меню на стене."));
        let films = work(&chat, "Фильмы на вечер", typed(&anna, &mine), Some("Три фильма нашлись."));
        let month = 30 * 24 * 60 * 60_000;
        let now = crate::utils::time::now_ms();
        talk.works().rewrite(&menu.id, |work| {
            work.ended_at = Some(now - month);
            work.updated_at = now - month;
        });
        let face = |of: &TalkOf| talk.recent_in(of, COMPUTER, Reader::Face);
        let whole = "The result said here last";
        let task = face(&TalkOf::Task(menu.task.clone()));
        assert!(task.contains("This talk is inside one task") && task.contains("«Меню кофейни»"), "{task}");
        assert!(task.split(whole).nth(1).is_some_and(|told| told.contains("меню на стене")), "{task}");
        assert_eq!(talk.shown_in(&TalkKey::new(TalkOf::Task(menu.task.clone())), 0).len(), 1);
        let general = TalkOf::Person("u-1".into());
        assert_eq!(talk.shown_in(&TalkKey::new(general.clone()), 0).len(), 1, "a project's end is not shown there");

        let line = NewMessage {
            thread: mine.clone(),
            at: now - 60_000,
            who: Some(Who::Person),
            text: "А без ужасов?".into(),
            task: Some(films.task.clone()),
            side: true,
            ..NewMessage::default()
        };
        crate::talk::threads::append(chat.db(), line).unwrap();
        let told = face(&general);
        assert!(told.contains("Said inside the task") && told.contains("А без ужасов?"), "{told}");
        let project = face(&TalkOf::Project(cafe.clone()));
        assert!(!project.contains("А без ужасов?"), "{project}");
        // A project says itself, and what was said of another matter on this device was not said there.
        assert!(project.contains("This talk is inside the project «Кофейня»"), "{project}");
        assert!(project.contains("- Said outside this talk ") && !project.contains("- Said here "), "{project}");
        assert!(told.contains("- Said here ") && !told.contains("outside this talk"), "{told}");
        let sense = talk.recent_in(&TalkOf::Project(cafe), COMPUTER, Reader::Sense);
        assert!(!sense.contains("inside the project"), "{sense}");
    }
}
