//! A program turned off in «Программы с ИИ» (router/who.rs, `WorkSystemsSetup::off`) that a phrase asks to do a task:
//! «пусть Codex починит сайт». The task never goes to somebody else in silence: the person hears that the program is off
//! and where to turn it on, and is asked whether to do the task without it. The answer's line in the chat has a button
//! to the program's settings, while it is off.
//!
//! Where it is said:
//!
//! - a phrase that names the program as the one to do it (`off_asked`), before «Чутьё» and any model (thinking/turn.rs);
//! - the face's `work_start` with the program in its field `agent` (work_tools.rs);
//! - a work handed over to it (handoff.rs), and an agent's own `work_start` that names it (folder.rs): told, not asked.
//!
//! A program only mentioned («напиши статью про Codex») is no such phrase. The agent that takes a task with a turned off
//! program's name in it gets a note (`off_note`).
//!
//! Off means «Ничего не поручать»: no new task. What the program does now — a session the person has open in it by hand
//! (docs/architecture/program-sessions.md), a task begun before it was turned off — still hears its words, so then the
//! phrase is read the usual way, and only a new task that comes of it is asked about (`work_start`).

use super::address::{More, Pick};
use super::asked::{Kind, Pending};
use super::folder::FOLDER_EXECUTOR;
use super::handover::Why;
use super::layer::TalkLayer;
use super::origin::Origin;
use super::pack::{self, fill};
use super::system::DUOWAVE;
use super::systems::SystemExecutor;
use super::work_tools::Refusal;
use super::works::Work;
use crate::memory::text::words;

/// A program turned off, by its id and title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Off {
    pub id: String,
    pub title: String,
}

/// A program turned off that a phrase asks to do something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffAsked {
    pub off: Off,
    /// The phrase says what to do, not only whom to ask.
    pub task: bool,
}

/// A program and the names it is said by, each in words.
type Named = (Off, Vec<Vec<String>>);

/// A word by its sound, in rough Latin letters: «кодекс» and «Codex» are one word, however speech was written down.
fn by_sound(word: &str) -> String {
    let mut sound = String::new();
    for letter in word.chars() {
        sound.push_str(match letter {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' | 'ґ' => "g",
            'д' => "d",
            'е' | 'ё' | 'э' | 'є' => "e",
            'ж' => "zh",
            'з' => "z",
            'и' | 'й' | 'ы' | 'і' | 'ї' => "i",
            'к' | 'c' | 'q' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'х' => "h",
            'ц' => "ts",
            'ч' => "kh",
            'ш' | 'щ' => "sh",
            'ю' => "iu",
            'я' => "ia",
            'ь' | 'ъ' => "",
            'x' => "ks",
            other => {
                sound.push(other);
                continue;
            }
        });
    }
    sound.replace("dzh", "j")
}

/// Two words are one: the same, or long enough with the same beginning by their sound («Кодексу», «Codex'e»).
fn same(said: &str, name: &str) -> bool {
    let stem = |word: &str| by_sound(word).chars().take(5).collect::<String>();
    let long = |word: &str| word.chars().count() >= 4;
    said == name || (long(said) && long(name) && stem(said) == stem(name))
}

/// How many words of `said` from `at` on are this name; none when it does not stand there.
fn name_at(said: &[String], at: usize, name: &[String]) -> Option<usize> {
    let there = said.get(at..at + name.len())?;
    (!name.is_empty() && there.iter().zip(name).all(|(said, name)| same(said, name))).then_some(name.len())
}

impl SystemExecutor {
    /// The program of this id, while it is turned off.
    pub fn off_of(&self, id: &str) -> Option<Off> {
        self.all_off().into_iter().find(|(off, _)| off.id == id).map(|(off, _)| off)
    }

