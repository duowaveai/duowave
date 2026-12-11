//! Where a thing's build goes (docs/plans/agent-first.md, stage 5, «What goes»). «Кто строит» is gone: the home's
//! agent makes things through the hand-over, at the Workshop's bench. A build the talk layer still starts itself is the
//! Workshop's own: it starts now while the Workshop has a place (`Works::workshop_places`), else it waits in the queue
//! and starts when a place frees (`run_queue`).

use super::layer::TalkLayer;
use super::pack::{self, fill};
use super::work_tools::{in_sentence, Refusal};
use super::works::{Work, WorkState};

impl TalkLayer {
    /// Whether the Workshop has a place for one more build now (the page «Работы»: `busy` or `next`).
    pub fn build_could_start(&self) -> bool {
        self.works.builds_going() < self.works.workshop_places()
    }

    /// A new build placed: started now, or in the queue. The words said, and whether it started. `wait` is the two
    /// minutes' wait by voice, when the limits hold it.
    pub(super) fn place_build(&self, work: Work, wait: Option<u64>) -> Result<(Work, String, bool), Refusal> {
        let say = &pack::of(self.lang(work.device())).work.say;
        let title = in_sentence(&work.title);
        // Not going until it starts: a new record would hold a place of its own.
        let work = self.works.update(&work.id, |work| work.state = WorkState::Queued).unwrap_or(work);
        if let Some(wait) = wait {
            self.enqueue(&work, Some(wait));
            return Ok((work, fill(say.queued_in, &[("in", &say.duration(wait)), ("title", &title)]), false));
        }
        if !self.build_could_start() {
            self.enqueue(&work, None);
            return Ok((work, fill(say.queued_next, &[("title", &title)]), false));
        }
        let work = self.launch(work)?;
        let said = fill(self.started_words(work.device()), &[("title", &in_sentence(&work.title))]);
        Ok((work, said, true))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::Role;
    use crate::settings::SettingsService;
    use crate::talk::executor::fake::Shelf;
    use crate::talk::executor::Report;
    use crate::talk::origin::{Activator, Origin};
    use crate::talk::works::{Face, WORKSHOP};

    /// A home with the Workshop, its settings in memory.
    fn home() -> Arc<TalkLayer> {
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        layer.keep_words_in(Arc::new(SettingsService::new(db, EventBus::new())));
        layer.add_executor(Shelf::with(&[]));
        layer
    }

    fn admin() -> Origin {
        Origin { role: Some(Role::Admin), ..Origin::computer(Activator::Text) }
    }

    fn start(layer: &TalkLayer, title: &str) -> (Work, String) {
        layer.start_work(admin(), &format!("сделай {title}"), Some(Face::Widget), Some(title), true).unwrap()
    }

    /// The Workshop's places fill, the next build waits in the queue and starts when one ends.
    #[tokio::test]
    async fn builds_fill_the_workshops_places_and_the_next_waits_for_one() {
        let layer = home();
        let places = layer.works().workshop_places();
        let going: Vec<Work> = (0..places).map(|n| start(&layer, &format!("Вещь {n}")).0).collect();
        assert_eq!(layer.works().builds_going(), places);
        let (waiting, said) = start(&layer, "Выручка");
        assert_eq!(layer.works().get(&waiting.id).unwrap().state, WorkState::Queued, "{said}");
        assert!(!layer.build_could_start());
        let target = layer.works().get(&going[0].id).unwrap().target.unwrap();
        layer.heard(WORKSHOP, Report::Ended { target, state: WorkState::Ready, line: None, title: None });
        assert_eq!(layer.works().get(&waiting.id).unwrap().state, WorkState::Working);
    }

    /// A build the full mode put on the desk at once ends done with one line and asks nothing; a failed build offers
    /// no other builder.
    #[tokio::test]
    async fn an_update_put_at_once_asks_nothing_and_a_failed_build_offers_no_other_builder() {
        let layer = home();
        let work = start(&layer, "Курс").0;
        let target = layer.works().get(&work.id).unwrap().target.unwrap();
        layer
            .heard(WORKSHOP, Report::Ended { target: target.clone(), state: WorkState::Done, line: None, title: None });
        let done = layer.works().get(&work.id).unwrap();
        assert_eq!(done.state, WorkState::Done);
        assert_eq!(done.result.map(|result| result.line).as_deref(), Some("«Курс»: новая версия уже на столе."));
        assert_eq!(done.question, None, "nothing asked");
        layer.heard(WORKSHOP, Report::Decided { target, end: crate::talk::works::End::Desk });
        assert_eq!(layer.works().get(&work.id).unwrap().state, WorkState::Done);

        let work = start(&layer, "Погода").0;
        let target = layer.works().get(&work.id).unwrap().target.unwrap();
        let line = Some("Мастерская не начала: нет модели".to_string());
        layer.heard(WORKSHOP, Report::Ended { target, state: WorkState::Failed, line, title: None });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let failed = layer.works().get(&work.id).unwrap();
        assert!(failed.question.as_ref().is_none_or(|question| question.offers.is_empty()), "no builder offered");
        assert!(layer.takers_of(&failed).is_empty());
    }
}
