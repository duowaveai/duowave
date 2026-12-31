//! What a program's parts recognise with. The program hands them one: this computer's worker
//! ([`crate::local::supervisor::LocalAsr`]), a cloud recognizer of its own, or DuoWave's (`duowave-pc` adapts its
//! recognizers). The dictation and call-notes cores see only this.

use std::sync::Arc;

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use crate::heard::Heard;
use crate::line::Line;
use crate::local::supervisor::LocalAsr;

#[async_trait]
pub trait Recognizer: Send + Sync {
    /// Recognises a whole piece of audio: 16-bit mono PCM at `sample_rate`. `words`: each word's time is wanted too
    /// (call notes); a recognizer that has no times gives the text alone.
    async fn recognize(
        &self,
        pcm: &[i16],
        sample_rate: u32,
        words: bool,
        cancel: &CancellationToken,
    ) -> anyhow::Result<Heard>;

    /// Whether it can recognise now (a model is in, a key is set).
    fn ready(&self) -> bool;

    /// A line to it for one ear, open while the ear is: it hears the sound while it comes. None: it takes whole pieces
    /// only.
    fn line(&self) -> Option<Line> {
        None
    }
}

/// This computer's own worker.
#[async_trait]
impl Recognizer for Arc<LocalAsr> {
    async fn recognize(
        &self,
        pcm: &[i16],
        sample_rate: u32,
        words: bool,
        cancel: &CancellationToken,
    ) -> anyhow::Result<Heard> {
        self.hear(pcm, sample_rate, words, cancel).await
    }

    fn ready(&self) -> bool {
        LocalAsr::ready(self)
    }
}
