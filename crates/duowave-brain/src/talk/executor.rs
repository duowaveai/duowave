//! Who does a work (docs/plans/audio-interface.md, «Исполнитель»): the handles every executor has, and the messages
//! it sends the layer. The workshop is the first (talk/workshop.rs); an errands' agent or an app's long task
//! (src/tasks) takes its place beside it without the layer changing. An executor speaks to the layer only by its
//! messages, and a work it starts by itself goes through the same layer a tool's does (the fourth rule of «Задел на
//! несколько дел»).

use std::sync::Arc;

use futures::future::BoxFuture;

use super::origin::Origin;
use super::works::{End, Face, Work, WorkState};

/// What an executor is at, in a few words of the language pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    /// A local model starts before the work can begin.
    Starting,
    Thinking,
    Writing,
    Reading,
    Checking,
    Trying,
    Phrase,
    Docs,
    Journal,
}

/// A thing of the executor's began to be worked on: everything a record needs, for a run the layer did not start
/// (the panel's workshop, its «+»).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Began {
    pub target: String,
    /// The work the run belongs to, when the layer started it.
    pub work: Option<String>,
    pub face: Option<Face>,
    pub title: String,
    pub brief: String,
    pub origin: Origin,
}

/// What an executor tells the layer. A report goes by once and is not kept: the size of `Working` does not matter.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum Report {
    /// It works on a thing.
    Working(Began),
    /// A run on the thing ended: ready, not finished, failed, stopped, interrupted.
    /// `title`: the thing's name as its maker gave it (a draft's manifest), when it has one: the work takes it.
    Ended { target: String, state: WorkState, line: Option<String>, title: Option<String> },
    /// The person decided what becomes of the thing: on the desk, in the drafts.
    Decided { target: String, end: End },
    /// It took in what was added on the way: every note said so far was read.
    Read { target: String },
}

/// Where an executor reports: its name and the message.
pub type Reporter = Arc<dyn Fn(&'static str, Report) + Send + Sync>;

/// What a finished thing asks of the person before it goes on the desk: the gateway's, read from its manifest and its
/// install's plan, never the executor's words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// Settings it needs that nobody filled in yet: their titles («ключ Todoist»).
    pub needs: Vec<String>,
    /// Every one of them is a key (a secret): «Ждёт ключа», not «Ждёт настроек».
    pub needs_keys: bool,
    /// Hosts it will reach that it did not before.
    pub hosts: Vec<String>,
    /// Rights it asks for that it did not before, hosts apart.
    pub rights: Vec<String>,
    /// A right among them only the panel approves: money, deletion, outside, locks, camera, access.
    pub dangerous: bool,
    /// It is on the desk already: this is its new version.
    pub installed: bool,
    /// It would install now (its check passes).
    pub ready: bool,
    /// Its last run changed nothing: «ничего не поменялось», not «не доделано».
    pub unchanged: bool,
    /// Its last run ended because the model's thinking took its whole answer again: «не доделано», and why.
    pub overthought: bool,
    /// Its last run failed so: the model's error as the log has it (a key out of money, a key refused). The station
    /// names a plain cause in its «не получилось» (19.11: OpenAI's 429 «no credits» was only «подробности в пульте»).
    pub failure: Option<String>,
    /// What it can do, in its maker's words (a manifest's description): said before «Включить?» of an app.
    pub about: Option<String>,
}

/// What became of a thing put where the person said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Put {
    /// Open to try on in the panel (`open`), or the tile waits on the desk.
    Shown {
        open: bool,
    },
    /// On the desk; it waits for these settings to be filled in (the panel's window opened when `open`).
    OnDesk {
        needs: Vec<String>,
        open: bool,
    },
    /// Put in, but it did not turn on: the gateway's words why. It is not on the desk.
    Off {
        why: String,
    },
    /// Only the panel puts it there: the owner keeps the desk by voice off.
    Approve {
        open: bool,
    },
    /// Rights only the panel approves.
    Dangerous {
        open: bool,
    },
    Parked,
    Deleted,
    /// A work system's work, opened in the system itself: its command run on the computer it lives on.
    InSystem {
        system: String,
    },
    /// A work system that cannot show its works from here.
    NoOpen {
        system: String,
    },
}

/// Who put a thing on the desk by voice, for the audit: the device it was said to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByVoice {
    pub device: String,
    pub who: Option<String>,
    /// Said inside the home (`Origin::home`): only then is a «да» the consent to a new app's rights and sites.
    pub home: bool,
}

