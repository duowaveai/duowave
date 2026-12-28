//! Pause and go on (docs/plans/projects-board.md, §6): a work held by a person, not going and not ended, that goes on
//! where it was as the same work.
//!
//! - **A work in the queue** leaves it and comes back to it. One that waited for its time and is past it goes at once.
//! - **A work going on** pauses only where its executor keeps the session (`Executor::pausable`, the plan's
//!   `Can.pause`): our runner's folder work, an agent of its own. The state is set before the run is cut, so the run's
//!   end does not end the work. «Продолжить» goes on in the same session (`Executor::go_on`): an agent whose run the
//!   pause stopped gets a new run of the same work after the stopped one, its talk carried (talk/systems.rs).
//! - **A project's pause** pauses its works that can pause and marks them `:project`; its «Продолжить» brings back
//!   exactly those. A work paused on its own stays paused.
//! - **The hub's own stop** (docs/plans/always-on.md, section 10) is a pause the hub makes and takes back: a work it cut
//!   stands paused from the next start, marked `:stop` (`hold_cut`), and goes on by itself as the same work once who
//!   does it is there (`go_on_waiting`): an agent that needs three minutes to start is waited for, not failed. One that
//!   waited for a yes keeps its question and waits on (`gates.rs`). One the stop cut twice within `TWICE_WITHIN` does
//!   not go on by itself, marked `:twice`: it may be what brings the hub down, so the person says «Продолжить».
//! - **«Продолжить» while its agent is away** is kept, marked `:agent`: the work goes on when the agent is there.
//! - **Rule 4:** each pause and each going on is the event `work.state` of the work's course, `how = said`, by the
//!   person who asked.

use std::sync::Arc;

use super::layer::{AgentReach, TalkLayer};
use super::origin::Origin;
use super::pack;
use super::work_tools::Refusal;
use super::works::{Work, WorkState};
use crate::course::{self, kinds, Event, How};
use crate::utils::time::now_ms;

/// What a paused work was: in the queue.
pub const QUEUED: &str = "queued";
/// What a paused work was: going on.
pub const WORKING: &str = "working";
/// The mark of a work its project's pause paused.
pub const BY_PROJECT: &str = ":project";
/// The mark of a work the hub's own stop cut: the hub goes on with it at its next start.
pub const BY_STOP: &str = ":stop";
/// The mark of a work somebody told to go on while its agent was away: it goes on when the agent is there.
pub const BY_AGENT: &str = ":agent";
/// The mark of a work the hub's own stop cut again soon after the last time: it waits for the person's «Продолжить».
pub const TWICE: &str = ":twice";
/// Two stops of the hub this close, with the same work going on at both, are «twice» (ms).
pub const TWICE_WITHIN: u64 = 10 * 60_000;
/// How long the person waits to hear whether a closed session took their words: its program comes up by then, or its
/// refusal is told as the work's end.
const TAKES_WITHIN: std::time::Duration = std::time::Duration::from_secs(8);
/// The hub's own start: nothing goes on before it.
const SETTLED_IN: std::time::Duration = std::time::Duration::from_secs(10);
/// How often and how long the works that wait are looked at after a start.
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(2);
const LOOKED_AT_OFTEN: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// How long a hold not taken back stands before the work ends by itself: as long as a device's talk is remembered
/// (`REMEMBERED_MS`; the table of windows, docs/plans/continuous-talk-b9-fixes.md, layer 2).
pub const HELD_FOR: u64 = super::windows::REMEMBERED;

type Words = std::collections::HashMap<String, String>;

fn words_of(words: &std::sync::Mutex<Words>) -> std::sync::MutexGuard<'_, Words> {
    words.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether a paused work goes on by itself, once who does it is there.
pub fn waits_by_itself(work: &Work) -> bool {
    let marked = |from: &str| from.ends_with(BY_STOP) || from.ends_with(BY_AGENT);
    work.state.paused() && work.paused_from.as_deref().is_some_and(marked)
}

/// Whether the hub's stop cut a paused work twice in a row, and it waits for the person.
fn cut_twice(work: &Work) -> bool {
    work.state.paused() && work.paused_from.as_deref().is_some_and(|from| from.ends_with(TWICE))
}

