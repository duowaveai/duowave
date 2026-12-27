//! «Различать голоса» (docs/plans/voices-apart.md): whose voice each phrase was said in. The person's own act — the
//! key, the word, a talk's button — begins the talk's sample with the phrase it opened; what the open microphone hears
//! after it is judged against that sample: the same voice, another's, or nobody can tell. The verdict goes with the
//! phrase (`door::Who::voice`), and Thinking decides with it; here it only keeps a talk from being held up, closed or
//! turned aside by somebody else's words.
//!
//! The sample is in this channel's memory only: never on the disk, never sent, gone ten minutes after the voice was
//! last heard, with the switch off, and when another person signs in. The event log gets the numbers (`talk.voice`),
//! no print and no words.

use std::sync::Arc;
use std::time::Duration;

use futures::future::{BoxFuture, FutureExt, Shared};
use serde_json::{json, Value};
use tokio::time::Instant;

use crate::door::Voice;
use crate::speech::voices::{self, Print, Talker};

/// What reads a voice from speech: 16 kHz mono, −1…1, and how many seconds of it are speech.
pub type VoiceModel = Arc<dyn Fn(&[f32], f32) -> anyhow::Result<Print> + Send + Sync>;

/// The speech the model hears: the last 5 s of a phrase. More tells it little and takes it longer.
const KEEP: usize = 16_000 * 5;

/// The sample goes this long after its voice was last heard, unless a session stands.
const FORGOTTEN: Duration = Duration::from_secs(600);

/// A phrase's print as it comes: the piece's recognizer waits for it.
pub(super) type Reading = Shared<BoxFuture<'static, Option<Print>>>;

/// One phrase's speech so far.
pub(super) struct Saying {
    model: VoiceModel,
    speech: Vec<f32>,
    secs: f32,
}

impl Saying {
    pub(super) fn new(model: VoiceModel) -> Saying {
        Saying { model, speech: Vec::new(), secs: 0.0 }
    }

    /// A piece of the phrase: its speech, without the quiet around it.
    pub(super) fn add(&mut self, pcm: &[i16]) {
        let audio: Vec<f32> = pcm.iter().map(|&sample| f32::from(sample) / 32_768.0).collect();
        let Some((speech, secs)) = voices::speech(&audio) else { return };
        self.speech.extend_from_slice(speech);
        self.speech.drain(..self.speech.len().saturating_sub(KEEP));
        self.secs += secs;
    }

    /// All of a phrase's sound in one.
    pub(super) fn of(model: VoiceModel, pcm: &[i16]) -> Saying {
        let mut saying = Saying::new(model);
        saying.add(pcm);
        saying
    }

    /// The seconds of speech in it.
    pub(super) fn secs(&self) -> f32 {
        self.secs
    }

    /// The model reads the phrase so far, off the channel's thread. None: too little speech to tell a voice by.
    pub(super) fn read(&self) -> Option<Reading> {
        let secs = self.secs.min(KEEP as f32 / 16_000.0);
        if secs < voices::LEAST_SECS {
            return None;
        }
        let (model, speech) = (self.model.clone(), self.speech.clone());
        let read = tokio::task::spawn_blocking(move || match model(&speech, secs) {
            Ok(print) => Some(print),
            Err(error) => {
                tracing::warn!(target: "talk", "the voice of a phrase was not read: {error:#}");
                None
            }
        });
        Some(read.map(|read| read.ok().flatten()).boxed().shared())
    }
}

/// What a phrase's voice was: the verdict it carries to Thinking (none for the person's own act), and the event's
/// numbers.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Judged {
    pub(super) voice: Option<Voice>,
    pub(super) data: Value,
}

/// Whose voice words over the answer are (`Voices::weigh`), and by what numbers.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Weighed {
    pub(super) voice: Voice,
    like: f32,
    secs: f32,
    sample: f32,
}

impl Weighed {
    /// The word of `talk.over` for it.
    pub(super) fn why(&self) -> &'static str {
        match self.voice {
            Voice::Same => "same",
            Voice::Other => "other",
            Voice::Unsure => "unsure",
        }
    }

    pub(super) fn data(self) -> Value {
        data(self.why(), Some(self.like), Some(self.secs), Some(self.sample))
    }
}