/// Why a thing cannot get a new version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closed {
    /// A built-in app or a catalog's: not changed, one's own copy of it may be — its title.
    BuiltIn(String),
    /// Why not, in words.
    Failed(String),
}

/// What a work began on: the executor's own id of the thing, and its title as people hear it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub target: String,
    pub title: String,
    /// Said before «Делаю»: where the thing's device is when it is not at hand now (docs/plans/turbo-devices.md).
    pub note: Option<String>,
}

/// What a background work came to (docs/plans/long-tools.md, point 3): the model's retelling in a sentence or two,
/// the rest of it for «подробнее», the result as it came, or why it failed. Only the executors without a desk have it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    pub summary: Option<String>,
    pub more: Option<String>,
    pub data: Option<String>,
    pub error: Option<String>,
    /// How far it came, by its doer's own word (`system::HowFar`).
    pub how_far: Option<super::system::HowFar>,
}

/// Whether an executor's thing is there, by its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// On the desk (installed).
    OnDesk,
    /// Only its draft is there: taken off the desk, or not put there.
    Draft,
    /// Neither: deleted.
    Gone,
    /// The executor cannot tell.
    Unknown,
}

pub trait Executor: Send + Sync {
    /// Its name in the records: `workshop`.
    fn name(&self) -> &'static str;
    /// The layer listens: once, when the executor joins it.
    fn listen(&self, reports: Reporter);
    /// Begins the work the record describes (its wish, face, title, origin, id) — a new thing, or with `target` a new
    /// version of that one; why not, in words, when it cannot.
    fn start(&self, work: &Work) -> Result<Started, String>;
    /// Adds words to the work going on («и ещё кнопку…»): it takes them in on its way. False when it is not at it.
    fn add(&self, work: &Work, text: &str) -> bool;
    /// Whether words said to the work can go into it at all — while it goes, or as its next version or follow-up —,
    /// asked before any are sent. False: the work is no place for words (a session its system only watches, the
    /// re-check of 11.12, N44), and a phrase about it goes where it would go without it. By default it takes them.
    fn takes_words(&self, _work: &Work) -> bool {
        true
    }
    /// Why the work takes none, for the person who said them in its own talk (`WorkSystem::why_no_words`).
    fn why_no_words(&self, _work: &Work) -> Option<String> {
        None
    }
    /// Whether words added to the going work now reach its doer at its next step, or wait for the end of its turn (a
    /// work system's agent that DuoWave cannot reach between its steps, М3 of docs/plans/continuous-talk-b9-fixes.md):
    /// the person's receipt says which. By default at the next step.
    fn reads_now(&self, _work: &Work) -> bool {
        true
    }
    /// The executor's own thing a person names that no work names (an app on the desk): its id and title.
    fn thing(&self, name: &str) -> Option<Started>;
    /// Gets an existing thing ready for a new version (a draft from the installed app). A built-in app is not
    /// changed: with `copy` one's own copy of it is made and opened instead.
    fn open<'a>(&'a self, target: &'a str, copy: bool) -> BoxFuture<'a, Result<Started, Closed>>;
    /// What it is at now on the work's thing; None when nothing goes on.
    fn status(&self, work: &Work) -> Option<Doing>;
    /// What was done, in the executor's last words.
    fn details(&self, work: &Work) -> Option<String>;
    /// What it does at this moment, in words for the person, with no number of the step (`path.rs`).
    fn says(&self, _work: &Work) -> Option<String> {
        None
    }
    /// What it does at this moment, by its kind (doing.rs): the one line of its task's row. None: it does not tell.
    fn does(&self, _work: &Work) -> Option<crate::door::Doing> {
        None
    }
    /// What the finished thing asks of the person before it goes on the desk.
    fn facts<'a>(&'a self, work: &'a Work) -> BoxFuture<'a, Facts>;
    /// Puts the finished thing where the person said: on the desk (by voice — `by`), to try on, into the drafts,
    /// away; why not, in words.
    fn put<'a>(&'a self, work: &'a Work, end: End, by: ByVoice) -> BoxFuture<'a, Result<Put, String>>;
    /// Stops the work; false when nothing went on.
    fn stop(&self, work: &Work) -> bool;
    /// Whether it can stop a work that goes: a work system DuoWave only watches does not let go of its own (a session of
    /// Claude Code begun by hand ends in its own window).
    fn stoppable(&self, _work: &Work) -> bool {
        true
    }
    /// Whether its «стоп» is taken only at the work's next step (`Can::stops_next`).
    fn stops_next(&self, _work: &Work) -> bool {
        false
    }
    /// Stops the work and waits for the word of whoever runs it: false — nothing to stop there, an error — why it did
    /// not stop, in its words (a work system's refusal, the hand check of 27.11). By default as `stop`.
    fn stop_waiting<'a>(&'a self, work: &'a Work) -> BoxFuture<'a, Result<bool, String>> {
        let stopped = self.stop(work);
        Box::pin(async move { Ok(stopped) })
    }
    /// Whether it is at the work's thing now; None when it cannot tell (the layer then believes the record).
    fn running(&self, _work: &Work) -> Option<bool> {
        None
    }
    /// Whether its thing of this id is there — the layer checks by the id, never by a name (TalkLayer::recheck).
    fn presence(&self, _target: &str) -> Presence {
        Presence::Unknown
    }
    /// What a background work came to: its retelling and its result («Готово» with a summary, ready.rs).
    fn told(&self, _work: &Work) -> Option<Told> {
        None
    }
    /// The person answered the question the work's own system asks (a permission): yes or no, by voice or by a tap.
    fn answer_question(&self, _work: &Work, _yes: bool) -> Result<(), NotAnswered> {
        Err(NotAnswered::Gone)
    }
    /// The person's reply to that question as it is (docs/plans/onboarding-computer.md, part I): an option of a
    /// choice, words. Yes and no go to `answer_question`; an executor whose questions are only yes or no takes nothing
    /// else.
    fn answer_reply(&self, work: &Work, reply: super::system::Reply) -> Result<(), NotAnswered> {
        match reply {
            super::system::Reply::Yes => self.answer_question(work, true),
            super::system::Reply::No => self.answer_question(work, false),
            _ => Err(NotAnswered::Gone),
        }
    }
    /// Who leads the work, as people hear it: a work system's title («Claude Code»); None — the executor itself.
    fn who(&self, _work: &Work) -> Option<String> {
        None
    }
    /// The same after «Передала …»: a system's own form when its title declines («агенту»), else its title.
    fn who_to(&self, work: &Work) -> Option<String> {
        self.who(work)
    }
    /// Who shows the work in its own window, by title: a work system that opens its works. None — nobody, and a card
    /// offers no «Открыть в …».
    fn opens(&self, _work: &Work) -> Option<String> {
        None
    }
    /// Another executor's work made or changed this thing and ended (an agent's at the bench, stage 3 of
    /// docs/plans/agent-first-decisions.md): the run on the thing ends so (`state`, with the agent's last words) and is
    /// checked as the executor's own run would be. What the thing came to: ready, not finished, failed, stopped, or
    /// done (put on the desk at once); None — nothing of it here.
    fn settle<'a>(
        &'a self,
        _target: &'a str,
        _state: WorkState,
        _said: Option<&'a str>,
    ) -> BoxFuture<'a, Option<WorkState>> {
        Box::pin(async { None })
    }
    /// After a stop cut the work (docs/plans/always-on.md, section 10): whether it goes on by itself in its own session,
    /// where it was, so nothing it did is done twice: an agent in a folder by `--resume`, an agent of its own by its
    /// session. False: it does not, and the layer asks the person or leaves it interrupted.
    fn resumes(&self, _work: &Work) -> bool {
        false
    }
    /// Whether it can pause the work going on and go on with it later in the same session (docs/plans/projects-board.md,
    /// §6, `Can.pause`): our runner's folder work, an agent that keeps its session. A work system run by hand cannot.
    fn pausable(&self, _work: &Work) -> bool {
        false
    }
    /// Pauses the work going on: its run is cut after the step it is in, its session kept. False: it did not.
    fn pause(&self, _work: &Work) -> bool {
        false
    }
    /// Whether a work whose run ended can go on as a new turn of itself with the person's words (docs/plans/
    /// continuous-talk-b9-fixes.md, layer 1): the run ended asking them, and their answer goes on in the same work by
    /// `go_on_saying`. False: words after its end begin a follow-up.
    fn goes_on_after(&self, _work: &Work) -> bool {
        false
    }
    /// Whether who does the work is there to go on with it now; an agent whose machine is still starting is not.
    fn here(&self, _work: &Work) -> bool {
        true
    }
    /// A paused work goes on where it was, in the same session and as the same work; why not, in words.
    fn go_on(&self, _work: &Work) -> Result<(), String> {
        Err("it cannot go on".into())
    }
    /// The same, with words for the agent: the answer to a question kept while it was paused (§4).
    fn go_on_saying(&self, work: &Work, _text: &str) -> Result<(), String> {
        self.go_on(work)
    }
}