/// Why a paused work stands when no person paused it, in the words of its line; None — a person did, or its project's
/// pause.
pub fn stands_line(work: &Work) -> Option<String> {
    if waits_by_itself(work) {
        let agent = work.system.is_some();
        return Some(if agent { crate::tr!(works::goes_on_with_agent) } else { crate::tr!(works::goes_on_soon) });
    }
    cut_twice(work).then(|| crate::tr!(works::cut_off_twice))
}

impl TalkLayer {
    /// Whether a work can be paused now: it waits in the queue, or it goes on with an executor that keeps its session.
    pub fn can_pause(&self, work: &Work) -> bool {
        if work.state.queued() {
            return true;
        }
        work.going() && self.executor(&work.executor).is_some_and(|executor| executor.pausable(work))
    }

    /// Whether a work can be stopped from here: it waits, it is held, or it goes on with an executor that lets go of it.
    /// An ended one whose question still waits for the person can: nobody needs its answer any more (finding 61).
    /// One that cannot has no «Стоп»: a button that only says why it does not work is none.
    pub fn can_stop(&self, work: &Work) -> bool {
        if !work.going() {
            return !work.ended() || TalkLayer::waits_for_person(work);
        }
        self.executor(&work.executor).is_none_or(|executor| executor.stoppable(work))
    }

    /// Pauses a work (§6). `who` is the course's name of the person who asked (`course::person`); `by_project` marks
    /// it as its project's pause.
    pub fn pause_work(&self, id: &str, who: &str, by_project: bool) -> Result<Work, String> {
        let work = self.works.get(id).ok_or_else(|| crate::tr!(services::there_is_no_such))?;
        if work.state.paused() {
            return Ok(work);
        }
        let from = if work.state.queued() {
            QUEUED
        } else if work.going() {
            WORKING
        } else {
            return Err(crate::tr!(works::work_has_already));
        };
        let executor = self.executor(&work.executor);
        if from == WORKING && !executor.as_ref().is_some_and(|executor| executor.pausable(&work)) {
            return Err(crate::tr!(works::this_work_cannot));
        }
        let mark = format!("{from}{}", if by_project { BY_PROJECT } else { "" });
        let before = work.state;
        let paused = self
            .works
            .update(id, |work| {
                work.state = WorkState::Paused;
                work.paused_from = Some(mark.clone());
            })
            .ok_or_else(|| crate::tr!(services::there_is_no_such))?;
        if from == WORKING {
            if !executor.is_some_and(|executor| executor.pause(&work)) {
                self.works.update(id, |work| {
                    work.state = before;
                    work.paused_from = None;
                });
                return Err(crate::tr!(works::work_did_not));
            }
            // Its place among the works is free.
            self.run_queue();
        }
        self.state_said(&paused, who, "paused", from);
        self.told(&paused, "paused");
        Ok(paused)
    }

    /// A paused work goes on (§6): back to the queue, or on where it was in its session.
    pub fn resume_work(&self, id: &str, who: &str) -> Result<Work, String> {
        self.resume_work_saying(id, who, None)
    }

