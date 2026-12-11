//! The computer's agents that can build at the Workshop's bench (crates/duowave-pc/src/works/bench.rs) stand behind
//! `BenchSource`. «Кто строит» is gone (docs/plans/agent-first.md, stage 5): the Workshop builds its own drafts, and the
//! home's agent makes things through the hand-over. The bench's plumbing stays for the agent to use when it starts a
//! work.

use std::sync::Arc;

use crate::talk::system::{SystemListener, WorkSystem};

/// Agents outside this crate that can build at the bench: each a work system that can `build`, and their events.
pub trait BenchSource: Send + Sync {
    /// The agents now.
    fn builders(&self) -> Vec<Arc<dyn WorkSystem>>;
    /// Where their events go; once.
    fn listen(&self, listener: SystemListener);
}