/// Why an answer to a system's question was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAnswered {
    /// Nothing waits for it now.
    Gone,
    /// It is marked dangerous: only a tap approves it (D3 of docs/plans/work-systems.md).
    Dangerous,
}

/// The MCP servers' background tools as the talk asks them (src/mcp/talk_work.rs, a floor above): whether a paid run
/// goes on, and more of a finished work's answer.
pub trait Background: Send + Sync {
    /// The answer to «Запуск платный: … Запускать?»: what to say.
    fn answer_paid(&self, origin: super::origin::Origin, key: &str, yes: bool) -> String;
    /// More of a finished work's answer («подробнее»).
    fn more(&self, work: &super::works::Work) -> Option<String>;
}

/// An executor for the layer's tests (and the program's, feature `testing`): things by their ids — on the desk, as
/// drafts, or gone — and what it was asked.
#[cfg(any(test, feature = "testing"))]
pub mod fake {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    pub struct Shelf {
        /// The things by their ids: their titles and where they are.
        pub things: Mutex<HashMap<String, (String, Presence)>>,
        pub started: Mutex<Vec<String>>,
        /// Whether it is at a thing now, by its id; a thing not here — it cannot tell.
        pub at: Mutex<HashMap<String, bool>>,
    }

    impl Shelf {
        pub fn with(things: &[(&str, &str, Presence)]) -> Arc<Shelf> {
            let shelf = Shelf::default();
            for (id, title, presence) in things {
                shelf.put(id, title, *presence);
            }
            Arc::new(shelf)
        }

