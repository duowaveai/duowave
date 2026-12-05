//! A meeting's notes written by «Мышление» (docs/plans/hearing-core-and-apps.md, «duowave-meetings»): the hearing core
//! asks a `Summarizer`, and DuoWave's is the brain's `write` on the apps' seat — the smart profile's model with the
//! template's instructions, no persona, no history, no tools. The transcript goes to that model: the page says which
//! one, and whether it is out of the house, before the person asks.

use std::sync::Arc;

use async_trait::async_trait;
use duowave_meetings::summaries::{Asked, Summarizer};
use tokio_util::sync::CancellationToken;

use crate::config::ModelProfile;
use crate::dialog::dialog_service::DialogService;

/// Notes need the longer thinking: the smart profile.
const PROFILE: ModelProfile = ModelProfile::Smart;

/// What writes the notes, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writer {
    /// The model's name as the person chose it, or its id.
    pub model: Option<String>,
    /// The transcript leaves the house for it.
    pub in_cloud: bool,
}

/// What the meetings ask for their notes: the brain, or the tests' writer.
pub trait NotesWriter: Summarizer {
    fn writer(&self) -> Writer;
}

/// «Мышление» as the meetings' writer of notes.
pub struct BrainNotes {
    dialog: Arc<DialogService>,
}

impl BrainNotes {
    pub fn new(dialog: Arc<DialogService>) -> Arc<BrainNotes> {
        Arc::new(BrainNotes { dialog })
    }
}

impl NotesWriter for BrainNotes {
    fn writer(&self) -> Writer {
        let now = self.dialog.now(PROFILE);
        Writer { model: now.and_then(|now| now.title.or(now.model)), in_cloud: self.dialog.in_cloud() }
    }
}

#[async_trait]
impl Summarizer for BrainNotes {
    async fn summarize(&self, asked: &Asked<'_>, cancel: &CancellationToken) -> anyhow::Result<String> {
        let prompt = asked.prompt();
        let written = self.dialog.write(PROFILE, None, prompt.system, prompt.user, cancel.clone()).await?;
        if written.text.trim().is_empty() {
            anyhow::bail!("the model wrote nothing");
        }
        Ok(written.text)
    }
}
