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
//! - **Rule 4:** each pause and each going on is the event `work.state` of the work's course, `how = said`, by the
//!   person who asked.

use super::layer::TalkLayer;
use super::works::{Work, WorkState};
use crate::course::{self, kinds, Event, How};
use crate::utils::time::now_ms;

/// What a paused work was: in the queue.
pub const QUEUED: &str = "queued";
/// What a paused work was: going on.
pub const WORKING: &str = "working";
/// The mark of a work its project's pause paused.
pub const BY_PROJECT: &str = ":project";

impl TalkLayer {
    /// Whether a work can be paused now: it waits in the queue, or it goes on with an executor that keeps its session.
    pub fn can_pause(&self, work: &Work) -> bool {
        if work.state.queued() {
            return true;
        }
        work.going() && self.executor(&work.executor).is_some_and(|executor| executor.pausable(work))
    }

    /// Pauses a work (§6). `who` is the course's name of the person who asked (`course::person`); `by_project` marks
    /// it as its project's pause.
    pub fn pause_work(&self, id: &str, who: &str, by_project: bool) -> Result<Work, String> {
        let work = self.works.get(id).ok_or_else(|| crate::tr!("Такой работы нет."))?;
        if work.state.paused() {
            return Ok(work);
        }
        let from = if work.state.queued() {
            QUEUED
        } else if work.going() {
            WORKING
        } else {
            return Err(crate::tr!("Работа уже закончилась."));
        };
        let executor = self.executor(&work.executor);
        if from == WORKING && !executor.as_ref().is_some_and(|executor| executor.pausable(&work)) {
            return Err(crate::tr!("Эту работу нельзя поставить на паузу, только остановить."));
        }
        let mark = format!("{from}{}", if by_project { BY_PROJECT } else { "" });
        let before = work.state;
        let paused = self
            .works
            .update(id, |work| {
                work.state = WorkState::Paused;
                work.paused_from = Some(mark.clone());
            })
            .ok_or_else(|| crate::tr!("Такой работы нет."))?;
        if from == WORKING {
            if !executor.is_some_and(|executor| executor.pause(&work)) {
                self.works.update(id, |work| {
                    work.state = before;
                    work.paused_from = None;
                });
                return Err(crate::tr!("Работа не встала на паузу."));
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

    /// The same; `text` — the words the agent goes on with (the answer to a question kept while it was paused).
    pub fn resume_work_saying(&self, id: &str, who: &str, text: Option<&str>) -> Result<Work, String> {
        let work = self.works.get(id).ok_or_else(|| crate::tr!("Такой работы нет."))?;
        if !work.state.paused() {
            return Ok(work);
        }
        let from = work.paused_from.clone().unwrap_or_else(|| QUEUED.to_string());
        let resumed = if from.starts_with(WORKING) {
            let executor = self.executor(&work.executor).ok_or_else(|| crate::tr!("Исполнителя этой работы нет."))?;
            // Going before its run goes on, as a pause is set before the run is cut: the run that begins again finds
            // its work going, not a paused one beside it.
            let going = self.works.update(id, |work| {
                work.state = WorkState::Working;
                work.paused_from = None;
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
        let resumed = resumed.ok_or_else(|| crate::tr!("Такой работы нет."))?;
        self.run_queue();
        self.state_said(&resumed, who, "resumed", &from);
        self.told(&resumed, "resumed");
        Ok(resumed)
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
    fn state_said(&self, work: &Work, who: &str, change: &str, from: &str) {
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
