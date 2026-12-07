//! The Workshop's batches in the background (docs/plans/widgets-apps.md, stage 3): a batch the home's own words gave
//! to the Workshop («Всегда так» on a shape's question) becomes a thing it makes, as the worker gives a batch to an
//! agent (`talk/agent_events.rs`).
//!
//! - **Who asked:** the person at the chain's root, in the chat of the batch's key.
//! - **What it makes:** the shape the words named (`turn.how`), a widget by default. A desk here has no set of its own:
//!   it is one widget by the recipe «Рабочая панель».

use std::sync::{Arc, Weak};

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use crate::inbox::keys;
use crate::inbox::worker::{Ended, Executor, Turn};
use crate::talk::background::person_of;
use crate::talk::shape::{Shape, Shaped};
use crate::talk::thinking::People;
use crate::talk::work_tools::Refusal;
use crate::talk::works::Face;
use crate::talk::{Activator, Origin, TalkLayer};

/// The worker's executor `workshop`.
pub struct WorkshopTasks {
    talk: Weak<TalkLayer>,
    people: People,
}

impl WorkshopTasks {
    pub fn new(talk: &Arc<TalkLayer>, people: People) -> Arc<WorkshopTasks> {
        Arc::new(WorkshopTasks { talk: Arc::downgrade(talk), people })
    }
}

#[async_trait]
impl Executor for WorkshopTasks {
    async fn turn(&self, turn: Turn, _stop: CancellationToken) -> Ended {
        let Some(talk) = self.talk.upgrade() else { return Ended::Retry("the talk is not running".into()) };
        let principal = (self.people)(person_of(&turn.root));
        let thread = keys::thread_of(&turn.key).map(str::to_string);
        let origin = Origin::computer(Activator::Text).in_thread(thread).of(&principal);
        let shape = turn.how.as_deref().and_then(Shape::parse).filter(|shape| shape.built()).unwrap_or_default();
        let shaped = Shaped { by: Some("words".into()), ..Shaped::of(shape) };
        let brief = turn.merged();
        let begun = match shape {
            Shape::Desk => talk.start_set(origin, &brief, &shaped),
            _ => talk.start_shaped(origin, &brief, Some(Face::Widget), None, true, &shaped),
        };
        match begun {
            Ok((work, _)) => Ended::Done(format!("work {}", work.id)),
            Err(Refusal::Failed(error)) => Ended::Retry(error),
            Err(other) => Ended::Fail(format!("{other:?}")),
        }
    }
}
