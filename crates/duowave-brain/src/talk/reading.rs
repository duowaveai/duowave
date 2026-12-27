//! One reading at the door (docs/plans/sense-decision-models.md, stage Б): the picture of the moment a phrase is said
//! in, and the questions of that phrase kept together, so that a decision model is asked them in one request.
//!
//! - **The picture** (Б1) is made once for a phrase by the talk layer, after the phrase's place is settled: the place,
//!   the device, the modes on there, the home's agent, the talk's last lines, and the device's picture of the works
//!   with the question open (`recent_in`). «Сам или агенту» takes its context from it, a reading its state.
//! - **A reading is planned at the door** (Б2), before anyone is asked: the questions that apply to the phrase now,
//!   each made by the part that asks it, with what a reading asks beside them. Nothing is sent by planning. A said
//!   phrase is planned by the switch, a phrase typed in the panel's chat where it enters our Thinking
//!   (`thinking/panel.rs`): it passes no switch.
//! - **One request.** The first part whose question reaches the decision model sends the reading, and every other
//!   part of the phrase waits for the same answer (`Reading::read`). The request goes on when a part stops waiting:
//!   one kind's deadline does not take the answer from the others.
//! - **The same question only.** A part gets a reading's answer when its question is the planned one, word for word
//!   (`Reading::covers`). So the parts ask the door's question itself (`Readings::planned`): «сам или агенту» takes
//!   its state, and the act on the works is asked as planned while the device's moment is the same for an act
//!   (`thinking::aim::at_door`: only the clock moved). A question that changed since the door (a work ended
//!   meanwhile, other options) is asked alone, as before stage Б.
//! - **Each phrase has its own** (talk/lanes.rs). Phrases written side by side, on one panel or on several, keep a
//!   reading each. A device's next spoken phrase takes the place of the spoken one before. A reading older than
//!   `FRESH_MS` answers nobody.
//! - **What the face is told** (Б5). An answer taken from a reading that «Чутьё» was sure of and left to the face —
//!   the phrase is no act on the works, or a new task apart from them — stands in the face's picture for that phrase
//!   (`Told`). The reader (talk/reader.rs) is not asked of those works again: their going alone no longer makes the
//!   phrase read. What a reading says beside the kinds' own questions is only written with the turn's line.

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::future::{BoxFuture, FutureExt, Shared};
use serde_json::{json, Value};

use crate::dialog::llm::decisions::Decided;
use crate::dialog::sense_decisions::{self, Asking, Extra};
use crate::sense::{Kind, Question};

use super::lanes::Lanes;
use super::layer::TalkLayer;
use super::origin::Origin;

/// How long a planned reading answers the questions of its phrase, ms.
pub const FRESH_MS: u64 = 10_000;
/// How many of a talk's last lines the picture has (the phrase often answers the line before it), and how long one
/// may be.
const LINES: usize = 3;
const LINE_CHARS: usize = 200;

/// The picture of the moment a phrase is said in (Б1).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picture {
    /// Where the phrase is said, in a few words.
    pub place: String,
    /// The device, and whether it has a screen.
    pub device: &'static str,
    /// The modes on at the device, by their names.
    pub modes: Vec<String>,
    /// The home's agent: its name, and whether it works on a computer.
    pub agent: Option<Value>,
    /// The talk's last lines, the oldest first.
    pub lines: Vec<String>,
    /// The works with their labels and states, the question open, the last phrases (`TalkLayer::recent_in`).
    pub recent: String,
    /// A question of ours open on the device, as it was asked.
    pub open: Option<String>,
}

impl Picture {
    /// As «сам или агенту» is given it: the talk's lines, the device, the agent, the device's picture.
    pub fn context(&self) -> Value {
        json!({ "lines": self.lines, "device": self.device, "agent": self.agent, "recent": self.recent })
    }
}

impl TalkLayer {
    /// The picture of the moment a phrase from `origin` is said in. `thread`: the chat its lines are read from, when
    /// it is not said inside a task. `speaker`: said to a speaker, with no screen.
    pub fn picture(&self, origin: &Origin, thread: Option<&str>, speaker: bool) -> Picture {
        let mut lines = Vec::new();
        if let Some(chat) = self.chat() {
            let mut said = match (origin.task.as_deref(), thread) {
                (Some(inside), _) => chat.lines_of_task(inside, None, LINES).unwrap_or_default(),
                (None, Some(thread)) => chat.lines(&[thread.to_string()], None, LINES).unwrap_or_default(),
                (None, None) => Vec::new(),
            };
            said.sort_by_key(|line| (line.at, line.id));
            lines = said
                .iter()
                .rev()
                .take(LINES)
                .rev()
                .map(|line| {
                    format!("{}: {}", line.who.as_str(), line.text).chars().take(LINE_CHARS).collect::<String>()
                })
                .collect();
        }
        let agent = self
            .systems()
            .and_then(|executor| executor.home_agent().agent)
            .map(|agent| json!({ "title": agent.title, "computer": agent.computer }));
        let talk = self.talk_of(origin);
        let recent = self.recent_in(&talk, &origin.device, super::recent::Reader::Sense);
        let open =
            self.asked.open_any(&origin.device).and_then(|question| {
                question.pending.as_ref().and_then(|pending| pending.question.clone()).or_else(|| {
                    self.works.get(&question.work).and_then(|work| work.question.map(|question| question.text))
                })
            });
        Picture {
            place: self.place_of(origin, &talk, speaker),
            device: if speaker { "a speaker without a screen" } else { "a computer with the panel" },
            modes: self.modes_on(&origin.device).iter().map(|mode| mode.name.to_string()).collect(),
            agent,
            lines,
            recent,
            open,
        }
    }

