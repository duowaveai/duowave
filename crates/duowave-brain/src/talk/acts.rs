//! «Записи работ» as the one path of an act on a work (docs/plans/continuous-talk-b9.md, step 1): the acts «Чутьё»
//! names (`sense::Act`) are done here and nowhere else — by the words, the small model, the face's works tools, the
//! doer, a button alike.
//!
//! - **The moment** of a device (`moment`): its works going, held, queued or asking — begun there or last spoken to
//!   there, never a work outside only watched here —, what each can take, and our voice and turn as the audio side
//!   tells them.
//! - **Each act is checked against the work's state** (rule 1 of Б9): a resume only of a held work, a cancel only of
//!   one not ended, words only to one that takes them. A refusal is the pack's words, said.
//! - **A stop by meaning holds** (rule 2): `pause` where the executor keeps the session (talk/pause.rs), else it ends
//!   the work as a stop always did.
//! - **Every act is one event** (rule 4): `work.acted`, with who decided it.

use crate::course::{self, kinds, Event, How};
use crate::sense::{Act, Moment, Now, StepNow, WorkNow};
use crate::utils::time::now_ms;

use super::focus::Spot;
use super::layer::TalkLayer;
use super::origin::Origin;
use super::pack::{self, fill};
use super::plans::EntryState;
use super::windows::Channel;
use super::work_tools::Refusal;
use super::works::{Work, WorkResult, WorkState};

/// A work's line in the moment at most.
const LINE_CHARS: usize = 120;

/// Who decided an act: written with it (rule 4 of Б9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActBy {
    /// «Чутьё»'s words.
    Words,
    /// «Чутьё»'s small model.
    Small,
    /// The act model on the seat «Чутьё» (the reader, talk/reader.rs): a phrase the words left open (М1 of
    /// docs/plans/continuous-talk-b9-fixes.md).
    Reader,
    /// The face, by its works tools.
    Face,
    /// The work's own doer: the screen's planner stopped at a person's words.
    Doer,
    /// The person took the mouse from a screen work (ScreenWave, docs/plans/screenwave-look.md, decision 2): its doer
    /// saw it and held the work, one pause with a «стоп»'s.
    Mouse,
    /// A button of the panel, or the island's «Стоп» of a screen work.
    Button,
    /// Escape pressed twice while a screen work acts or asks (ScreenWave, docs/plans/screenwave-look.md, decision 8).
    Escape,
    /// The work reached a limit of its rights: a screen work's acts or minutes (fix 28 of
    /// docs/plans/continuous-talk-b9-fixes.md).
    Limit,
    /// A screen work's session with Dexter ended with no sign of the person's mouse (fix 24): held to go on.
    Session,
}

impl ActBy {
    pub fn as_str(self) -> &'static str {
        match self {
            ActBy::Words => "words",
            ActBy::Small => "small",
            ActBy::Reader => "reader",
            ActBy::Face => "face",
            ActBy::Doer => "doer",
            ActBy::Mouse => "mouse",
            ActBy::Button => "button",
            ActBy::Escape => "escape",
            ActBy::Limit => "limit",
            ActBy::Session => "session",
        }
    }

    /// DuoWave saw it, nobody said it to the work: its doer held it — at the person's words, or for their mouse —, it
    /// reached a limit, or its session ended.
    fn seen(self) -> bool {
        matches!(self, ActBy::Doer | ActBy::Mouse | ActBy::Limit | ActBy::Session)
    }
}

impl TalkLayer {
    /// The works a phrase said here may act on, as the moment shows them. Inside a task it is that task's run, talked
    /// about now, and no other: «какую?» has nothing to choose from (docs/plans/task-threads.md, section 4). With none,
    /// typed words act on nothing there, and words said aloud act on the device's works (talk/focus.rs): going, held,
    /// queued; begun there or last spoken to there, of its context, and in a project's chat of that project. A work
    /// outside, only watched here (a Claude Code session), is not ours to act on (the owner's check 70 of 19.12).
    fn works_of(&self, at: Spot<'_>) -> Vec<WorkNow> {
        if let Some(live) = at.task.and_then(|task| self.live_of_task(task)) {
            return vec![self.work_now_at(at.device, &live, true, Some(0))];
        }
        if at.task.is_some() && at.channel == Channel::Typed {
            return Vec::new();
        }
        let mut works: Vec<Work> =
            self.context_at(at, now_ms(), |work| !work.ended()).into_iter().map(|(work, _)| work).collect();
        works.retain(|work| !work.ended());
        works.sort_by_key(|work| work.started_at);
        works.iter().map(|work| self.work_now(at.device, at.channel, work)).collect()
    }

    /// A work as the moment shows it to a phrase of this channel: when the device talked about it, and whether that
    /// is near (layer 2 of docs/plans/continuous-talk-b9-fixes.md).
    pub fn work_now(&self, device: &str, channel: Channel, work: &Work) -> WorkNow {
        let ago = self.talked_at(device, work).map(|at| now_ms().saturating_sub(at));
        self.work_now_at(device, work, super::focus::near_of(ago, channel), ago)
    }