    /// The same; `text` — the words the agent goes on with (the answer to a question kept while it was paused). Without
    /// them a work that waits for a yes to its step does not go on: why not is its question again (`gates.rs`).
    pub fn resume_work_saying(&self, id: &str, who: &str, text: Option<&str>) -> Result<Work, String> {
        let work = self.works.get(id).ok_or_else(|| crate::tr!(services::there_is_no_such))?;
        if !work.state.paused() {
            return Ok(work);
        }
        if let Some(question) = work.question.as_ref().filter(|_| Self::keeps_a_gate(&work)) {
            if text.is_none() {
                return Err(question.text.clone());
            }
            self.drop_gate(&work);
        }
        let from = work.paused_from.clone().unwrap_or_else(|| QUEUED.to_string());
        let resumed = if from.starts_with(WORKING) {
            let executor = self.executor(&work.executor).ok_or_else(|| crate::tr!(works::this_work_has))?;
            // Words said while its agent was away go with it now, whoever tells it to go on.
            let kept = words_of(&self.words_to_go).remove(id);
            let text = text.or(kept.as_deref());
            if !executor.here(&work) {
                self.wait_for_its_agent(&work, who, text);
                return self.works.get(id).ok_or_else(|| crate::tr!(services::there_is_no_such));
            }
            // Going before its run goes on, as a pause is set before the run is cut: the run that begins again finds
            // its work going, not a paused one beside it.
            let going = self.works.update(id, |work| {
                work.state = WorkState::Working;
                work.paused_from = None;
                // A going work has no result yet: a line its hold said (the doer's, Б9) is not its end.
                work.result = None;
                work.said_at = None;
            });
            let went_on = match text {
                Some(text) => executor.go_on_saying(&work, text),
                None => executor.go_on(&work),
            };
            if let Err(why) = went_on {
                self.works.update(id, |work| {
                    work.state = WorkState::Paused;
                    work.paused_from = Some(from.clone());
                });
                if let Some(kept) = kept {
                    words_of(&self.words_to_go).insert(id.to_string(), kept);
                }
                return Err(why);
            }
            // The executor may have given it a new run (talk/systems.rs): the record as it is now.
            going.and_then(|going| self.works.get(&going.id))
        } else {
            let now = now_ms();
            let changed = self.works.update(id, |work| {
                work.state = WorkState::Queued;
                work.paused_from = None;
                // Its time passed while it was paused: it goes at once.
                if work.due_at.is_some_and(|due_at| due_at <= now) {
                    work.due_at = None;
                }
            });
            if let Some(due_at) = changed.as_ref().and_then(|work| work.due_at) {
                self.start_when_due(id, due_at);
            }
            changed
        };
        let resumed = resumed.ok_or_else(|| crate::tr!(services::there_is_no_such))?;
        self.run_queue();
        self.state_said(&resumed, who, "resumed", &from);
        self.told(&resumed, "resumed");
        self.tell_kept_marks(&resumed);
        Ok(resumed)
    }

    /// A work whose run ended asking the person (layer 1's waiting) goes on with their answer: a new turn of the same
    /// work in its talk, never a new work beside it. `words`: what its agent reads. One still going takes them as words
    /// added. The work as it goes now; why not, in words.
    pub fn go_on_answered(&self, id: &str, who: &str, words: &str) -> Result<Work, String> {
        let work = self.works.get(id).ok_or_else(|| crate::tr!(services::there_is_no_such))?;
        let executor = self.executor(&work.executor).ok_or_else(|| crate::tr!(works::this_work_has))?;
        if work.going() {
            return if executor.add(&work, words) { Ok(work) } else { Err("its run takes no words now".into()) };
        }
        if !executor.goes_on_after(&work) {
            return Err("it does not go on after its end".into());
        }
        let before = work.clone();
        // Going before its new turn begins, as a resume is: the turn's events find a work that takes them.
        self.works.update(id, |work| {
            work.state = WorkState::Working;
            work.result = None;
            work.said_at = None;
            work.ended_at = None;
        });
        if let Err(why) = executor.go_on_saying(&work, words) {
            self.works.update(id, |work| {
                work.state = before.state;
                work.result = before.result.clone();
                work.said_at = before.said_at;
                work.ended_at = before.ended_at;
            });
            return Err(why);
        }
        let going = self.works.get(id).ok_or_else(|| crate::tr!(services::there_is_no_such))?;
        self.state_said(&going, who, "answered", before.state.as_str());
        self.told(&going, "resumed");
        Ok(going)
    }

