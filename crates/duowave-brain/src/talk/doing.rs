//! What a task does at this moment, for the one line of its row (docs/plans/chat-flow.md, section 1): a kind and what a
//! person may read of it (door/doing.rs), given in `TaskRow.doing`. It is state: held in memory, written nowhere.
//!
//! A screen hears `work.doing` with the run's id when it moved, at most once a second for a run, and reads that one row
//! again: `GET /api/v1/talk/works/{work}/row`. The event says only that it moved, never what is done.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::folder::{FolderDoing, FOLDER_EXECUTOR};
use super::layer::TalkLayer;
use super::works::Work;
use crate::core::events::GatewayEvent;
use crate::door::{Doing, DoingKind};

/// A run is told of no more often than this.
const EVERY: Duration = Duration::from_secs(1);
/// A run told of this long ago is forgotten.
const FORGET: Duration = Duration::from_secs(60);

/// When each run was told of last, and whether another word of it waits for its time.
#[derive(Default)]
pub(super) struct Told(Mutex<HashMap<String, (Instant, bool)>>);

/// What to do with a move of a run.
#[derive(Debug, PartialEq, Eq)]
enum Turn {
    Now,
    /// Told a moment ago: the last word goes out then.
    Later(Duration),
    /// Its word waits already.
    Waits,
}

impl Told {
    fn turn(&self, work: &str, now: Instant) -> Turn {
        let mut told = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        told.retain(|_, (at, waits)| *waits || now.duration_since(*at) < FORGET);
        match told.get_mut(work) {
            Some((_, true)) => Turn::Waits,
            Some((at, waits)) if now.duration_since(*at) < EVERY => {
                *waits = true;
                Turn::Later(EVERY - now.duration_since(*at))
            }
            _ => {
                told.insert(work.to_string(), (now, false));
                Turn::Now
            }
        }
    }

    fn sent(&self, work: &str, now: Instant) {
        let mut told = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        told.insert(work.to_string(), (now, false));
    }
}

/// A step of a work in a folder as the line has it. None: it does nothing now, it waits.
pub fn of_folder(doing: &FolderDoing) -> Option<Doing> {
    Some(match doing {
        FolderDoing::Thinks => Doing::of(DoingKind::Think),
        FolderDoing::Reads(_) | FolderDoing::Searches(_) => Doing::of(DoingKind::Read),
        FolderDoing::Edits(_) => Doing::of(DoingKind::Edit),
        FolderDoing::Runs(_) | FolderDoing::Checks(_) => Doing::of(DoingKind::Execute),
        FolderDoing::Fetches(address) => Doing::page(address),
        FolderDoing::Writes => Doing::of(DoingKind::Write),
        FolderDoing::Begins | FolderDoing::Prepares | FolderDoing::Hands => Doing::of(DoingKind::Other),
        FolderDoing::Waits(_) | FolderDoing::WaitsBudget | FolderDoing::WaitsPlan | FolderDoing::WaitsSignin => {
            return None;
        }
    })
}

impl TalkLayer {
    /// What a going run does now; None: its executor does not tell, and the screen says its plain words.
    pub fn doing_of(&self, work: &Work) -> Option<Doing> {
        self.executor(&work.executor).filter(|_| work.going())?.does(work)
    }

    /// A run does something else now.
    pub fn doing_moved(&self, work: &str) {
        match self.doing_told.turn(work, Instant::now()) {
            Turn::Now => self.tell_doing(work),
            Turn::Waits => {}
            Turn::Later(wait) => {
                let (me, id) = (self.me.clone(), work.to_string());
                let later = async move {
                    tokio::time::sleep(wait).await;
                    if let Some(layer) = me.upgrade() {
                        layer.doing_told.sent(&id, Instant::now());
                        layer.tell_doing(&id);
                    }
                };
                match tokio::runtime::Handle::try_current() {
                    Ok(runtime) => drop(runtime.spawn(later)),
                    // Nothing here can wait (a test with no runtime): the word goes out now.
                    Err(_) => {
                        self.doing_told.sent(work, Instant::now());
                        self.tell_doing(work);
                    }
                }
            }
        }
    }

    fn tell_doing(&self, work: &str) {
        self.events.emit(GatewayEvent::WorkDoing { work: work.to_string() });
    }

    /// The works in folders tell of their steps on the bus (`works.run`, at most one a second): their rows move with
    /// them.
    pub fn follow_folders(self: &Arc<Self>) {
        let (me, mut events) = (Arc::downgrade(self), self.events.subscribe());
        tokio::spawn(async move {
            loop {
                let event = match events.recv().await {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                };
                let GatewayEvent::WorksRun { work, change, .. } = event.as_ref() else { continue };
                let Some(layer) = me.upgrade() else { return };
                if change == "step" {
                    if let Some(id) = layer.work_of(FOLDER_EXECUTOR, work) {
                        layer.doing_moved(&id);
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_is_told_of_at_most_once_a_second_and_its_last_move_always() {
        let told = Told::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert_eq!(told.turn("w1", at(0)), Turn::Now);
        assert_eq!(told.turn("w1", at(300)), Turn::Later(Duration::from_millis(700)));
        assert_eq!(told.turn("w1", at(500)), Turn::Waits, "one word waits for all the moves of the second");
        assert_eq!(told.turn("w2", at(500)), Turn::Now, "another run has its own time");
        told.sent("w1", at(1000));
        assert_eq!(told.turn("w1", at(1400)), Turn::Later(Duration::from_millis(600)));
        told.sent("w1", at(2000));
        assert_eq!(told.turn("w1", at(3000)), Turn::Now);
    }

    #[test]
    fn a_folder_s_step_goes_as_a_kind_with_no_name_of_a_file_or_a_command() {
        let of = |doing: FolderDoing| of_folder(&doing);
        assert_eq!(of(FolderDoing::Reads("src/secret.ts".into())), Some(Doing::of(DoingKind::Read)));
        assert_eq!(of(FolderDoing::Searches("password".into())), Some(Doing::of(DoingKind::Read)));
        assert_eq!(of(FolderDoing::Edits("a.rs".into())), Some(Doing::of(DoingKind::Edit)));
        assert_eq!(of(FolderDoing::Runs("npm test".into())), Some(Doing::of(DoingKind::Execute)));
        assert_eq!(
            of(FolderDoing::Fetches("https://docs.example.com/a".into())).unwrap().site.unwrap(),
            "docs.example.com"
        );
        assert_eq!(of(FolderDoing::Fetches("how to test".into())), Some(Doing::of(DoingKind::Fetch)));
        assert_eq!(of(FolderDoing::Waits(None)), None);
        assert_eq!(of(FolderDoing::WaitsPlan), None);
    }
}