    /// A work as the moment shows it, talked about `ago` ms before (near or not).
    pub(super) fn work_now_at(&self, device: &str, work: &Work, near: bool, ago: Option<u64>) -> WorkNow {
        let executor = self.executor(&work.executor);
        let now = if work.state.paused() {
            Now::Held
        } else if work.state.queued() {
            Now::Queued
        } else if work.question.is_some() {
            Now::Asking
        } else {
            Now::Going
        };
        let holds = work.going() && executor.as_ref().is_some_and(|executor| executor.pausable(work));
        let takes = executor.as_ref().is_some_and(|executor| executor.takes_words(work));
        let line = executor
            .as_ref()
            .filter(|_| work.going())
            .and_then(|executor| executor.details(work))
            .map(|line| super::plans::clean(&line, LINE_CHARS))
            .filter(|line| !line.is_empty());
        let steps = work
            .plan
            .as_ref()
            .map(|plan| {
                plan.entries
                    .iter()
                    .enumerate()
                    .map(|(at, entry)| StepNow {
                        n: entry.n.unwrap_or(at as u32 + 1),
                        text: entry.text.clone(),
                        done: entry.state == EntryState::Done,
                        yours: entry.yours,
                    })
                    .collect()
            })
            .unwrap_or_default();
        WorkNow {
            id: work.id.clone(),
            label: self.label_of(device, work),
            title: work.title.clone(),
            now,
            holds,
            takes,
            line,
            step: None,
            steps,
            near,
            ago: ago.map(|ago| ago / 1000),
        }
    }