    /// Words to an ended work whose own session goes on with them (`Can.goes_on`, docs/plans/agent-sessions.md): the
    /// session takes them, and the same work goes on. None: its system has no such way.
    pub(super) async fn say_to_session(
        &self,
        work: &Work,
        origin: &Origin,
        text: &str,
    ) -> Option<Result<Work, Refusal>> {
        let executor = self.systems()?;
        let target = work.target.as_deref()?;
        let (system, session) = executor.resolve(target)?;
        if !system.can().goes_on {
            return None;
        }
        let pack = pack::of(self.lang_of_origin(origin));
        if let Some(refused) = self.agent_refused(origin, AgentReach::Folder, pack.work.system.agent_admin_only) {
            return Some(Err(Refusal::Said(refused)));
        }
        // Each turn of a session is a work of its own: the last one goes on.
        let before = self.works.of_target(super::systems::SYSTEM_EXECUTOR, target).unwrap_or_else(|| work.clone());
        let files = if origin.marks.is_some() { Vec::new() } else { self.files_with(origin) };
        let words = super::attach::brief_with(&origin.told(text), &files, pack);
        // Going before the session hears them: its first events find a work that takes them.
        self.works.update(&before.id, |work| {
            work.state = WorkState::Working;
            work.result = None;
            work.question = None;
            work.said_at = None;
            work.ended_at = None;
        });
        let back = |why: String| {
            self.works.update(&before.id, |work| {
                work.state = before.state;
                work.result = before.result.clone();
                work.question = before.question.clone();
                work.said_at = before.said_at;
                work.ended_at = before.ended_at;
            });
            Some(Err(Refusal::Said(why)))
        };
        let name = system.id();
        let to = session.clone();
        let mut telling = tokio::spawn(async move { system.tell(&to, &words, super::system::When::After).await });
        match tokio::time::timeout(TAKES_WITHIN, &mut telling).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(refusal))) => return back(refusal.why),
            Ok(Err(error)) => return back(error.to_string()),
            // The program is still coming up: when it does not, the work ends with why.
            Err(_) => {
                let executor = Arc::downgrade(&executor);
                tokio::spawn(async move {
                    let Ok(Err(refusal)) = telling.await else { return };
                    let Some(executor) = executor.upgrade() else { return };
                    let outcome =
                        super::system::Outcome { summary: Some(refusal.why), ..super::system::Outcome::default() };
                    let state = super::system::SystemState::Failed;
                    executor.heard(&name, super::system::SystemEvent::Ended { work: session, state, outcome });
                });
            }
        }
        let going = self.works.get(&before.id)?;
        let who = origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into());
        self.state_said(&going, &who, "added", before.state.as_str());
        self.told(&going, "resumed");
        Some(Ok(self.noted(&going, origin, text).unwrap_or(going)))
    }

    /// A work that waits for the person's answer after its run ended, untouched for `HELD_FOR`, ends done, quietly:
    /// its question is dropped, its result kept. Named later, it goes on as a follow-up (layer 1).
    fn expire_waiting(&self, now: u64) {
        for work in self.works.all(None, None) {
            let asks = work
                .question
                .as_ref()
                .is_some_and(|question| question.kind == Some(super::asked::Kind::Question) && question.waits());
            let ended = work.state == WorkState::Ready && work.ended_at.is_some();
            if !asks || !ended || now.saturating_sub(work.updated_at) < HELD_FOR {
                continue;
            }
            let mut ended = false;
            let changed = self.works.update(&work.id, |work| {
                if work.state == WorkState::Ready {
                    work.state = WorkState::Done;
                    work.question = None;
                    ended = true;
                }
            });
            let Some(done) = changed.filter(|_| ended) else { continue };
            tracing::info!(target: "talk", "work {}: waited {} min for an answer, ended", work.id, HELD_FOR / 60_000);
            self.state_said(&done, course::DUOWAVE, "waited too long", WorkState::Ready.as_str());
            self.told(&done, "done");
        }
    }

    /// A work told to go on while its agent is away stands paused until the agent is there (`go_on_waiting`): its end
    /// is not «не получилось» because the agent needs a moment more. `work`: as it was before it was told; `words`: the
    /// person's own, which the agent reads as it goes on.
    pub(super) fn wait_for_its_agent(&self, work: &Work, who: &str, words: Option<&str>) {
        if let Some(words) = words {
            words_of(&self.words_to_go).insert(work.id.clone(), words.to_string());
        }
        let mark = format!("{WORKING}{BY_AGENT}");
        let already = work.state.paused() && work.paused_from.as_deref() == Some(mark.as_str());
        // A stop said meanwhile stands: only a work paused, or one that was just going on, waits.
        let mut waits = false;
        let changed = self.works.update(&work.id, |now| {
            if now.state.paused() || now.going() {
                now.state = WorkState::Paused;
                now.paused_from = Some(mark.clone());
                now.target = work.target.clone();
                now.ended_at = None;
                waits = true;
            }
        });
        let Some(waiting) = changed.filter(|_| waits && !already) else { return };
        tracing::info!(target: "talk", "work {}: its agent is away, it goes on when the agent is there", work.id);
        self.state_said(&waiting, who, "waits", &mark);
        self.told(&waiting, "paused");
    }

    /// When the hub's stop cut this work the last time, if it was so soon that this is «twice».
    fn cut_again(&self, work: &Work, now: u64) -> bool {
        let Some(db) = self.works.db() else { return false };
        let filter = course::Filter {
            work: Some(work.id.clone()),
            kinds: vec![kinds::WORK_STATE.into()],
            since: Some(now.saturating_sub(TWICE_WITHIN)),
            newest: true,
            ..course::Filter::default()
        };
        let by_stop = |event: &Event| {
            event.field("change") == Some("paused") && event.field("from").is_some_and(|from| from.ends_with(BY_STOP))
        };
        course::read(db, &filter).unwrap_or_default().iter().any(|stored| by_stop(&stored.event))
    }

    /// A task given to an agent that never began — it was away («начнёт, когда вернётся»), or the task stood in the
    /// queue — waits for that agent again: the stop cut nothing of it (26.12: it stayed interrupted for good). One
    /// whose agent is not known yet is left for the next look (`restarted`).
    fn wait_again(&self) {
        let Some(systems) = self.systems() else { return };
        let agents: Vec<String> = systems.listed_agents().into_iter().map(|agent| agent.id).collect();
        let never_began = |work: &Work| {
            let agent = work.system.as_ref().is_some_and(|system| agents.contains(system));
            work.kind == super::works::SYSTEM && work.target.is_none() && agent
        };
        for work in self.works.cut_where(never_began) {
            let Some(agent) = work.system.clone() else { continue };
            tracing::info!(target: "talk", "work {}: never began, it waits for {agent} again", work.id);
            self.wait_for_agent(&work, &agent);
        }
    }

    /// The works the hub's stop cut are held: from the start they stand paused, with nothing lost. One that waited for a
    /// yes to its step keeps the question and stands in «Ждёт вас»; whatever else its run asked has nobody to take the
    /// answer. A work whose executor is not here yet is left for the next look (`restarted`).
    pub fn hold_cut(&self) {
        self.wait_again();
        let goes_on = |work: &Work| self.executor(&work.executor).is_some_and(|executor| executor.resumes(work));
        for work in self.works.cut_where(goes_on) {
            if work.question.is_some() && !super::gates::asks_to_let(&work) {
                self.drop_gate(&work);
            }
            let (now, mark) = (now_ms(), format!("{WORKING}{BY_STOP}"));
            let twice = self.cut_again(&work, now);
            let held = self.works.update(&work.id, |work| {
                work.state = WorkState::Paused;
                work.paused_from = Some(if twice { format!("{WORKING}{TWICE}") } else { mark.clone() });
                work.ended_at = None;
                if let Some(question) = work.question.as_mut() {
                    question.held_at = Some(now);
                }
            });
            let Some(held) = held else { continue };
            let how = if twice { "twice in a row, held for the person" } else { "held" };
            tracing::info!(target: "talk", "work {}: cut by the stop, {how}", held.id);
            self.state_said(&held, course::DUOWAVE, "paused", &mark);
            self.told(&held, "paused");
        }
    }

    /// The works that wait to go on by themselves — the hub's stop held them, or they were told to go on while their
    /// agent was away — go on if who does them is there, unless the person said otherwise meanwhile. One that cannot
    /// is tried again while the home's other computers come after a start; later (its agent was taken away) it stands
    /// as a person's pause does, with «Продолжить», and is not tried without end. Nothing goes on before the hub has settled after its start
    /// (`go_on_as_they_come`), nor while a move of the hub holds the home.
    pub(super) fn go_on_waiting(&self) {
        if !self.settled.load(std::sync::atomic::Ordering::Relaxed) || self.held() || self.closing() {
            return;
        }
        for work in self.works.all(None, None) {
            if !waits_by_itself(&work) || Self::keeps_a_gate(&work) {
                continue;
            }
            if !self.executor(&work.executor).is_some_and(|executor| executor.here(&work)) {
                continue;
            }
            let why = match self.resume_work(&work.id, course::DUOWAVE) {
                Ok(_) => {
                    tracing::info!(target: "talk", "work {}: told to go on in its session", work.id);
                    continue;
                }
                Err(why) => why,
            };
            if !self.all_came.load(std::sync::atomic::Ordering::Relaxed) {
                continue;
            }
            tracing::warn!(target: "talk", "work {}: did not go on, left to the person: {why}", work.id);
            let left = self.works.update(&work.id, |now| {
                if waits_by_itself(now) {
                    now.paused_from = Some(WORKING.to_string());
                }
            });
            if let Some(left) = left.filter(|left| left.state.paused()) {
                self.told(&left, "paused");
            }
        }
    }

    /// After a start: once the hub has settled (`SETTLED_IN`), the works that wait go on as soon as who does them is
    /// there, looked at often for the first minutes; later the look at the agents does it (`agents_seen`).
    pub async fn go_on_as_they_come(self: std::sync::Arc<Self>) {
        tokio::time::sleep(SETTLED_IN).await;
        self.settled.store(true, std::sync::atomic::Ordering::Relaxed);
        let until = tokio::time::Instant::now() + LOOKED_AT_OFTEN;
        while tokio::time::Instant::now() < until && self.works.all(None, None).iter().any(waits_by_itself) {
            self.go_on_waiting();
            tokio::time::sleep(LOOK_EVERY).await;
        }
    }

    /// The works of a project its pause holds: those under way that can pause.
    pub fn pause_project_works(&self, thread: &str, who: &str) -> Vec<Work> {
        let works: Vec<Work> = self
            .works
            .all(None, None)
            .into_iter()
            .filter(|work| work.origin.thread.as_deref() == Some(thread) && self.can_pause(work))
            .collect();
        works.into_iter().filter_map(|work| self.pause_work(&work.id, who, true).ok()).collect()
    }

    /// The works a project's pause held go on; those paused on their own stay paused.
    pub fn resume_project_works(&self, thread: &str, who: &str) -> Vec<Work> {
        let works: Vec<Work> = self
            .works
            .all(None, None)
            .into_iter()
            .filter(|work| {
                work.origin.thread.as_deref() == Some(thread)
                    && work.state.paused()
                    && work.paused_from.as_deref().is_some_and(|from| from.ends_with(BY_PROJECT))
            })
            .collect();
        works.into_iter().filter_map(|work| self.resume_work(&work.id, who).ok()).collect()
    }

    /// `work.state`, said by the person who paused or went on.
    /// A hold not taken back ends by itself (variant А of 20.12, docs/plans/continuous-talk-b9-fixes.md, layer 1): a
    /// work held and untouched for `HELD_FOR` ends stopped, quietly, its steps and results kept. Named later, it
    /// begins again as a follow-up. A project's pause is the project's to take back: its works stay held. So does a work
    /// held over a question the person has not answered: it stands in «Ждёт вас». And one no person paused: it waits for
    /// its agent, or for the person after two cuts in a row.
    pub fn expire_held(&self, now: u64) {
        self.expire_waiting(now);
        for work in self.works.all(None, None) {
            let by_project = work.paused_from.as_deref().is_some_and(|from| from.ends_with(BY_PROJECT));
            // Held over its own question, it waits for the person's answer, however long that takes (`gates.rs`).
            let asks = work.question.as_ref().is_some_and(super::works::Question::kept);
            let not_by_person = waits_by_itself(&work) || cut_twice(&work);
            if !work.state.paused()
                || by_project
                || not_by_person
                || asks
                || now.saturating_sub(work.updated_at) < HELD_FOR
            {
                continue;
            }
            let from = work.paused_from.clone().unwrap_or_default();
            let mut ended = false;
            let changed = self.works.update(&work.id, |work| {
                if work.state.paused() {
                    work.state = WorkState::Stopped;
                    work.paused_from = None;
                    ended = true;
                }
            });
            let Some(stopped) = changed.filter(|_| ended) else { continue };
            tracing::info!(target: "talk", "work {}: held untouched for {} min, ended", work.id, HELD_FOR / 60_000);
            if let Some(executor) = self.executor(&work.executor) {
                executor.stop(&work);
            }
            self.state_said(&stopped, course::DUOWAVE, "held too long", &from);
            self.told(&stopped, "stopped");
        }
    }

    /// What a work's doer sent after the work stopped taking it (`WorkState::takes_news`) is not taken: the event
    /// `work.late`, `what` the event or the tool (docs/plans/continuous-talk-b9-fixes.md, layer 1).
    pub fn late(&self, work: &Work, what: &str) {
        let Some(db) = self.works.db() else { return };
        let mut event = Event::new(
            work.course.clone().unwrap_or_else(|| course::NONE.into()),
            kinds::WORK_LATE,
            course::DUOWAVE.to_string(),
            How::Seen,
        )
        .work(work.id.clone())
        .data(serde_json::json!({ "what": what, "state": work.state.as_str() }));
        if let Some(system) = &work.system {
            event = event.system(system.clone());
        }
        db.course().write(event);
    }

    pub(super) fn state_said(&self, work: &Work, who: &str, change: &str, from: &str) {
        let Some(db) = self.works.db() else { return };
        let mut event = Event::new(
            work.course.clone().unwrap_or_else(|| course::NONE.into()),
            kinds::WORK_STATE,
            who.to_string(),
            // The hub's own pause, a gate kept past its wait, is seen; a person's is said.
            if who == course::DUOWAVE { How::Seen } else { How::Said },
        )
        .work(work.id.clone())
        .data(serde_json::json!({ "to": work.state.as_str(), "change": change, "from": from }));
        if let Some(system) = &work.system {
            event = event.system(system.clone());
        }
        db.course().write(event);
    }
}

