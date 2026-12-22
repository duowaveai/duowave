//! Which work a phrase that names none means (layer 2 of docs/plans/continuous-talk-b9-fixes.md): one focus for every
//! picker — «Чутьё»'s acts, the face's work tools with no thing, the reader, the open window, the screen's session and
//! the which-question. None of them keeps a clock of its own: the windows are `windows.rs`'s.
//!
//! The context of a device: the works begun there or last spoken to there, each with when the device last talked about
//! it — began it, added words, acted on it, asked how it goes, answered its question (the layer's marks, `talked`), or,
//! as the work's record keeps it across a restart, began it, said words to it, held it, heard its end. A work going,
//! queued or waiting for an answer is in the context while it lasts; a held or ended one while it was talked about
//! within `windows::REMEMBERED`. A thing that is gone, or a work outside only watched here, is in no context.
//!
//! The rule is `sense::pick`, the same «Чутьё»'s acts use: the work talked about within the channel's `near` window is
//! meant — acted on and named, «нет, фильмы» fixes it —, of several the one being made now when only one is; else the
//! only one that fits; several are asked about, three at most, the one talked about last first.

use std::collections::HashMap;

use crate::sense::{self, Act, Moment, Pick};
use crate::utils::time::now_ms;

use super::layer::TalkLayer;
use super::windows::{self, Channel};
use super::works::Work;

/// The marks of what each device talked about: device → work → when (ms since the epoch).
pub(super) type TalkedAbout = std::sync::Mutex<HashMap<String, HashMap<String, u64>>>;

impl TalkLayer {
    /// A device's phrase talked about a work now: began it, added words, acted on it, asked about it, answered it.
    pub(super) fn talked(&self, device: &str, work: &str) {
        let now = now_ms();
        let mut talked = self.talked_about.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let marks = talked.entry(device.to_string()).or_default();
        marks.retain(|_, at| now.saturating_sub(*at) <= windows::REMEMBERED);
        marks.insert(work.to_string(), now);
    }

    /// When a device last talked about a work (ms since the epoch): the layer's marks, and what the work's record keeps
    /// of it — begun there, words said there, and for a work no executor is at (held, waiting, ended) its last change:
    /// it changes only when it is talked about, a hold, a look, an answer, its end.
    pub fn talked_at(&self, device: &str, work: &Work) -> Option<u64> {
        let marked = {
            let talked = self.talked_about.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            talked.get(device).and_then(|marks| marks.get(&work.id)).copied()
        };
        let begun = (work.device() == device).then_some(work.started_at);
        let said = work.notes.iter().filter(|note| note.origin.device == device).map(|note| note.at).max();
        let still = !work.going() && !work.state.queued() && super::thinking::last_device(work) == device;
        let changed = still.then_some(work.updated_at);
        [marked, begun, said, changed].into_iter().flatten().max()
    }

    /// The works of a device's context, each with how long ago (ms) the device talked about it.
    pub fn context_of(&self, device: &str, now: u64) -> Vec<(Work, Option<u64>)> {
        self.works
            .all(None, None)
            .into_iter()
            .filter(|work| !work.outside && !work.removed())
            .filter(|work| work.device() == device || super::thinking::last_device(work) == device)
            .filter_map(|work| {
                let ago = self.talked_at(device, &work).map(|at| now.saturating_sub(at));
                let lasts = !work.ended() && !work.state.paused();
                let remembered = ago.is_some_and(|ago| ago <= windows::REMEMBERED);
                (lasts || remembered).then_some((work, ago))
            })
            .collect()
    }

    /// The works of a device's context it talked about, and when (ms since the epoch): the pictures name them so.
    pub fn talked_on(&self, device: &str) -> Vec<(String, u64)> {
        let now = now_ms();
        self.context_of(device, now)
            .into_iter()
            .filter_map(|(work, ago)| Some((work.id, now.saturating_sub(ago?))))
            .collect()
    }

    /// Which work a phrase on a device that names none means, by `sense::pick`: of the works `act` fits (as «Чутьё»'s
    /// moment counts them: going, held, queued or asking), or with no act of every work of the context, an ended one
    /// too — the face's «как там», «покажи», «подробнее» about the thing just made.
    pub fn meant(&self, device: &str, channel: Channel, act: Option<Act>) -> Pick<Work> {
        self.meant_at(device, channel, act, now_ms())
    }

    /// `meant` at a moment (ms since the epoch).
    pub(super) fn meant_at(&self, device: &str, channel: Channel, act: Option<Act>, now: u64) -> Pick<Work> {
        let context = self.context_of(device, now);
        let fit: Vec<(Work, Option<u64>)> = match act {
            Some(act) => {
                let live: Vec<_> = context
                    .iter()
                    .filter(|(work, _)| !work.ended())
                    .map(|(work, ago)| self.work_now_at(device, work, near_of(*ago, channel), *ago))
                    .collect();
                let moment = Moment { works: live, ..Moment::default() };
                let ids: Vec<&str> = moment.fit(act).into_iter().map(|work| work.id.as_str()).collect();
                context.into_iter().filter(|(work, _)| ids.contains(&work.id.as_str())).collect()
            }
            None => context,
        };
        sense::pick(fit, |(_, ago)| near_of(*ago, channel), |(work, _)| work.going(), |(_, ago)| *ago)
            .map(|(work, _)| work)
    }