/// The voice this channel talks with.
#[derive(Default)]
pub(super) struct Voices {
    talker: Option<Talker>,
    /// When the voice was last heard.
    heard_at: Option<Instant>,
    /// Whose sign-in it was heard under.
    person: Option<String>,
    /// The person began a talk themself, and nothing long enough to know their voice by was said in it yet: the next
    /// phrase of the session is theirs, though the microphone opened by itself.
    began: bool,
}

impl Voices {
    /// A talk begun by the person's own act.
    pub(super) fn begins(&mut self) {
        self.began = true;
    }

    /// The switch is off: nothing is kept.
    pub(super) fn forget(&mut self) {
        *self = Voices::default();
    }

    /// Whether there is a sample to hold a voice against, for this person.
    pub(super) fn knows(&self, person: Option<&str>, standing: bool) -> bool {
        self.talker.is_some() && !self.old(standing) && self.person.as_deref() == person
    }

    /// Whose voice words over the answer are. Nothing is learnt from it: the phrase they begin is judged whole after.
    pub(super) fn weigh(&self, print: &Print, person: Option<&str>, standing: bool) -> Option<Weighed> {
        let talker = self.talker.as_ref().filter(|_| self.knows(person, standing))?;
        let (voice, like) = talker.judge(print);
        Some(Weighed { voice: door_voice(voice), like, secs: print.secs, sample: talker.secs() })
    }

    /// Its voice was last heard too long ago to go by.
    fn old(&self, standing: bool) -> bool {
        !standing && self.heard_at.is_some_and(|at| at.elapsed() >= FORGOTTEN)
    }

    /// Whose voice a phrase is. `own`: the person opened the microphone for it by the key or the word. `print`: none
    /// when it had too little speech, or was not read in time. `standing`: a session stands, and the sample with it.
    pub(super) fn judge(&mut self, print: Option<&Print>, own: bool, person: Option<&str>, standing: bool) -> Judged {
        if self.old(standing) || self.person.as_deref() != person {
            self.talker = None;
        }
        self.person = person.map(str::to_string);
        self.began &= standing;
        let own = own || self.began;
        let Some(print) = print else {
            self.began = own && self.talker.is_none();
            let sample = self.talker.as_ref().map(Talker::secs);
            let (voice, said) = if own { (None, "own") } else { (Some(Voice::Unsure), "unsure") };
            return Judged { voice, data: data(said, None, None, sample) };
        };
        let against = self.talker.as_ref().map(|talker| (talker.judge(print), talker.secs()));
        let found = against.map(|((voice, _), _)| voice);
        if own {
            self.began = false;
            match self.talker.as_mut().filter(|_| found != Some(voices::Voice::Other)) {
                Some(talker) => talker.add(print),
                // Nobody's yet, or somebody else took the key: the talk is theirs from here on.
                None => self.talker = Some(Talker::new(print)),
            }
        } else if let (Some(talker), Some(voices::Voice::Same)) = (self.talker.as_mut(), found) {
            talker.heard(print);
        }
        if own || found == Some(voices::Voice::Same) {
            self.heard_at = Some(Instant::now());
        }
        let voice = (!own).then_some(found.map_or(Voice::Unsure, door_voice));
        let said = if own { "own" } else { found.unwrap_or(voices::Voice::Unsure).as_str() };
        let like = against.map(|((_, like), _)| like);
        Judged { voice, data: data(said, like, Some(print.secs), against.map(|(_, secs)| secs)) }
    }
}

fn door_voice(voice: voices::Voice) -> Voice {
    match voice {
        voices::Voice::Same => Voice::Same,
        voices::Voice::Other => Voice::Other,
        voices::Voice::Unsure => Voice::Unsure,
    }
}