    /// Where a phrase is said, in a few words: a task, a project, a speaker's room, the home's chat; with the result
    /// its words point at.
    fn place_of(&self, origin: &Origin, talk: &crate::dialog::TalkOf, speaker: bool) -> String {
        use crate::dialog::TalkOf;
        let named = |title: Option<String>, what: &str| match title.filter(|title| !title.trim().is_empty()) {
            Some(title) => format!("{what} «{}»", title.chars().take(80).collect::<String>()),
            None => what.to_string(),
        };
        let mut place = match talk {
            TalkOf::Task(task) => {
                named(self.works().in_task(task).first().map(|work| work.title.clone()), "inside the task")
            }
            TalkOf::Project(thread) => named(
                self.chat().and_then(|chat| chat.known(Some(thread.as_str()))).map(|thread| thread.title),
                "the chat of the project",
            ),
            TalkOf::Device(_) if speaker => "a speaker in a room".to_string(),
            _ => sense_decisions::CHAT.to_string(),
        };
        if let Some(words) = origin.about.as_ref().and_then(|about| about.words.as_deref()) {
            let words: String = words.chars().take(120).collect();
            place.push_str(&format!(", pointing at a result: «{words}»"));
        }
        place
    }

    /// The readings planned for the phrases at the door.
    pub fn readings(&self) -> &Arc<Readings> {
        &self.readings
    }

    /// What a reading at the door was sure of in the phrase being answered, when «Чутьё» left that phrase to the face
    /// (Б5). `said`: the phrase's origin; none known — the device's latest phrase.
    pub fn read_now(&self, device: &str, said: Option<&Origin>) -> Option<Told> {
        let (lane, phrase) = self.answered(device, said)?;
        self.readings.told(lane).filter(|told| told.text == phrase.trim())
    }

    /// The works a reading at the door was sure this phrase does nothing to: the reader is not asked of them again
    /// (`wants_reading_but`). None sure — none.
    pub fn read_apart(&self, origin: &Origin, text: &str) -> Vec<String> {
        let told = self.readings.told(origin.lane()).filter(|told| told.text == text.trim());
        told.map(|told| told.works).unwrap_or_default()
    }
}

/// What a reading at the door was sure of about the works in a phrase «Чутьё» then left to the face (Б5).
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    /// The phrase it is of.
    pub text: String,
    /// `home`: no act on the works; `new`: a new task apart from them.
    pub act: String,
    pub p: f32,
    /// The works it was sure of, by their ids: those the question was asked with.
    pub works: Vec<String>,
}

/// A reading as it is planned at the door: the phrase, and what will be asked of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    pub turn: String,
    /// What the phrase's things are kept under (`Origin::lane`).
    pub lane: String,
    pub text: String,
    /// The questions of the kinds a decision model takes, each as its part asks it.
    pub questions: Vec<Question>,
    /// The one request they make, with what a reading asks beside them (`sense_decisions::reading`).
    pub asking: Asking,
}

/// What a decision model answered a reading. `decided` None: it failed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    /// The model that was asked, `<provider>/<model>`.
    pub model: Option<String>,
    pub decided: Option<Decided>,
    pub ms: u64,
}

impl Read {
    /// What it said to the questions a reading asks beside the kinds' own.
    pub fn extra(&self) -> Extra {
        self.decided.as_ref().map(sense_decisions::extra).unwrap_or_default()
    }
}

/// One phrase's reading: planned, then asked once.
pub struct Reading {
    pub planned: Planned,
    at: Instant,
    going: Mutex<Option<Shared<BoxFuture<'static, Arc<Read>>>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether two questions are the same one, whoever asks: the kind, the phrase, its language, its state, its options
/// and its device. What it is about in the journal and how long it may take are the asker's own.
fn same(planned: &Question, asked: &Question) -> bool {
    planned.kind == asked.kind
        && planned.text == asked.text
        && planned.lang == asked.lang
        && planned.options == asked.options
        && planned.device == asked.device
        && planned.state == asked.state
}

impl Reading {
    fn fresh(&self) -> bool {
        self.at.elapsed() < Duration::from_millis(FRESH_MS)
    }