    /// The moment of a phrase (step 1 of Б9): the works it may act on, a question of ours open on its device, and what
    /// the audio side tells of our voice and a turn.
    pub fn moment<'a>(&self, at: impl Into<Spot<'a>>, speaking: bool, thinking: bool) -> Moment {
        let at = at.into();
        Moment {
            speaking,
            thinking,
            // A question waits, or an offer is kept (open or past its time): a bare «да» is its answer, never a nod.
            asked: self.asked.open_any(at.device).is_some() || self.asked.offer_now(at.device).is_some(),
            works: self.works_of(at),
        }
    }

    /// One phrase, one act (М1 of docs/plans/continuous-talk-b9-fixes.md, fix 14 of the recheck of 21.12: «Продолжай.»
    /// resumed a held work by the words while «Чутьё»'s `agent` began a new work going on with an ended one). Each
    /// decider that acts on a phrase — the act on a work (`thinking/aim.rs`, the reader), the hand-over to the agent
    /// (`first.rs`) — claims the phrase's turn first; the first claim stands, and a later decider of the same turn leaves
    /// it. True: this decider acts (it claimed the turn now, or had it). A turn none can name (`""`) is never held back.
    /// `lane`: the phrase's (`Origin::lane`): one written meanwhile claims its own, and takes nothing from this one.
    pub fn claim(&self, lane: &str, turn: &str, by: &'static str) -> bool {
        if turn.is_empty() {
            return true;
        }
        let taken = self.claims.with(lane, |claim| match claim {
            Some((claimed, who)) if claimed == turn && *who != by => (None, Some(*who)),
            _ => (Some((turn.to_string(), by)), None),
        });
        if let Some(who) = taken {
            tracing::info!(target: "talk", "{lane}: the phrase of {turn} was acted on by {who}, {by} leaves it");
        }
        taken.is_none()
    }

    /// «Какую?» of the works an act fits, asked by the code (М1, fix 15 of the recheck of 21.12: «Stop.» with two
    /// works being made held the second without asking): the question waits with the act, and the answer («вторую»)
    /// does it to the work chosen (`ready.rs`, `Kind::Which`). The line to say; None — none of the works stands.
    pub fn ask_which(&self, origin: &Origin, ids: &[String], act: Act, text: &str) -> Option<String> {
        let works: Vec<Work> = ids.iter().filter_map(|id| self.works.get(id)).collect();
        if works.is_empty() {
            return None;
        }
        // The answer does the act by its name in the face's `work_do`; words for a work go as `add` does them.
        let name = match act {
            Act::Add | Act::Correct | Act::Insert => "add",
            act => act.as_str(),
        };
        let words = (name == "add").then_some(text);
        Some(self.which(origin, &works, name, words).for_person(pack::of(self.lang(&origin.device))))
    }

    /// Whether a phrase's turn was claimed by an act already (`claim`), and by whom.
    pub fn claimed(&self, lane: &str, turn: &str) -> Option<&'static str> {
        self.claims.get(lane).filter(|(claimed, _)| claimed == turn).map(|(_, by)| by)
    }

    /// Does an act to a work: the one path (step 1 of Б9). Checked against the work's state, done, and written as
    /// `work.acted`; the line the person hears. `text` — the person's words, for `add` and `correct`.
    pub async fn apply(
        &self,
        origin: &Origin,
        act: Act,
        work: &Work,
        text: &str,
        by: ActBy,
    ) -> Result<String, Refusal> {
        let lang = self.lang_of_origin(origin);
        let say = &pack::of(lang).work.say;
        let who = origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into());
        let title = self.works.name_of_task(work);
        let label = self.label_of(&origin.device, work);
        let from = work.state;
        // A stop by meaning holds where the work can be held, and ends it where it cannot (rule 2 of Б9). Said to a work
        // held already, it ends it: a second stop never says the state again, and words of stopping never go on with
        // it (fix 8 of the recheck of 21.12: «Останови» said «На паузе» again, «Останови работу» resumed the work).
        let act = match act {
            Act::Pause if work.going() && !self.can_pause(work) => Act::Cancel,
            Act::Pause if work.state.paused() => Act::Cancel,
            act => act,
        };
        let said = match act {
            Act::Pause if work.ended() => return Err(Refusal::Said(fill(say.not_going, &[("title", &title)]))),
            // «На паузе: …», not «Остановлено»: a held work goes on by «продолжай» (variant А of 20.12).
            Act::Pause => {
                self.pause_work(&work.id, &who, false).map_err(Refusal::Said)?;
                fill(say.held, &[("title", &title)])
            }
            Act::Resume | Act::Correct if work.state.paused() => {
                let words = Some(text.trim()).filter(|words| act == Act::Correct && !words.is_empty());
                let now = self.resume_work_saying(&work.id, &who, words).map_err(Refusal::Said)?;
                // Its agent is away: it is told so, not «Продолжаю».
                match super::pause::stands_line(&now) {
                    Some(line) => format!("{title}. {line}."),
                    None => fill(say.resumed, &[("title", &title)]),
                }
            }
            Act::Resume if work.ended() => return Err(Refusal::Said(fill(say.not_going, &[("title", &title)]))),
            Act::Resume => return Err(Refusal::Said(fill(say.going_already, &[("title", &title)]))),
            Act::Add | Act::Correct | Act::Insert => self.add(origin.clone(), text, Some(&label), false).await?,
            // Its run is over and only its question waits: the question is let go, and the work ends stopped.
            Act::Cancel if work.ended() && TalkLayer::waits_for_person(work) => {
                self.let_question_go(work, &who);
                fill(say.cancelled, &[("title", &title)])
            }
            Act::Cancel if work.ended() => return Err(Refusal::Said(fill(say.not_going, &[("title", &title)]))),
            Act::Cancel if work.state.paused() => {
                self.end_held(work, &who);
                fill(say.cancelled, &[("title", &title)])
            }
            Act::Cancel => {
                self.act_on_work(origin, "stop", work.clone()).await?;
                fill(say.cancelled, &[("title", &title)])
            }
            Act::Status if !work.going() => self.stands_line(origin, work, &title, say).await,
            Act::Status => self.act_on_work(origin, "status", work.clone()).await?,
            Act::Home | Act::Quiet | Act::NotUs | Act::Nod | Act::New | Act::Empty => {
                return Err(Refusal::UnknownAction)
            }
        };
        let to = self.works.get(&work.id).map_or(from, |work| work.state);
        self.acted(origin, work, act, from, to, text, by);
        Ok(said)
    }

    /// The doer held its work (the screen's planner at the person's words, Б9 step 1; the screen's doer when the person
    /// took the mouse, ScreenWave): held as a person's pause holds it, the doer's words for the person as its line —
    /// said where the person talks (`held`) —, and `work.acted` by `by` (`Doer` or `Mouse`).
    pub fn held_by_doer(&self, id: &str, said: Option<&str>, by: ActBy) -> Result<Work, String> {
        let work = self.works.get(id).ok_or_else(|| crate::tr!(services::there_is_no_such))?;
        let held = self.pause_work(id, course::DUOWAVE, false)?;
        let lang = self.lang_of_work(&held);
        let line = said
            .map(str::trim)
            .filter(|said| !said.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| fill(pack::of(lang).work.say.held, &[("title", &self.works.name_of_task(&held))]));
        let held = self
            .works
            .update(id, |work| {
                work.result = Some(WorkResult { line, ..WorkResult::default() });
                work.said_at = None;
            })
            .unwrap_or(held);
        self.told(&held, "held");
        self.acted(&held.origin.clone(), &work, Act::Pause, work.state, held.state, "", by);
        Ok(held)
    }

    /// A held work cancelled: it ends stopped, and its executor lets go of what it kept to go on.
    pub(super) fn end_held(&self, work: &Work, who: &str) {
        let from = work.paused_from.clone().unwrap_or_default();
        let Some(ended) = self.works.update(&work.id, |work| {
            work.state = WorkState::Stopped;
            work.paused_from = None;
            // What its doer said as it was held is not what it came to.
            work.result = None;
        }) else {
            return;
        };
        if let Some(executor) = self.executor(&work.executor) {
            executor.stop(work);
        }
        self.state_said(&ended, who, "cancelled", &from);
        self.told(&ended, "stopped");
    }

    /// An ended work whose question nobody will answer: it ends anew, stopped, and asks nothing (finding 61 of the hand
    /// checks of 28.12: a task the person did not need stood in «Ждёт вас» with no way to take it off).
    pub(super) fn let_question_go(&self, work: &Work, who: &str) {
        self.asked.forget(&work.id);
        let ended = self.works.update(&work.id, |work| {
            work.state = WorkState::Stopped;
            // Its end is this one: the screens hear it (`first_end`).
            work.ended_at = None;
            if let Some(result) = work.result.as_mut() {
                result.before_stop = true;
            }
        });
        let Some(ended) = ended else { return };
        if let Some(executor) = self.executor(&work.executor) {
            executor.stop(work);
        }
        if let (Some(chat), Some(ask)) = (self.chat(), work.question.as_ref().and_then(super::gates::ask_of)) {
            chat.sheet_ended(&work.id, ask, super::sheet::Word::None, None);
        }
        self.state_said(&ended, who, "cancelled", work.state.as_str());
        self.told(&ended, "stopped");
    }

    /// A button of the panel did an act its own way (the board's pause and resume, the works' «Стоп»): `work.acted` by
    /// the button, when the work's state changed (rule 4 of Б9). `before`: the work as it was.
    pub fn button_acted(&self, origin: &Origin, before: &Work, act: Act) {
        self.acted_by(origin, before, act, "", ActBy::Button);
    }

    /// An act done outside these acts' path — a button of the panel, the island's «Стоп» or Escape of a screen work,
    /// its limit, its planner's own stop —: `work.acted` by `by`, when the work's state changed (rule 4 of Б9; fix 27 of
    /// docs/plans/continuous-talk-b9-fixes.md: every way a screen work ends names its cause). `before`: the work as it
    /// was; `text`: words that came with it.
    pub fn acted_by(&self, origin: &Origin, before: &Work, act: Act, text: &str, by: ActBy) {
        let to = self.works.get(&before.id).map_or(before.state, |work| work.state);
        if to != before.state {
            self.acted(origin, before, act, before.state, to, text, by);
        }
    }

    /// `work.acted`: an act done through «записи работ» (rule 4 of Б9).
    #[allow(clippy::too_many_arguments)]
    fn acted(&self, origin: &Origin, work: &Work, act: Act, from: WorkState, to: WorkState, text: &str, by: ActBy) {
        tracing::info!(target: "talk", "work {}: {} by {} ({} → {})", work.id, act.as_str(), by.as_str(),
            from.as_str(), to.as_str());
        // The person acted on it from that device: it is talked about there now (the focus, talk/focus.rs). Not when
        // its doer held it, at their words or for their mouse: nothing was said to the work then.
        if !by.seen() {
            self.talked(&origin.device, &work.id);
        }
        let Some(db) = self.works.db() else { return };
        let who = origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into());
        let how = if by.seen() { How::Seen } else { How::Said };
        let event = Event::new(work.course.clone().unwrap_or_else(|| course::NONE.into()), kinds::WORK_ACTED, who, how)
            .work(work.id.clone())
            .text(text.chars().take(200).collect::<String>())
            .data(serde_json::json!({
                "act": act.as_str(),
                "from": from.as_str(),
                "to": to.as_str(),
                "by": by.as_str(),
                "device": origin.device,
                "lang": self.lang_of_origin(origin),
                "at": now_ms(),
            }));
        db.course().write(event);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::{Arc, Mutex};

    use futures::future::BoxFuture;

    use super::super::executor::{ByVoice, Closed, Doing, Executor, Facts, Put, Report, Reporter, Started};
    use super::super::origin::{Activator, Origin};
    use super::super::works::End;
    use super::super::works::NewWork;
    use super::*;
    use crate::core::events::EventBus;

    /// An executor that keeps its session: it holds a work and goes on with it. The screen's talk tests use it too.
    #[derive(Default)]
    pub(in crate::talk) struct Keeper {
        /// It cannot hold a work: a stop ends it.
        pub(in crate::talk) stiff: bool,
        pub(in crate::talk) paused: Mutex<Vec<String>>,
        pub(in crate::talk) went_on: Mutex<Vec<(String, Option<String>)>>,
        pub(in crate::talk) stopped: Mutex<Vec<String>>,
        /// The words given to its works on the way.
        pub(in crate::talk) added: Mutex<Vec<String>>,
        /// It cannot go on with a held work now, and says why (the screen's one mouse).
        pub(in crate::talk) busy: Option<String>,
        pub(in crate::talk) reports: Mutex<Option<Reporter>>,
    }

    impl Executor for Keeper {
        fn name(&self) -> &'static str {
            "keeper"
        }
        fn listen(&self, reports: Reporter) {
            *self.reports.lock().unwrap() = Some(reports);
        }
        fn start(&self, work: &Work) -> Result<Started, String> {
            Ok(Started { target: format!("t{}", work.id), title: work.title.clone(), note: None })
        }
        fn add(&self, _work: &Work, text: &str) -> bool {
            self.added.lock().unwrap().push(text.to_string());
            true
        }
        fn thing(&self, _name: &str) -> Option<Started> {
            None
        }
        fn open<'a>(&'a self, _target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
            Box::pin(async { Err(Closed::Failed("no".into())) })
        }
        fn status(&self, _work: &Work) -> Option<Doing> {
            Some(Doing::Thinking)
        }
        fn details(&self, _work: &Work) -> Option<String> {
            Some("Открываю письмо".into())
        }
        fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
            Box::pin(async { Facts::default() })
        }
        fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
            Box::pin(async { Ok(Put::Shown { open: false }) })
        }
        fn stop(&self, work: &Work) -> bool {
            self.stopped.lock().unwrap().push(work.id.clone());
            if let (Some(reports), Some(target)) = (self.reports.lock().unwrap().clone(), work.target.clone()) {
                reports("keeper", Report::Ended { target, state: WorkState::Stopped, line: None, title: None });
            }
            true
        }
        fn pausable(&self, work: &Work) -> bool {
            !self.stiff && work.going()
        }
        fn pause(&self, work: &Work) -> bool {
            self.paused.lock().unwrap().push(work.id.clone());
            true
        }
        fn go_on(&self, work: &Work) -> Result<(), String> {
            if let Some(busy) = &self.busy {
                return Err(busy.clone());
            }
            self.went_on.lock().unwrap().push((work.id.clone(), None));
            Ok(())
        }
        fn go_on_saying(&self, work: &Work, text: &str) -> Result<(), String> {
            if let Some(busy) = &self.busy {
                return Err(busy.clone());
            }
            self.went_on.lock().unwrap().push((work.id.clone(), Some(text.to_string())));
            Ok(())
        }
    }

    pub(in crate::talk) fn layer() -> (Arc<TalkLayer>, Arc<Keeper>) {
        layer_with(Keeper::default())
    }

    pub(in crate::talk) fn layer_with(keeper: Keeper) -> (Arc<TalkLayer>, Arc<Keeper>) {
        let layer = TalkLayer::new(None, EventBus::new());
        let keeper = Arc::new(keeper);
        layer.add_executor(keeper.clone());
        (layer, keeper)
    }

    pub(in crate::talk) fn going(layer: &TalkLayer, title: &str) -> Work {
        let work = layer.works.create(NewWork {
            kind: super::super::works::TASK,
            face: None,
            executor: "keeper".into(),
            target: None,
            title: title.into(),
            brief: title.into(),
            origin: Origin::computer(Activator::Button),
            again: false,
        });
        layer
            .works
            .update(&work.id, |work| {
                work.state = WorkState::Working;
                work.target = Some(format!("t{}", work.id));
            })
            .unwrap()
    }

    pub(in crate::talk) fn voice() -> Origin {
        Origin::computer(Activator::Button)
    }

    #[test]
    fn a_stop_holds_a_work_and_a_resume_goes_on_with_it() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Письмо Ане");
        let said = futures::executor::block_on(layer.apply(&voice(), Act::Pause, &work, "стоп", ActBy::Words));
        assert_eq!(said.unwrap(), "На паузе: Письмо Ане.", "a hold, not a stop (variant А of 20.12)");
        let held = layer.works.get(&work.id).unwrap();
        assert_eq!(held.state, WorkState::Paused, "held, not ended");
        assert_eq!(*keeper.paused.lock().unwrap(), std::slice::from_ref(&work.id));
        let moment = layer.moment(&voice(), false, false);
        assert_eq!(moment.works.len(), 1);
        assert_eq!(moment.works[0].now, Now::Held);
        let said = futures::executor::block_on(layer.apply(&voice(), Act::Resume, &held, "продолжай", ActBy::Words));
        assert_eq!(said.unwrap(), "Продолжаю: Письмо Ане.");
        assert_eq!(layer.works.get(&work.id).unwrap().state, WorkState::Working);
        assert_eq!(*keeper.went_on.lock().unwrap(), [(work.id.clone(), None)]);
    }

    /// Finding 61 of the hand checks of 28.12: an agent's turn ended with its question open, the person did not need the
    /// task, and nothing took it off «Ждёт вас».
    #[test]
    fn an_ended_work_that_still_asks_is_cancelled() {
        use super::super::asked::Kind;
        let (layer, _keeper) = layer();
        let work = going(&layer, "Билеты в Самуи");
        let ended = layer.works.update(&work.id, |work| work.state = WorkState::Done).unwrap();
        assert!(!layer.can_stop(&ended), "ended and asks nothing: nothing to cancel");
        let asks = layer
            .works
            .update(&work.id, |work| {
                work.question =
                    Some(super::super::works::Question::new("Из какого города?".into(), u64::MAX, Kind::Question));
            })
            .unwrap();
        assert!(layer.can_stop(&asks));
        assert_eq!(layer.waiting().len(), 1);
        let said = futures::executor::block_on(layer.act_by_button(&voice(), "stop", &work.id));
        assert!(said.unwrap().contains("Билеты в Самуи"));
        let now = layer.works.get(&work.id).unwrap();
        assert_eq!((now.state, now.question.is_none()), (WorkState::Stopped, true));
        assert!(layer.waiting().is_empty() && !layer.can_stop(&now));
    }

    /// «Как там?» of a work not going says its state, never «готово» (layer 1 of docs/plans/continuous-talk-b9-fixes.md;
    /// 20.12: «…: готово.» for a work held at step 1 of 3).
    #[test]
    fn the_status_of_a_work_not_going_is_its_state() {
        use super::super::plans::{EntryState, PlanEntry, PlanFrom};
        let (layer, _keeper) = layer();
        let work = going(&layer, "Письмо Ане");
        let entries = vec![
            PlanEntry::new("Открыть почту", EntryState::Done),
            PlanEntry::new("Написать письмо", EntryState::Working),
            PlanEntry::new("Отправить", EntryState::Pending),
        ];
        layer.plan_set(&work.id, entries, None, PlanFrom::Tool).unwrap();
        let say = &pack::of(crate::memory::text::Lang::Ru).work.say;
        let line = |state: WorkState| {
            let work = layer.works.update(&work.id, |work| work.state = state).unwrap();
            super::super::work_tools::state_line(&work, "Письмо Ане", say)
        };
        assert_eq!(line(WorkState::Paused), "Письмо Ане: на паузе, сделано 1 из 3.");
        assert_eq!(line(WorkState::Stopped), "Остановлено: Письмо Ане.");
        assert_eq!(line(WorkState::Interrupted), "Письмо Ане: работа прервалась.");
        for state in
            [WorkState::Paused, WorkState::Stopped, WorkState::Failed, WorkState::Interrupted, WorkState::Unfinished]
        {
            assert!(!line(state).to_lowercase().contains("готово"), "{state:?}: {}", line(state));
        }
        assert!(line(WorkState::Done).contains("готово"), "a done work is done");
    }

    /// docs/plans/voiced-results.md, rule 5: «Что там с борщом?» about a finished work is answered with what came of
    /// it (it was «Рецепт борща: готово.»), and, heard, it is not told once more.
    #[test]
    fn the_status_of_a_finished_work_is_what_came_of_it() {
        let (layer, _keeper) = layer();
        let work = going(&layer, "Рецепт борща");
        let done = |summary: Option<&str>| {
            layer
                .works
                .update(&work.id, |work| {
                    work.state = WorkState::Done;
                    work.said_at = None;
                    work.result = Some(super::super::works::WorkResult {
                        line: "Рецепт борща: готово.".into(),
                        summary: summary.map(str::to_string),
                        ..Default::default()
                    });
                })
                .unwrap()
        };
        let asked = |work: &Work| {
            let origin = voice();
            let status = layer.apply(&origin, Act::Status, work, "что там с борщом?", ActBy::Words);
            futures::executor::block_on(status).unwrap()
        };
        let said = asked(&done(Some("Свёкла, капуста и полтора часа на плите.")));
        assert!(said.contains("полтора часа") && said.contains("Рецепт борща"), "{said}");
        assert!(layer.works.get(&work.id).unwrap().said_at.is_some(), "heard: not told once more");
        let said = asked(&done(None));
        assert!(said.to_lowercase().contains("готово"), "nothing kept: its state, {said}");
    }

    /// A hold not taken back ends by itself after `HELD_FOR` (variant А of 20.12): stopped, its executor let go, and
    /// nothing said. A project's hold is the project's to take back: it stays.
    #[test]
    fn a_hold_not_taken_back_ends_by_itself() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Письмо Ане");
        futures::executor::block_on(layer.apply(&voice(), Act::Pause, &work, "стоп", ActBy::Words)).unwrap();
        let project = going(&layer, "Отчёт");
        layer.pause_work(&project.id, "person-admin", true).unwrap();
        layer.settle_at(now_ms() + super::super::pause::HELD_FOR / 2);
        assert_eq!(layer.works.get(&work.id).unwrap().state, WorkState::Paused, "still held");
        layer.settle_at(now_ms() + super::super::pause::HELD_FOR + 1_000);
        let ended = layer.works.get(&work.id).unwrap();
        assert_eq!(ended.state, WorkState::Stopped, "held too long: ended");
        assert!(ended.paused_from.is_none());
        assert!(keeper.stopped.lock().unwrap().contains(&work.id), "its executor let it go");
        assert_eq!(layer.works.get(&project.id).unwrap().state, WorkState::Paused, "a project's hold stays");
    }

    /// A stop by a button goes the way of the words' stop and is written as the button's act (layer 1, rule 4 of
    /// Б9; the hand check of 20.12: «Стоп» on a card wrote nothing).
    #[test]
    fn a_button_stop_ends_the_work_and_says_so() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Письмо Ане");
        let said = futures::executor::block_on(layer.act_by_button(&voice(), "stop", &work.id)).unwrap();
        assert_eq!(said, "Остановлено: Письмо Ане.");
        assert_eq!(layer.works.get(&work.id).unwrap().state, WorkState::Stopped);
        assert_eq!(*keeper.stopped.lock().unwrap(), std::slice::from_ref(&work.id));
    }

    /// «Стоп» of the panel, the rules' own stops: a held work ends, and is not left held (Б9, step 1).
    #[test]
    fn a_stop_of_the_console_ends_a_held_work() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Письмо Ане");
        futures::executor::block_on(layer.apply(&voice(), Act::Pause, &work, "стоп", ActBy::Words)).unwrap();
        let label = layer.label_of(&voice().device, &work);
        let said = futures::executor::block_on(layer.act(&voice(), "stop", Some(&label))).unwrap();
        assert_eq!(said, "Остановлено: Письмо Ане.");
        assert_eq!(layer.works.get(&work.id).unwrap().state, WorkState::Stopped, "ended, not left held");
        assert_eq!(*keeper.stopped.lock().unwrap(), std::slice::from_ref(&work.id));
    }

    /// Fix 8 of the recheck of 21.12: «Стоп» held the work, «Останови» said «На паузе» again. A stop said to a work
    /// held already ends it, by «Чутьё»'s act and by the face's tools naming none (the work held just now).
    #[test]
    fn a_stop_said_to_a_held_work_ends_it() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Письмо Ане");
        futures::executor::block_on(layer.apply(&voice(), Act::Pause, &work, "стоп", ActBy::Words)).unwrap();
        let held = layer.works.get(&work.id).unwrap();
        let said = futures::executor::block_on(layer.apply(&voice(), Act::Pause, &held, "останови", ActBy::Words));
        assert_eq!(said.unwrap(), "Отменено: Письмо Ане.", "never its state again");
        assert_eq!(layer.works.get(&work.id).unwrap().state, WorkState::Stopped);
        assert!(keeper.went_on.lock().unwrap().is_empty(), "never goes on");

        let other = going(&layer, "Отчёт за неделю");
        futures::executor::block_on(layer.apply(&voice(), Act::Pause, &other, "стоп", ActBy::Words)).unwrap();
        let said = futures::executor::block_on(layer.act(&voice(), "pause", None)).unwrap();
        assert_eq!(said, "Отменено: Отчёт за неделю.", "nothing going: the work held just now ends");
        assert_eq!(layer.works.get(&other.id).unwrap().state, WorkState::Stopped);
    }

    /// One phrase, one act (М1, fix 14 of the recheck of 21.12: «Продолжай.» resumed a held work and began a new one
    /// too): the first decider that claims a phrase's turn acts, a later one of the same turn leaves it.
    #[test]
    fn one_phrase_is_one_act() {
        let (layer, _keeper) = layer();
        let device = voice().device;
        assert!(layer.claim(&device, "t1", "act"));
        assert!(!layer.claim(&device, "t1", "agent"), "the hand-over leaves a phrase acted on");
        assert!(layer.claim(&device, "t1", "act"), "the one that claimed it goes on");
        assert_eq!(layer.claimed(&device, "t1"), Some("act"));
        assert!(layer.claim(&device, "t2", "agent"), "the next phrase is free");
        assert!(layer.claim("kitchen", "t2", "act"), "another device's phrase is its own");
        // Two written side by side: each claims its own turn, and the first one's claim stands after the second's.
        assert!(layer.claim("t3", "t3", "act") && layer.claim("t4", "t4", "agent"));
        assert!(!layer.claim("t3", "t3", "agent"), "still the act's, whatever was written meanwhile");
        assert!(layer.claim(&device, "", "act") && layer.claim(&device, "", "agent"), "a turn none can name");
    }

    /// Fix 15 of the recheck of 21.12: «Stop.» with two works being made held one with no question. «Какую?» is asked
    /// by the code, three at most in the pick's order, the act waiting for the answer.
    #[test]
    fn which_work_is_asked_by_the_code_and_the_act_waits_for_the_answer() {
        let (layer, _keeper) = layer();
        let device = voice().device;
        let hotels = going(&layer, "Отели в Сочи");
        let dinner = going(&layer, "Рецепты ужина");
        let ids = [dinner.id.clone(), hotels.id.clone()];
        let line = layer.ask_which(&voice(), &ids, Act::Pause, "Stop.").unwrap();
        assert_eq!(line, "Какую: «Рецепты ужина» или «Отели в Сочи»?");
        let open = layer.asked.open(&device).unwrap();
        assert_eq!(open.kind, super::super::asked::Kind::Which);
        let pending = open.pending.unwrap();
        assert_eq!((pending.act.as_deref(), pending.choices), (Some("pause"), ids.to_vec()));
        assert_eq!(layer.ask_which(&voice(), &["404".to_string()], Act::Pause, "Stop."), None, "none stands");
    }

    /// Fix 3 of the recheck of 21.12: the words for a held work were refused and the face began a new work. Words for a
    /// work the person held go on with it, with them.
    #[test]
    fn words_for_a_held_work_go_on_with_it() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Отели");
        futures::executor::block_on(layer.apply(&voice(), Act::Pause, &work, "стоп", ActBy::Words)).unwrap();
        let label = layer.label_of(&voice().device, &work);
        let said = futures::executor::block_on(layer.add(voice(), "на Пхукете", Some(&label), false)).unwrap();
        assert_eq!(said, "Продолжаю: Отели.");
        assert_eq!(*keeper.went_on.lock().unwrap(), [(work.id.clone(), Some("на Пхукете".to_string()))]);
        assert_eq!(layer.works.get(&work.id).unwrap().state, WorkState::Working);
    }

    /// Fix 3 of the recheck of 21.12: after «Запустить поиск отелей в Сочи?» → «Да.» nothing started. The offer is a
    /// pending act: a yes runs it in code — here it goes on with the held work it named, with the offered task.
    #[test]
    fn a_yes_to_an_offer_runs_it() {
        let (layer, keeper) = layer();
        let device = voice().device;
        let work = going(&layer, "Отели");
        futures::executor::block_on(layer.apply(&voice(), Act::Pause, &work, "стоп", ActBy::Words)).unwrap();
        assert!(futures::executor::block_on(layer.run_offer(&voice(), "Да.")).is_none(), "nothing offered");
        layer.asked.offer(&device, "Продолжить поиск отелей в Сочи?", "искать отели в Сочи", Some(&work.id));
        let (said, id) = futures::executor::block_on(layer.run_offer(&voice(), "Да.")).unwrap().unwrap();
        assert_eq!((said.as_str(), id.as_str()), ("Продолжаю: Отели.", work.id.as_str()));
        assert_eq!(*keeper.went_on.lock().unwrap(), [(work.id.clone(), Some("искать отели в Сочи".to_string()))]);
        assert!(layer.asked.offer_open(&device).is_none(), "the offer is taken");
    }

    #[test]
    fn a_correction_to_a_held_work_goes_on_with_its_words() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Письмо Ане");
        futures::executor::block_on(layer.apply(&voice(), Act::Pause, &work, "стоп", ActBy::Words)).unwrap();
        let held = layer.works.get(&work.id).unwrap();
        let words = "нет, на последнее письмо";
        futures::executor::block_on(layer.apply(&voice(), Act::Correct, &held, words, ActBy::Words)).unwrap();
        assert_eq!(*keeper.went_on.lock().unwrap(), [(work.id.clone(), Some(words.to_string()))]);
    }

    #[test]
    fn a_cancel_ends_a_held_work_and_its_executor_lets_it_go() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Письмо Ане");
        futures::executor::block_on(layer.apply(&voice(), Act::Pause, &work, "стоп", ActBy::Words)).unwrap();
        let held = layer.works.get(&work.id).unwrap();
        let said = futures::executor::block_on(layer.apply(&voice(), Act::Cancel, &held, "отмени", ActBy::Words));
        assert_eq!(said.unwrap(), "Отменено: Письмо Ане.");
        let ended = layer.works.get(&work.id).unwrap();
        assert_eq!(ended.state, WorkState::Stopped);
        assert!(ended.ended());
        assert_eq!(*keeper.stopped.lock().unwrap(), std::slice::from_ref(&work.id));
        assert!(layer.moment(&voice(), false, false).works.is_empty(), "an ended work is not in the moment");
    }

    #[test]
    fn an_act_that_does_not_fit_the_state_is_refused_in_words() {
        let (layer, _) = layer();
        let work = going(&layer, "Письмо Ане");
        let refused = futures::executor::block_on(layer.apply(&voice(), Act::Resume, &work, "", ActBy::Face));
        assert_eq!(refused.unwrap_err(), Refusal::Said("Письмо Ане: и так идёт.".into()));
        let stopped = layer.works.update(&work.id, |work| work.state = WorkState::Stopped).unwrap();
        let refused = futures::executor::block_on(layer.apply(&voice(), Act::Cancel, &stopped, "", ActBy::Face));
        assert_eq!(refused.unwrap_err(), Refusal::Said("Письмо Ане: уже не в работе.".into()));
    }

    #[test]
    fn a_stop_of_a_work_that_cannot_be_held_ends_it() {
        let (layer, keeper) = layer_with(Keeper { stiff: true, ..Keeper::default() });
        let work = going(&layer, "Письмо Ане");
        let said = futures::executor::block_on(layer.apply(&voice(), Act::Pause, &work, "стоп", ActBy::Words));
        assert_eq!(said.unwrap(), "Отменено: Письмо Ане.");
        assert_eq!(layer.works.get(&work.id).unwrap().state, WorkState::Stopped);
        assert_eq!(*keeper.stopped.lock().unwrap(), std::slice::from_ref(&work.id));
        assert!(keeper.paused.lock().unwrap().is_empty());
    }

    #[test]
    fn a_stop_holds_a_queued_work_off_its_queue() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Письмо Ане");
        let queued = layer.works.update(&work.id, |work| work.state = WorkState::Queued).unwrap();
        // Queued: held off the queue.
        futures::executor::block_on(layer.apply(&voice(), Act::Pause, &queued, "стоп", ActBy::Words)).unwrap();
        assert_eq!(layer.works.get(&work.id).unwrap().state, WorkState::Paused);
        assert!(keeper.paused.lock().unwrap().is_empty(), "nothing ran to cut");
    }
}