/// The numbers of `talk.voice`: `as` own, same, other or unsure; `like` how alike the two voices are; the seconds of
/// speech in the phrase and in the sample it was held against.
fn data(said: &str, like: Option<f32>, secs: Option<f32>, sample: Option<f32>) -> Value {
    let round = |value: f32| (f64::from(value) * 100.0).round() / 100.0;
    json!({ "as": said, "like": like.map(round), "secs": secs.map(round), "sample": sample.map(round) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn print(alike: f32) -> Print {
        Print::new(vec![alike, (1.0 - alike * alike).sqrt()], 2.0).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn the_person_s_own_phrase_begins_the_talk_and_the_next_are_held_against_it() {
        let mut voices = Voices::default();
        let window = |voices: &mut Voices, alike: f32| voices.judge(Some(&print(alike)), false, None, false).voice;
        assert_eq!(window(&mut voices, 1.0), Some(Voice::Unsure), "nothing to hold it against yet");
        assert_eq!(voices.judge(Some(&print(1.0)), true, None, false).voice, None, "their own act is not judged");
        assert_eq!(window(&mut voices, 0.8), Some(Voice::Same));
        // Far from the phrase of the key and from the one heard after it: a phrase is held against the closer.
        assert_eq!(window(&mut voices, -0.6), Some(Voice::Other));
        assert_eq!(voices.judge(None, false, None, false).voice, Some(Voice::Unsure), "too short to tell");
        // Somebody else presses the key: the talk is theirs now.
        assert_eq!(voices.judge(Some(&print(-0.9)), true, None, false).data["as"], "own");
        assert_eq!(window(&mut voices, 1.0), Some(Voice::Other));
        assert_eq!(window(&mut voices, -0.9), Some(Voice::Same));
    }

    #[tokio::test(start_paused = true)]
    async fn the_sample_goes_ten_minutes_after_its_voice_and_with_the_person() {
        let mut voices = Voices::default();
        voices.judge(Some(&print(1.0)), true, Some("a"), false);
        tokio::time::advance(Duration::from_secs(500)).await;
        assert_eq!(voices.judge(Some(&print(1.0)), false, Some("a"), false).voice, Some(Voice::Same));
        tokio::time::advance(Duration::from_secs(500)).await;
        // Another's words do not keep it.
        assert_eq!(voices.judge(Some(&print(-1.0)), false, Some("a"), false).voice, Some(Voice::Other));
        tokio::time::advance(Duration::from_secs(200)).await;
        assert_eq!(
            voices.judge(Some(&print(1.0)), false, Some("a"), true).voice,
            Some(Voice::Same),
            "a session stands"
        );
        tokio::time::advance(Duration::from_secs(700)).await;
        assert_eq!(voices.judge(Some(&print(1.0)), false, Some("a"), false).voice, Some(Voice::Unsure));
        voices.judge(Some(&print(1.0)), true, Some("a"), false);
        assert_eq!(voices.judge(Some(&print(1.0)), false, Some("b"), false).voice, Some(Voice::Unsure));
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_phrase_of_a_talk_begun_by_its_button_is_the_person_s() {
        let mut voices = Voices::default();
        voices.begins();
        assert_eq!(voices.judge(None, false, None, true).voice, None, "a short one is theirs too");
        assert_eq!(voices.judge(Some(&print(1.0)), false, None, true).voice, None);
        assert_eq!(voices.judge(Some(&print(-1.0)), false, None, true).voice, Some(Voice::Other));
        // A key's short word began the talk: the same.
        let mut voices = Voices::default();
        voices.judge(None, true, None, true);
        assert_eq!(voices.judge(Some(&print(1.0)), false, None, true).voice, None);
        // With no talk standing after it, what the window hears is nobody's for sure.
        let mut voices = Voices::default();
        voices.judge(None, true, None, false);
        assert_eq!(voices.judge(Some(&print(1.0)), false, None, false).voice, Some(Voice::Unsure));
    }

    #[tokio::test]
    async fn a_phrase_is_read_once_it_has_a_second_of_speech() {
        let model: VoiceModel = Arc::new(|speech: &[f32], secs: f32| {
            assert!(speech.len() <= KEEP);
            Print::new(vec![1.0], secs).ok_or_else(|| anyhow::anyhow!("none"))
        });
        let tone = |ms: usize| (0..ms * 16).map(|n| ((n as f32 * 0.3).sin() * 8_000.0) as i16).collect::<Vec<_>>();
        let mut saying = Saying::new(model);
        saying.add(&tone(600));
        assert!(saying.read().is_none());
        saying.add(&tone(600));
        let secs = saying.read().unwrap().await.unwrap().secs;
        assert!((secs - 1.2).abs() < 0.05, "{secs}");
        saying.add(&tone(9_000));
        assert_eq!(saying.read().unwrap().await.unwrap().secs, 5.0, "the last five seconds");
    }
}