    /// The programs turned off that are there, with their names: the longer first, so «Claude Code» is not «Claude».
    fn all_off(&self) -> Vec<Named> {
        let off = self.setup().off;
        if off.is_empty() {
            return Vec::new();
        }
        let systems: Vec<_> = self.registry().all().into_iter().filter(|system| system.id() != DUOWAVE).collect();
        // The coding agents our own runner works with (Claude Code, Codex of a card), by id and title.
        let runner = self.layer().and_then(|layer| layer.folders()).and_then(|executor| executor.giving());
        let agents_on = runner.as_ref().map(|port| port.agents()).unwrap_or_default();
        let agents_off = runner.map(|port| port.turned_off()).unwrap_or_default();
        let on: Vec<String> = systems
            .iter()
            .filter(|system| !off.contains(&system.id()))
            .map(|system| system.about().title)
            .chain(agents_on.into_iter().map(|(_, title)| title))
            .flat_map(|title| words(&title))
            .collect();
        // A program by its id, title and names; one that is a system and an agent of our runner too is there once.
        let mut gone: Vec<(String, String, Vec<String>)> = systems
            .into_iter()
            .filter(|system| off.contains(&system.id()) && system.present())
            .map(|system| system.about())
            .map(|about| (about.id, about.title, about.names))
            .collect();
        for (id, title) in agents_off {
            if off.contains(&id) && !gone.iter().any(|(known, ..)| *known == id) {
                gone.push((id, title, Vec::new()));
            }
        }
        gone.into_iter()
            .map(|(id, called, said)| {
                let title = words(&called);
                let mut names: Vec<Vec<String>> =
                    std::iter::once(&id).chain(said.iter()).map(|name| words(name)).collect();
                // «Claude» is Claude Code: a long word of the title, unless a program that is on has it too.
                let alone = title.iter().filter(|word| word.chars().count() > 4 && !on.contains(word));
                names.extend(alone.map(|word| vec![word.clone()]));
                names.push(title);
                names.retain(|name| name.concat().chars().count() > 1);
                names.sort_by_key(|name| std::cmp::Reverse(name.len()));
                (Off { id, title: called }, names)
            })
            .collect()
    }

    /// The program turned off of this name, title or id: «Codex», «Кодексу», «codex».
    pub fn off_named(&self, said: &str) -> Option<Off> {
        let said = words(said);
        let whole = |name: &Vec<String>| name_at(&said, 0, name) == Some(said.len());
        self.all_off().into_iter().find(|(_, names)| names.iter().any(whole)).map(|(off, _)| off)
    }

    /// The program turned off that a phrase asks to do something: its name stands at the phrase's head before a comma
    /// or a colon («Codex, почини …»), or beside a word of giving («пусть Codex …», «попроси Кодекс …», «Codex'e ver»).
    pub fn off_asked(&self, phrase: &str) -> Option<OffAsked> {
        let off = self.all_off();
        if off.is_empty() {
            return None;
        }
        let said = words(phrase);
        let head = phrase.split_once([',', ':']).map(|(head, _)| words(head)).unwrap_or_default();
        let gives: Vec<Vec<String>> = pack::words_of_all(|pack| pack.work.folder.give)
            .into_iter()
            .map(words)
            .filter(|give| !give.is_empty())
            .collect();
        // Where a word of giving begins, and how long it is.
        let given: Vec<(usize, usize)> = (0..said.len())
            .flat_map(|at| gives.iter().map(move |give| (at, give)))
            .filter(|(at, give)| said.get(*at..at + give.len()).is_some_and(|there| there == give.as_slice()))
            .map(|(at, give)| (at, give.len()))
            .collect();
        off.into_iter().find_map(|(off, names)| {
            names.iter().find_map(|name| {
                if name_at(&head, 0, name) == Some(head.len()) {
                    return Some(OffAsked { off: off.clone(), task: said.len() > head.len() });
                }
                given.iter().find_map(|(at, long)| {
                    let after = name_at(&said, at + long, name);
                    // The verb after a name the phrase begins with, at most one small word between: «Codex से कहो».
                    let before = || {
                        let begins = (0..=1).filter_map(|between| at.checked_sub(name.len() + between));
                        begins.filter(|begin| *begin <= 1).find_map(|begin| name_at(&said, begin, name))
                    };
                    let length = after.or_else(before)?;
                    Some(OffAsked { off: off.clone(), task: said.len() > length + long })
                })
            })
        })
    }

