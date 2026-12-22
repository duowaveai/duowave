//! Smart Turn (docs/plans/continuous-talk-b9.md, «Along the way»): at each pause of a thought a model reads from the
//! sound alone whether the person's turn is whole. Its chance goes with the piece to its recognizer, and where the
//! words leave the piece hanging a sure chance ends it after the plain wait (layer 7 of
//! docs/plans/continuous-talk-b9-fixes.md, `Thought::by_sound`); elsewhere it decides nothing yet. At the thought's
//! end its chances go into the event log (`talk.endpoint`) beside «Чутьё»'s verdict on each piece's words, whether the
//! sound ended it, and how the ear ended the thought: the numbers tell later where else it may end a turn sooner, or
//! would cut a person off.

use std::sync::Arc;

use futures::future::{BoxFuture, FutureExt, Shared};
use serde_json::{json, Value};

/// What reads a turn's end from its sound: the last 8 s of it, 16 kHz mono, −1…1 → the chance the turn is whole, 0–1.
pub type TurnModel = Arc<dyn Fn(&[f32]) -> anyhow::Result<f32> + Send + Sync>;

/// The sound the model hears: the last 8 s.
const KEEP: usize = 16_000 * 8;

/// The model's chance at one pause, as it comes: the piece's recognizer and the record both wait for it.
pub(super) type Chance = Shared<BoxFuture<'static, Option<f32>>>;

/// One thought's shadow.
pub(super) struct Shadow {
    model: TurnModel,
    /// The thought's sound, its last 8 s at least.
    tail: Vec<i16>,
    /// The samples heard in the thought.
    samples: u64,
    pauses: Vec<Pause>,
    /// «Чутьё»'s verdict on each piece's words, in the pieces' order: short, plain, hanging, wait; and whether the
    /// sound ended a piece the words left hanging.
    ends: Vec<(Option<&'static str>, bool)>,
}

/// A piece cut: its number, when (ms of the thought's sound), and the model's chance as it comes.
struct Pause {
    n: u32,
    ms: u64,
    chance: Chance,
}

impl Shadow {
    pub(super) fn new(model: TurnModel) -> Shadow {
        Shadow { model, tail: Vec::new(), samples: 0, pauses: Vec::new(), ends: Vec::new() }
    }

    /// The microphone's frame.
    pub(super) fn heard(&mut self, frame: &[i16]) {
        self.samples += frame.len() as u64;
        self.tail.extend_from_slice(frame);
        if self.tail.len() > 2 * KEEP {
            self.tail.drain(..self.tail.len() - KEEP);
        }
    }

    /// Piece `n` was cut: the model reads the sound up to now, off the channel's thread. Its chance, for the piece's
    /// recognizer.
    pub(super) fn cut(&mut self, n: u32) -> Chance {
        let from = self.tail.len().saturating_sub(KEEP);
        let audio: Vec<f32> = self.tail[from..].iter().map(|&sample| f32::from(sample) / 32_768.0).collect();
        let model = self.model.clone();
        let chance = tokio::task::spawn_blocking(move || match model(&audio) {
            Ok(chance) => Some(chance),
            Err(error) => {
                tracing::warn!(target: "talk", "Smart Turn did not read the pause: {error}");
                None
            }
        })
        .map(|read| read.ok().flatten())
        .boxed()
        .shared();
        self.pauses.push(Pause { n, ms: self.samples * 1000 / 16_000, chance: chance.clone() });
        chance
    }

    /// «Чутьё»'s verdict on the next piece's words, and whether the sound ended it where they left it hanging.
    pub(super) fn judged(&mut self, end: Option<&'static str>, by_sound: bool) {
        self.ends.push((end, by_sound));
    }

    /// The event's data, once every chance is in: each piece with its chance and «Чутьё»'s verdict (`sound` when the
    /// sound ended a piece the words left hanging), and how the ear ended the thought.
    pub(super) async fn data(self, ending: &str) -> Value {
        let Shadow { pauses, ends, .. } = self;
        let mut pieces = Vec::with_capacity(pauses.len());
        for (i, pause) in pauses.into_iter().enumerate() {
            let chance = pause.chance.await.map(|chance| (f64::from(chance) * 1000.0).round() / 1000.0);
            let (end, by_sound) = ends.get(i).copied().unwrap_or((None, false));
            let mut piece = json!({ "n": pause.n, "ms": pause.ms, "chance": chance, "end": end });
            if by_sound {
                piece["sound"] = json!(true);
            }
            pieces.push(piece);
        }
        json!({ "pieces": pieces, "ending": ending })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn each_cut_is_read_from_the_last_eight_seconds_and_written_beside_the_words_verdict() {
        let lengths = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = lengths.clone();
        let model: TurnModel = Arc::new(move |audio: &[f32]| {
            seen.lock().unwrap().push(audio.len());
            Ok(if audio.len() < KEEP { 0.2 } else { 0.9 })
        });
        let mut shadow = Shadow::new(model);
        let first: Vec<i16> = std::iter::repeat_n(1000, 16_000 * 3).collect();
        let second: Vec<i16> = std::iter::repeat_n(-1000, 16_000 * 20).collect();
        shadow.heard(&first);
        assert_eq!(shadow.cut(1).await, Some(0.2), "the piece's recognizer gets the chance too");
        shadow.judged(Some("hanging"), false);
        shadow.heard(&second);
        assert_eq!(shadow.cut(2).await, Some(0.9));
        shadow.judged(Some("hanging"), true);
        let data = shadow.data("silence").await;
        assert_eq!(*lengths.lock().unwrap(), [16_000 * 3, KEEP], "the last 8 s at most");
        assert_eq!(data["ending"], "silence");
        assert_eq!(data["pieces"][0], json!({ "n": 1, "ms": 3000, "chance": 0.2, "end": "hanging" }));
        assert_eq!(data["pieces"][1], json!({ "n": 2, "ms": 23000, "chance": 0.9, "end": "hanging", "sound": true }));
    }

    #[tokio::test]
    async fn a_model_that_fails_leaves_the_chance_empty() {
        let model: TurnModel = Arc::new(|_: &[f32]| Err(anyhow::anyhow!("no model")));
        let mut shadow = Shadow::new(model);
        shadow.heard(&[0; 1600]);
        assert_eq!(shadow.cut(1).await, None);
        let data = shadow.data("short").await;
        assert_eq!(data["pieces"][0]["chance"], Value::Null);
        assert_eq!(data["pieces"][0]["end"], Value::Null, "no verdict came");
    }
}