    /// The work talked about on a device just now that takes words: the next phrase heard there goes on with it
    /// («вдогонку») — the open window never lets it go as noise (the owner's check 65 of 20.12: a correction 1.4 s after
    /// «Передаю агенту» was dropped).
    pub fn near_work(&self, device: &str, channel: Channel) -> Option<Work> {
        match self.meant(device, channel, Some(Act::Add)) {
            Pick::Near(work) => Some(work),
            _ => None,
        }
    }
}

/// Whether a work talked about this long ago is near for a phrase of this channel.
pub fn near_of(ago: Option<u64>, channel: Channel) -> bool {
    ago.is_some_and(|ago| ago <= windows::near(channel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::acts::tests::{going, layer, voice};
    use crate::talk::origin::Origin;
    use crate::talk::works::WorkState;

    /// A work held by the person.
    fn held(layer: &TalkLayer, title: &str) -> Work {
        let work = going(layer, title);
        layer.works.update(&work.id, |work| work.state = WorkState::Paused).unwrap()
    }

    /// Marks a work talked about on a device at `at` (ms since the epoch).
    fn talked_at(layer: &TalkLayer, device: &str, work: &str, at: u64) {
        let mut talked = layer.talked_about.lock().unwrap();
        talked.entry(device.to_string()).or_default().insert(work.to_string(), at);
    }

    #[test]
    fn a_stop_with_two_works_means_the_one_talked_about_just_now_and_asks_when_both_are_older() {
        let (layer, _keeper) = layer();
        let device = voice().device;
        let flights = going(&layer, "перелёты в Бангкок");
        let widget = going(&layer, "виджет погоды");
        let begun = flights.started_at.max(widget.started_at);
        let now = begun + 120_000;
        talked_at(&layer, &device, &flights.id, now - 10_000);
        talked_at(&layer, &device, &widget.id, now - 60_000);
        assert!(
            matches!(layer.meant_at(&device, Channel::Voice, Some(Act::Cancel), now), Pick::Near(work) if work.id == flights.id),
            "talked about 10 s ago: meant"
        );
        // Typed, both are within its two minutes and both are being made: the person is asked, the one talked about
        // last first.
        let Pick::Which(both) = layer.meant_at(&device, Channel::Typed, Some(Act::Cancel), now) else {
            panic!("asked")
        };
        let ids: Vec<String> = both.iter().map(|work| work.id.clone()).collect();
        assert_eq!(ids, [flights.id.clone(), widget.id.clone()]);
        talked_at(&layer, &device, &flights.id, now - 45_000);
        let Pick::Which(both) = layer.meant_at(&device, Channel::Voice, Some(Act::Cancel), now) else {
            panic!("asked")
        };
        assert_eq!(both[0].id, flights.id, "neither near: asked, the one talked about last first");
    }

    #[test]
    fn a_resume_means_the_held_work_and_an_old_hold_is_out_of_the_context() {
        let (layer, _keeper) = layer();
        let device = voice().device;
        let fresh = held(&layer, "рецепты на неделю");
        let old = held(&layer, "отели на Пхукете");
        let now = fresh.updated_at.max(old.updated_at) + windows::REMEMBERED + 60_000;
        talked_at(&layer, &device, &fresh.id, now - 5 * 60_000);
        let Pick::Only(work) = layer.meant_at(&device, Channel::Voice, Some(Act::Resume), now) else {
            panic!("one meant")
        };
        assert_eq!(work.id, fresh.id, "the old hold is out of the context");
        // A going work never fits a resume.
        let going = going(&layer, "письмо Ане");
        assert_eq!(layer.works.get(&going.id).map(|work| work.state), Some(WorkState::Working));
        assert!(
            matches!(layer.meant_at(&device, Channel::Voice, Some(Act::Resume), now), Pick::Only(work) if work.id == fresh.id)
        );
    }

    #[test]
    fn the_thing_just_made_is_in_focus_for_how_it_went_and_words_go_only_to_a_near_work() {
        let (layer, _keeper) = layer();
        let device = voice().device;
        let work = going(&layer, "виджет погоды");
        assert!(layer.near_work(&device, Channel::Voice).is_some_and(|near| near.id == work.id), "begun just now");
        let later = work.started_at + 60_000;
        let add = |channel, now| layer.meant_at(&device, channel, Some(Act::Add), now);
        assert!(matches!(add(Channel::Voice, later), Pick::Only(_)), "a minute ago is not near by voice");
        assert!(matches!(add(Channel::Typed, later), Pick::Near(_)), "typed, two minutes are");
        // Ended: no act of the moment fits it, «как там» and «покажи» still mean it.
        layer.works.update(&work.id, |work| work.state = WorkState::Done);
        assert!(matches!(layer.meant(&device, Channel::Voice, Some(Act::Cancel)), Pick::None));
        assert!(matches!(layer.meant(&device, Channel::Voice, None), Pick::Near(done) if done.id == work.id));
        // Another device has a context of its own.
        let phone = Origin { device: "phone-1".into(), ..voice() };
        assert!(matches!(layer.meant(&phone.device, Channel::Voice, None), Pick::None));
    }
}
