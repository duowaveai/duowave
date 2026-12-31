use std::sync::Arc;

use anyhow::Result;
use duowave_hearing::line::Line;
use futures::future::BoxFuture;
use tokio_util::sync::CancellationToken;

use super::by_service::ByService;
use super::openai_transcriber::OpenAiTranscriber;
use super::AsrConfig;
use crate::program::Program;
use crate::services;

/// The language of `recognize_heard` for a recording: no one is told, and the engine hears which it is. The household's
/// language is right for what the household says, and wrong for a film in another one.
pub const HEARS_WHICH: &str = "";

pub trait SpeechRecognizer: Send + Sync {
    /// Provider, the model that serves and the address, for logs and health.
    fn description(&self) -> String;
    /// The model that recognises: the one the server says it serves, else the one asked for.
    fn model(&self) -> String;
    fn recognize<'a>(
        &'a self,
        pcm: &'a [i16],
        sample_rate: u32,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<String>>;
    /// Recognizes a spoken command with the language the engine heard, when it tells one: the language of the phrase
    /// (docs/plans/multilingual-speech.md). One that cannot tell answers the text alone, with no language.
    fn recognize_spoken<'a>(
        &'a self,
        pcm: &'a [i16],
        sample_rate: u32,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<super::Heard>> {
        Box::pin(async move {
            let text = self.recognize(pcm, sample_rate, cancel).await?;
            Ok(super::Heard { text, ..super::Heard::default() })
        })
    }
    /// Recognizes with each word's time and the language, where the engine can tell them (the hearing for apps,
    /// `system/hearing` → `recognize`); one that cannot answers the text alone, without words. `language`: the one
    /// spoken, `HEARS_WHICH` for the engine to hear it, none for the household's.
    fn recognize_heard<'a>(
        &'a self,
        pcm: &'a [i16],
        sample_rate: u32,
        language: Option<&'a str>,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<super::Heard>> {
        Box::pin(async move {
            let text = self.recognize(pcm, sample_rate, cancel).await?;
            let language = language.filter(|language| *language != HEARS_WHICH);
            Ok(super::Heard {
                text,
                language: language.map(str::to_string),
                language_by: language.map(|_| super::LanguageBy::Told),
                words: Vec::new(),
            })
        })
    }
    /// A line that hears a command while it is said, for one ear (docs/plans/audio-providers.md, stage 3). None: whole
    /// phrases only.
    fn line(&self) -> Option<Line> {
        None
    }
    /// Quick reachability check for the startup log, which also learns the model that serves; never fails.
    fn probe(&self) -> BoxFuture<'_, String>;
    /// Asks the server again which model it serves, when that is due; never fails. The asking goes on when the
    /// future is dropped: await it only to know it is done.
    fn refresh(&self) -> BoxFuture<'static, ()>;
    /// The server restarted, perhaps with another model: the next refresh asks it.
    fn forget(&self);
    /// Whether it recognises now: the station's chain does not while its home server is away and no cloud is set
    /// up — the request then goes to Yandex, as with recognition off.
    fn available(&self) -> bool {
        true
    }
    /// Whether it recognises at home now (true) or in a cloud (false); None — read it from the configured address.
    fn at_home(&self) -> Option<bool> {
        None
    }
    /// Who of a chain hears at home now, with no way on to a cloud: a recording of a folder closed to clouds is heard
    /// by it alone. None: nobody at home hears, or this is no chain.
    fn home_ear(&self) -> Option<Arc<dyn SpeechRecognizer>> {
        None
    }
}

/// None when recognition is off (ASR_PROVIDER=none).
pub fn create_recognizer(config: &AsrConfig, program: &Program) -> Option<Arc<dyn SpeechRecognizer>> {
    if !config.enabled {
        return None;
    }
    // A service with a form of its own, told by its address. All the others take the common one.
    Some(match services::hears(config, &program.http) {
        Some(service) => Arc::new(ByService::new(config.clone(), service, program.household.clone())),
        None => Arc::new(OpenAiTranscriber::new(config.clone(), program)),
    })
}