#[cfg(test)]
mod tests {
    use super::super::origin::{Activator, Origin};
    use super::super::works::NewWork;
    use super::*;
    use crate::core::events::EventBus;

    /// A work ends once (the hand check of 11.12, finding 27): its end told again — two readers settling it at once —
    /// reaches no screen, chat nor course; an end after it went on again is a new end, told.
    #[test]
    fn a_works_end_is_told_once() {
        let events = EventBus::new();
        let mut heard = events.subscribe();
        let layer = TalkLayer::new(None, events);
        let work = layer.works.create(NewWork {
            kind: super::super::works::SYSTEM,
            face: None,
            executor: "systems".into(),
            target: None,
            title: "Билеты".into(),
            brief: "найди билеты".into(),
            origin: Origin::computer(Activator::Text),
            again: false,
        });
        let end = |state| layer.works.update(&work.id, |work| work.state = state).unwrap();
        layer.works.update(&work.id, |work| work.state = WorkState::Working);
        let failed = end(WorkState::Failed);
        layer.told(&failed, "failed");
        layer.told(&end(WorkState::Failed), "failed");
        layer.told(&end(WorkState::Interrupted), "interrupted");
        let mut ends = || {
            let mut changes = Vec::new();
            while let Ok(event) = heard.try_recv() {
                if let crate::core::events::GatewayEvent::WorkChanged { change, .. } = event.as_ref() {
                    changes.push(change.clone());
                }
            }
            changes
        };
        assert_eq!(ends(), ["failed"], "one end of one run");
        layer.works.update(&work.id, |work| work.state = WorkState::Working);
        std::thread::sleep(std::time::Duration::from_millis(2));
        layer.told(&end(WorkState::Ready), "ready");
        assert_eq!(ends(), ["ready"], "it went on and ended again");
    }
}