    /// Whether the reading asks `question`: one of the planned ones, word for word, that a decision model takes. A
    /// phrase said inside a task is planned too, so that its part finds the question here as it was made at the door
    /// (`Readings::planned`), and the fast model alone is asked it: nobody waits for a reading with no answer to it
    /// (the owner's check of 25.12: 0.3 s each time, and «does not read» in the journal).
    pub fn covers(&self, question: &Question) -> bool {
        sense_decisions::takes(question) && self.planned.questions.iter().any(|planned| same(planned, question))
    }

    /// The planned question of a kind.
    pub fn question(&self, kind: Kind) -> Option<&Question> {
        self.planned.questions.iter().find(|question| question.kind == kind)
    }

    /// Whether the request went out.
    pub fn asked(&self) -> bool {
        lock(&self.going).is_some()
    }

    /// The answer, once it came.
    pub fn done(&self) -> Option<Arc<Read>> {
        lock(&self.going).as_ref().and_then(|going| going.peek().cloned())
    }

    /// The reading's answer: `ask` sends the one request when nobody did yet, and everyone waits for the same answer.
    /// The request goes on when a waiter stops waiting.
    pub async fn read<F>(&self, ask: impl FnOnce(&Planned) -> F) -> Arc<Read>
    where
        F: Future<Output = Read> + Send + 'static,
    {
        let going = {
            let mut going = lock(&self.going);
            match going.as_ref() {
                Some(going) => going.clone(),
                None => {
                    let asked = ask(&self.planned);
                    let shared = async move { Arc::new(asked.await) }.boxed().shared();
                    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                        runtime.spawn(shared.clone());
                    }
                    *going = Some(shared.clone());
                    shared
                }
            }
        };
        going.await
    }
}

/// The readings of the phrases being answered, each under its phrase's lane.
#[derive(Default)]
pub struct Readings {
    planned: Lanes<Arc<Reading>>,
    /// What the face is told of each phrase.
    told: Lanes<Told>,
}

impl Readings {
    /// A phrase's reading planned: it takes the place of the lane's one before.
    pub fn plan(&self, planned: Planned) -> Arc<Reading> {
        let reading = Arc::new(Reading { planned, at: Instant::now(), going: Mutex::new(None) });
        self.told.clear(&reading.planned.lane);
        self.planned.put(&reading.planned.lane, reading.clone());
        reading
    }

    /// The reading that has this question, word for word, whichever phrase it was planned for: the same question has
    /// the same answer. None: none was planned for its phrase, it is past its time, or the question changed since the
    /// door.
    pub fn of(&self, question: &Question) -> Option<Arc<Reading>> {
        self.planned.find(|reading| reading.fresh() && reading.covers(question))
    }

    /// The question of a kind planned for the lane's phrase, while its reading is fresh and the question is of these
    /// words: a part that asks the same phrase takes it as it was made at the door.
    pub fn planned(&self, lane: &str, kind: Kind, text: &str) -> Option<Question> {
        let reading = self.planned.get(lane).filter(|reading| reading.fresh())?;
        reading.question(kind).filter(|question| question.text.trim() == text.trim()).cloned()
    }

    /// The reading of a turn, while no later phrase took its place.
    pub fn of_turn(&self, turn: &str) -> Option<Arc<Reading>> {
        self.planned.find(|reading| reading.planned.turn == turn)
    }

    /// The lane's phrase goes to someone a reading is not for: the one before answers nobody any more.
    pub fn drop_of(&self, lane: &str) {
        self.planned.clear(lane);
        self.told.clear(lane);
    }

    /// The face is told this of the lane's phrase, until its next one.
    pub fn tell(&self, lane: &str, told: Told) {
        self.told.put(lane, told);
    }

