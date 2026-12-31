//! A recognizer over a service that hears in a form of its own (speech/services): what is ours stays here, the time a
//! phrase may take, the cancel and the language the service is told.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use duowave_hearing::line::Line;
use futures::future::BoxFuture;
use tokio_util::sync::CancellationToken;

use super::speech_recognizer::SpeechRecognizer;
use super::{AsrConfig, Heard};
use crate::program::Household;
use crate::services::{Hears, Recording};

pub struct ByService {
    config: AsrConfig,
    service: Arc<dyn Hears>,
    household: Household,
}

impl ByService {
    pub fn new(config: AsrConfig, service: Arc<dyn Hears>, household: Household) -> ByService {
        ByService { config, service, household }
    }

    /// The language a spoken command is heard in: the one set, else the household's.
    fn spoken(&self) -> Option<String> {
        super::wanted_language(self.config.language.as_deref(), (self.household)())
    }

    async fn hear(&self, recording: Recording<'_>, within: Duration, cancel: &CancellationToken) -> Result<Heard> {
        tokio::select! {
            heard = tokio::time::timeout(within, self.service.hear(recording)) => {
                heard.map_err(|_| anyhow!("no answer in {} s", within.as_secs()))?
            }
            _ = cancel.cancelled() => bail!("recognition cancelled"),
        }
    }
}

impl SpeechRecognizer for ByService {
    fn description(&self) -> String {
        format!("{} via {}", self.config.model, self.config.base_url)
    }

    fn model(&self) -> String {
        self.config.model.clone()
    }

    fn recognize<'a>(
        &'a self,
        pcm: &'a [i16],
        sample_rate: u32,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move { Ok(self.recognize_spoken(pcm, sample_rate, cancel).await?.text) })
    }

    fn recognize_spoken<'a>(
        &'a self,
        pcm: &'a [i16],
        rate: u32,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Heard>> {
        Box::pin(async move {
            let told = self.spoken();
            let recording = Recording { pcm, rate, language: told.as_deref() };
            let within = Duration::from_millis(self.config.timeout_ms);
            Ok(Heard { words: Vec::new(), ..self.hear(recording, within, cancel).await? })
        })
    }

    fn recognize_heard<'a>(
        &'a self,
        pcm: &'a [i16],
        rate: u32,
        language: Option<&'a str>,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Heard>> {
        let language = language.or(self.config.language.as_deref()).filter(|language| !language.is_empty());
        // A long recording has its own time, not a spoken phrase's.
        let seconds = pcm.len() as u64 / u64::from(rate.max(1));
        let within = Duration::from_millis(self.config.timeout_ms.max(30_000).max(seconds * 4_000));
        Box::pin(self.hear(Recording { pcm, rate, language }, within, cancel))
    }

    fn line(&self) -> Option<Line> {
        self.service.line(self.spoken().as_deref())
    }

    /// A trial would be paid for: the first phrase tells.
    fn probe(&self) -> BoxFuture<'_, String> {
        Box::pin(async { "asked with the first phrase".into() })
    }

    fn refresh(&self) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }

    fn forget(&self) {}
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use futures::FutureExt;

    use super::*;
    use crate::asr::HeardWord;

    #[derive(Default)]
    struct Pretend {
        told: Mutex<Vec<Option<String>>>,
        slow: bool,
    }

    impl Hears for Pretend {
        fn hear<'a>(&'a self, recording: Recording<'a>) -> BoxFuture<'a, Result<Heard>> {
            async move {
                self.told.lock().unwrap().push(recording.language.map(str::to_string));
                if self.slow {
                    std::future::pending::<()>().await;
                }
                let words = vec![HeardWord { word: "да".into(), start: 0.0, end: 0.2 }];
                Ok(Heard { text: "да".into(), words, ..Heard::default() })
            }
            .boxed()
        }
    }

    fn recognizer(slow: bool, language: &str) -> (ByService, Arc<Pretend>) {
        let config = AsrConfig {
            language: Some(language.into()),
            timeout_ms: 50,
            ..AsrConfig::for_tests("http://127.0.0.1:8090/v1")
        };
        let service = Arc::new(Pretend { slow, ..Pretend::default() });
        (ByService::new(config, service.clone(), Arc::new(|| None)), service)
    }

    #[tokio::test]
    async fn a_command_is_its_text_and_a_recording_keeps_the_time_of_each_word() {
        let (recognizer, service) = recognizer(false, "ru");
        let cancel = CancellationToken::new();
        let command = recognizer.recognize_spoken(&[0; 1600], 16_000, &cancel).await.unwrap();
        assert_eq!((command.text.as_str(), command.words.len()), ("да", 0));
        let recording = recognizer.recognize_heard(&[0; 1600], 16_000, Some("en"), &cancel).await.unwrap();
        assert_eq!(recording.words.len(), 1);
        // «Hear which it is» tells the service no language.
        recognizer.recognize_heard(&[0; 1600], 16_000, Some(""), &cancel).await.unwrap();
        assert_eq!(*service.told.lock().unwrap(), [Some("ru".to_string()), Some("en".to_string()), None]);
    }

    #[tokio::test]
    async fn a_service_that_is_late_or_not_waited_for_is_let_go() {
        let (recognizer, _) = recognizer(true, "ru");
        let cancel = CancellationToken::new();
        assert!(recognizer.recognize(&[0; 1600], 16_000, &cancel).await.unwrap_err().to_string().contains("no answer"));
        cancel.cancel();
        let left = recognizer.recognize_heard(&[0; 1600], 16_000, None, &cancel).await.unwrap_err();
        assert_eq!(left.to_string(), "recognition cancelled");
    }
}