    /// The note for an agent that takes a task with the name of a turned off program in it. None: the task names none.
    pub(super) fn off_note(&self, task: &str) -> Option<String> {
        let said = words(task);
        let stands = |name: &Vec<String>| (0..said.len()).any(|at| name_at(&said, at, name).is_some());
        let named = self.all_off().into_iter().filter(|(_, names)| names.iter().any(stands));
        let titles: Vec<String> = named.map(|(off, _)| off.title).collect();
        (!titles.is_empty()).then(|| {
            format!(
                "Turned off by the person in DuoWave's settings: {}. No work can be given to it. If the task asks for \
                 it by name, do the task yourself and say so in your answer.",
                titles.join(", ")
            )
        })
    }
}

impl TalkLayer {
    /// The words for a task a program that is off was asked to do: it is off, it is turned on in the settings, and —
    /// when somebody else here can do it — whether to do it without it; the yes comes to `without_it`. None: the phrase
    /// asks no such program, or this origin gives no tasks, and the usual way answers it.
    pub fn asks_without(&self, origin: &Origin, phrase: &str) -> Option<String> {
        let asked = self.systems()?.off_asked(phrase)?;
        if self.does_now(&asked.off.id) {
            return None;
        }
        self.ask_without(origin, &asked.off, asked.task.then_some(phrase))
    }

    /// Whether a work of this program goes on now: a system's own, or one our runner gave it.
    fn does_now(&self, program: &str) -> bool {
        let runner = self.folders().and_then(|executor| executor.port());
        let agent = |work: &Work| Some(runner.as_ref()?.agent_of(work.target.as_deref()?)?.0);
        self.works.all(None, None).iter().filter(|work| work.going()).any(|work| match work.system.as_deref() {
            Some(system) => system == program,
            None => work.executor == FOLDER_EXECUTOR && agent(work).as_deref() == Some(program),
        })
    }

    /// The same with the program known already (the face's field `agent`). `task` none: only the program was named, and
    /// there is nothing to do without it.
    pub(super) fn ask_without(&self, origin: &Origin, off: &Off, task: Option<&str>) -> Option<String> {
        if !self.may_give_anywhere(origin) {
            return None;
        }
        self.off_shown(origin, off);
        self.picked(origin, task.unwrap_or(&off.title), Pick::nowhere("rules", "turned_off"));
        let words = &pack::of(self.lang_of_origin(origin)).work.system;
        let others = self.systems().is_some_and(|systems| systems.home_agent().agent.is_some());
        let Some(task) = task.map(str::trim).filter(|task| others && !task.is_empty()) else {
            return Some(fill(words.off, &[("system", &off.title)]));
        };
        let question = fill(words.off_ask, &[("system", &off.title)]);
        let waits = Pending {
            text: task.to_string(),
            thing: Some(off.id.clone()),
            act: origin.task.clone(),
            question: Some(question.clone()),
            ..Pending::default()
        };
        self.asked.ask_with(&origin.device, "", Kind::Off, waits);
        Some(question)
    }

    /// The words for a work that cannot go to a program because it is off; nothing is asked.
    pub(super) fn off_told(&self, origin: &Origin, off: &Off) -> Refusal {
        self.off_shown(origin, off);
        let words = &pack::of(self.lang_of_origin(origin)).work.system;
        Refusal::Said(fill(words.off, &[("system", &off.title)]))
    }

    /// The answer's line in the chat gets its button to the program's settings.
    fn off_shown(&self, origin: &Origin, off: &Off) {
        if let Some(chat) = self.chat() {
            chat.note_off(origin, &off.id);
        }
    }

    /// The answer to «… Сделать без него?»: a yes gives the task to the home's agent — into the task it was said in —,
    /// anything else leaves it.
    pub(super) async fn without_it(&self, origin: Origin, waited: Pending, yes: bool) -> Result<String, Refusal> {
        if !yes {
            return Ok(pack::of(self.lang_of_origin(&origin)).work.system.off_kept.to_string());
        }
        let more = More::by(Why::Named);
        let handed = match waited.act.as_deref() {
            Some(inside) => self.go_on_in(origin.clone(), inside, &waited.text, more).await?,
            None => self.give(origin.clone(), &waited.text, more)?,
        };
        let pick = match handed.began {
            true => Pick::new_task("rules", None).began(&handed.work.id),
            false => Pick::work("rules", &handed.work.id),
        };
        self.picked(&origin, &waited.text, pick.why("turned_off"));
        Ok(handed.said)
    }
}

#[cfg(test)]
#[path = "turned_off_tests.rs"]
mod tests;
