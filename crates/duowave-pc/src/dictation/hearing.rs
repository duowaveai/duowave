//! What hears a dictation (docs/plans/dictation.md, Д1 `hearing.rs`; principle 2): «home» is this computer's own
//! recognition — its worker, never the household's chain, which may go on to a cloud; «cloud» is the cloud the person
//! set up for hearing in the panel (speech/cloud_speech.rs). The dictation never falls back from one to the other:
//! with nothing to hear, it says so.

use std::sync::Arc;

use async_trait::async_trait;
use duowave_hearing::heard::Heard;
use duowave_hearing::recognizer::Recognizer;
use tokio_util::sync::CancellationToken;

use crate::settings::definitions::DictationHearing;
use crate::speech::asr::local::supervisor::LocalAsr;
use crate::speech::asr::speech_recognizer::SpeechRecognizer;
use crate::speech::cloud_speech::CloudSpeech;
use crate::speech::cloud_speech::Side;

/// What can hear on this gateway.
#[derive(Clone, Default)]
pub struct Hearings {
    /// This computer's own recognition, when it hears by itself (the desktop app does by default).
    pub local: Option<Arc<LocalAsr>>,
    /// The cloud set up for hearing in the panel.
    pub cloud: Option<Arc<CloudSpeech>>,
    /// The tests' home: a recognizer and its model's name.
    #[cfg(test)]
    pub test: Option<(Arc<dyn Recognizer>, String)>,
}

/// Why nothing hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deaf {
    /// This computer does not recognise by itself (a gateway with a recognition server of its own).
    NoHome,
    /// The model is not in yet: it is being fetched or loaded.
    NotReady,
    /// No cloud is set up for hearing.
    NoCloud,
}

impl Deaf {
    /// The panel's name for it.
    pub fn name(self) -> &'static str {
        match self {
            Deaf::NoHome => "noHome",
            Deaf::NotReady => "notReady",
            Deaf::NoCloud => "noCloud",
        }
    }
}

/// What hears now for a choice.
pub struct Chosen {
    pub recognizer: Arc<dyn Recognizer>,
    pub at_home: bool,
    /// The model, for the test's line «Распознано … · 0,4 с».
    pub model: String,
}

/// Pieces asked of a cloud at a time: a long dictation does not wait for each answer in turn.
const CLOUD_AT_ONCE: usize = 3;

impl Chosen {
    /// How many pieces it recognises at a time: this computer's model takes one.
    pub fn at_once(&self) -> usize {
        if self.at_home {
            1
        } else {
            CLOUD_AT_ONCE
        }
    }
}

/// «Как в разговоре» as what hears now: this computer when talk hears here, the cloud when talk hears there.
pub fn resolve(choice: DictationHearing, talk: Side) -> DictationHearing {
    match (choice, talk) {
        (DictationHearing::Talk, Side::Cloud) => DictationHearing::Cloud,
        (DictationHearing::Talk, _) => DictationHearing::Home,
        (chosen, _) => chosen,
    }
}

impl Hearings {
    /// What hears for a choice, `Talk` resolved first ([`resolve`]); an unresolved one hears at home.
    pub fn choose(&self, choice: DictationHearing) -> Result<Chosen, Deaf> {
        match choice {
            DictationHearing::Home | DictationHearing::Talk => {
                #[cfg(test)]
                if let Some((recognizer, model)) = &self.test {
                    return Ok(Chosen { recognizer: recognizer.clone(), at_home: true, model: model.clone() });
                }
                let local = self.local.as_ref().ok_or(Deaf::NoHome)?;
                if !local.ready() {
                    return Err(Deaf::NotReady);
                }
                Ok(Chosen { recognizer: Arc::new(local.clone()), at_home: true, model: local.model() })
            }
            DictationHearing::Cloud => {
                let cloud = self.cloud.as_ref().and_then(|cloud| cloud.recognizer()).ok_or(Deaf::NoCloud)?;
                let model = cloud.model();
                Ok(Chosen { recognizer: Arc::new(Cloud(cloud)), at_home: false, model })
            }
        }
    }

    /// Whether the choice can hear now, for the settings.
    pub fn state(&self, choice: DictationHearing) -> Result<String, Deaf> {
        self.choose(choice).map(|chosen| chosen.model)
    }
}

/// Whether a model writes punctuation itself: GigaAM without «e2e» writes none, so the marks' spoken names
/// («запятая») become marks (the language pack's `commands`). Whisper, Parakeet and GigaAM e2e punctuate.
pub fn punctuates(model: &str) -> bool {
    let model = model.to_lowercase();
    !(model.contains("gigaam") && !model.contains("e2e"))
}

/// A cloud recognizer as the dictation's core takes it.
struct Cloud(Arc<dyn SpeechRecognizer>);

#[async_trait]
impl Recognizer for Cloud {
    async fn recognize(
        &self,
        pcm: &[i16],
        sample_rate: u32,
        _words: bool,
        cancel: &CancellationToken,
    ) -> anyhow::Result<Heard> {
        self.0.recognize_heard(pcm, sample_rate, None, cancel).await
    }

    fn ready(&self) -> bool {
        self.0.available()
    }
}

#[cfg(test)]
mod resolve_tests {
    use super::*;

    #[test]
    fn as_in_talk_hears_where_talk_hears_and_a_choice_of_its_own_stays() {
        assert_eq!(resolve(DictationHearing::Talk, Side::Cloud), DictationHearing::Cloud);
        assert_eq!(resolve(DictationHearing::Talk, Side::Here), DictationHearing::Home);
        assert_eq!(resolve(DictationHearing::Home, Side::Cloud), DictationHearing::Home);
        assert_eq!(resolve(DictationHearing::Cloud, Side::Here), DictationHearing::Cloud);
    }
}
