//! What is kept of the phrases being answered, each under its lane (`Origin::lane`): a written phrase stands by itself,
//! since several are answered side by side and every panel and phone of a home is one device; a spoken one is its
//! device's, and a later one there takes its place (docs/plans/improvements.md, «Several people in a home»).
//!
//! In here: the readings planned at the door and what the face is told of them (talk/reading.rs), «Чутьё»'s word on a
//! phrase left to the face and a phrase given back to it (talk/handover.rs), and who acted on a phrase (talk/acts.rs). By
//! the same lanes, till the turn's end, goes what became of a phrase an act was passed on (`TalkLayer::aim_passed`).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::layer::TalkLayer;
use super::origin::Origin;

/// How long a phrase's turn may still ask for what was kept of it.
const STAYS: Duration = Duration::from_secs(2 * 60);

/// One thing kept a lane.
pub struct Lanes<T> {
    kept: Mutex<HashMap<String, (T, Instant)>>,
}

impl<T> Default for Lanes<T> {
    fn default() -> Lanes<T> {
        Lanes { kept: Mutex::default() }
    }
}

impl<T: Clone> Lanes<T> {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, (T, Instant)>> {
        self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Kept of the lane's phrase, in place of what stood there. What was kept of phrases of long ago goes.
    pub fn put(&self, lane: &str, thing: T) {
        let mut kept = self.lock();
        kept.retain(|_, (_, at)| at.elapsed() < STAYS);
        kept.insert(lane.to_string(), (thing, Instant::now()));
    }

    pub fn get(&self, lane: &str) -> Option<T> {
        self.lock().get(lane).filter(|(_, at)| at.elapsed() < STAYS).map(|(thing, _)| thing.clone())
    }

    /// The first one that fits, in whatever lane.
    pub fn find(&self, fits: impl Fn(&T) -> bool) -> Option<T> {
        self.lock().values().find(|(thing, at)| at.elapsed() < STAYS && fits(thing)).map(|(thing, _)| thing.clone())
    }

    /// Nothing is kept of the lane's phrase any more.
    pub fn clear(&self, lane: &str) {
        self.lock().remove(lane);
    }

    /// What `f` makes of the lane's thing, seen and kept in one step: `f` gives what is kept from now on (None: as it
    /// is) and its own answer.
    pub fn with<A>(&self, lane: &str, f: impl FnOnce(Option<&T>) -> (Option<T>, A)) -> A {
        let mut kept = self.lock();
        kept.retain(|_, (_, at)| at.elapsed() < STAYS);
        let (next, answer) = f(kept.get(lane).map(|(thing, _)| thing));
        if let Some(next) = next {
            kept.insert(lane.to_string(), (next, Instant::now()));
        }
        answer
    }
}

impl TalkLayer {
    /// The phrase being answered: the lane what was kept of it stands under, and its words as they were said. `said`: its
    /// origin; none known — the device's latest phrase.
    pub(super) fn answered<'a>(&self, device: &'a str, said: Option<&'a Origin>) -> Option<(&'a str, String)> {
        match said {
            Some(origin) => Some((origin.lane(), self.works.phrase_of(origin)?)),
            None => Some((device, self.works.phrase_now(device)?)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lane_keeps_its_last_thing_and_no_others() {
        let lanes = Lanes::default();
        lanes.put("t-1", 1);
        lanes.put("t-2", 2);
        lanes.put("computer", 3);
        lanes.put("computer", 4);
        assert_eq!((lanes.get("t-1"), lanes.get("t-2"), lanes.get("computer")), (Some(1), Some(2), Some(4)));
        assert_eq!((lanes.find(|kept| *kept > 3), lanes.find(|kept| *kept == 3)), (Some(4), None));
        lanes.clear("t-1");
        assert_eq!((lanes.get("t-1"), lanes.get("t-2")), (None, Some(2)));
        // Seen and kept in one step.
        assert!(lanes.with("t-1", |kept| (Some(7), kept.is_none())));
        assert_eq!(lanes.with("t-1", |kept| (None, kept.copied())), Some(7));
    }
}