    /// What the face is told of the lane's phrase.
    pub fn told(&self, lane: &str) -> Option<Told> {
        self.told.get(lane)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn question(kind: Kind, text: &str) -> Question {
        let mut question = Question::new(kind, text);
        question.device = Some("computer".into());
        question.lang = Some("en".into());
        question
    }

    fn planned(text: &str) -> Planned {
        Planned {
            turn: "t1".into(),
            lane: "computer".into(),
            text: text.into(),
            questions: vec![question(Kind::Screen, text), question(Kind::Agent, text)],
            asking: Asking { state: Vec::new(), questions: Vec::new() },
        }
    }

    /// A reading answers the question it planned, word for word, whoever asks and whatever it is about in the
    /// journal; a question that changed since the door, another phrase and another device get none.
    #[test]
    fn a_reading_is_for_the_planned_question_only() {
        let readings = Readings::default();
        readings.plan(planned("open the mail"));
        let mut asked = question(Kind::Agent, "open the mail");
        asked.about = Some("a-1".into());
        asked.deadline_ms = Some(4_000);
        assert!(readings.of(&asked).is_some(), "the journal's ref and the deadline are the asker's own");
        let mut changed = asked.clone();
        changed.state.data = json!({ "recent": "Going: [w3] «Hotels»" });
        assert!(readings.of(&changed).is_none(), "the state changed since the door");
        assert!(readings.of(&question(Kind::Agent, "close the mail")).is_none(), "another phrase");
        assert!(readings.of(&question(Kind::Act, "open the mail")).is_none(), "a kind that was not planned");
        let mut elsewhere = asked.clone();
        elsewhere.device = Some("kitchen".into());
        assert!(readings.of(&elsewhere).is_none(), "another device");
        assert_eq!(readings.planned("computer", Kind::Agent, " open the mail ").map(|q| q.kind), Some(Kind::Agent));
        assert!(readings.planned("computer", Kind::Agent, "something else").is_none());
        // The device's next phrase takes its place.
        readings.plan(planned("what time is it"));
        assert!(readings.of(&asked).is_none());
        assert!(readings.of_turn("t1").is_some());
        // What the face is told is of one phrase: the next one, planned or not, clears it.
        let told = Told { text: "what time is it".into(), act: "home".into(), p: 0.97, works: Vec::new() };
        readings.tell("computer", told.clone());
        assert_eq!(readings.told("computer"), Some(told.clone()));
        readings.plan(planned("and tomorrow"));
        assert_eq!(readings.told("computer"), None);
        readings.tell("computer", told);
        readings.drop_of("computer");
        assert!(readings.of_turn("t1").is_none() && readings.told("computer").is_none());
    }

    /// Phrases written side by side, on one panel or on several (all of them are the device `computer`): each has its own
    /// reading and its own word for the face, whatever is written or said after it.
    #[test]
    fn phrases_written_side_by_side_each_keep_their_reading() {
        let readings = Readings::default();
        let written = |turn: &str, text: &str| Planned { turn: turn.into(), lane: turn.into(), ..planned(text) };
        readings.plan(written("t1", "find a synthesizer"));
        let told = Told { text: "find a synthesizer".into(), act: "new".into(), p: 0.98, works: Vec::new() };
        readings.tell("t1", told);
        readings.plan(written("t2", "what time is it"));
        readings.plan(Planned { turn: "t3".into(), ..planned("stop") });
        for (turn, text) in [("t1", "find a synthesizer"), ("t2", "what time is it")] {
            let reading = readings.of(&question(Kind::Agent, text)).expect("its own reading");
            assert_eq!(reading.planned.turn, turn);
            assert!(readings.planned(turn, Kind::Agent, text).is_some());
            assert!(readings.of_turn(turn).is_some());
        }
        assert!(readings.planned("t2", Kind::Agent, "find a synthesizer").is_none(), "not another phrase's");
        assert_eq!(readings.told("t1").map(|told| told.act).as_deref(), Some("new"));
        assert!(readings.told("t2").is_none() && readings.told("computer").is_none());
        // One goes elsewhere: the others stay.
        readings.drop_of("t1");
        assert!(readings.of_turn("t1").is_none() && readings.told("t1").is_none() && readings.of_turn("t2").is_some());
    }

    /// The first asker sends the one request, the others wait for the same answer, and an asker that stops waiting
    /// does not take the answer from them.
    #[tokio::test]
    async fn a_reading_is_asked_once_and_goes_on_when_a_waiter_leaves() {
        let readings = Readings::default();
        let reading = readings.plan(planned("open the mail"));
        assert!(!reading.asked() && reading.done().is_none());
        let sent = Arc::new(AtomicUsize::new(0));
        let ask = |sent: Arc<AtomicUsize>| {
            move |_: &Planned| {
                sent.fetch_add(1, Ordering::SeqCst);
                async {
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    Read { model: Some("lab/fake-1".into()), decided: Some(Decided::default()), ms: 60 }
                }
            }
        };
        // The first waiter leaves before the answer.
        let left = tokio::time::timeout(Duration::from_millis(10), reading.read(ask(sent.clone()))).await;
        assert!(left.is_err() && reading.asked() && reading.done().is_none());
        let (one, two) = tokio::join!(reading.read(ask(sent.clone())), reading.read(ask(sent.clone())));
        assert_eq!(sent.load(Ordering::SeqCst), 1, "one request");
        assert!(Arc::ptr_eq(&one, &two) && one.decided.is_some());
        assert_eq!(reading.done().and_then(|read| read.model.clone()).as_deref(), Some("lab/fake-1"));
    }
}