        pub fn put(&self, id: &str, title: &str, presence: Presence) {
            self.things.lock().unwrap().insert(id.to_string(), (title.to_string(), presence));
        }
    }

    impl Executor for Shelf {
        fn name(&self) -> &'static str {
            "workshop"
        }
        fn listen(&self, _reports: Reporter) {}
        fn start(&self, work: &Work) -> Result<Started, String> {
            self.started.lock().unwrap().push(work.brief.clone());
            let target = work.target.clone().unwrap_or_else(|| format!("thing-{}", work.id));
            self.put(&target, &work.title, Presence::Draft);
            Ok(Started { target, title: work.title.clone(), note: None })
        }
        fn add(&self, _work: &Work, _text: &str) -> bool {
            false
        }
        /// By the id, then by the name, as the workshop finds its own.
        fn thing(&self, name: &str) -> Option<Started> {
            let things = self.things.lock().unwrap();
            let id = name.trim().trim_start_matches('[').trim_end_matches(']');
            let alive = |presence: &Presence| *presence != Presence::Gone;
            if let Some((title, _)) = things.get(id).filter(|(_, presence)| alive(presence)) {
                return Some(Started { target: id.to_string(), title: title.clone(), note: None });
            }
            let wanted = crate::talk::work_tools::stems(name);
            things
                .iter()
                .find(|(_, (title, presence))| {
                    alive(presence) && crate::talk::work_tools::alike(&crate::talk::work_tools::stems(title), &wanted)
                })
                .map(|(id, (title, _))| Started { target: id.clone(), title: title.clone(), note: None })
        }
        fn open<'a>(&'a self, target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
            Box::pin(async move { Ok(Started { target: target.to_string(), title: target.to_string(), note: None }) })
        }
        fn status(&self, _work: &Work) -> Option<Doing> {
            None
        }
        fn details(&self, _work: &Work) -> Option<String> {
            None
        }
        fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
            Box::pin(async { Facts::default() })
        }
        fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
            Box::pin(async { Ok(Put::Parked) })
        }
        fn stop(&self, _work: &Work) -> bool {
            false
        }
        fn presence(&self, target: &str) -> Presence {
            self.things.lock().unwrap().get(target).map_or(Presence::Gone, |(_, presence)| *presence)
        }
        fn running(&self, work: &Work) -> Option<bool> {
            self.at.lock().unwrap().get(work.target.as_deref()?).copied()
        }
    }
}
