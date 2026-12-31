//! Recognition by a server or a service: the speech core's (crates/duowave-speech), with what DuoWave hands it already
//! in. The computer's own engine is added to it on the computer's floor (duowave-pc, speech/asr).

pub use duowave_speech::asr::*;

pub mod speech_recognizer {
    use std::sync::Arc;

    pub use duowave_speech::asr::speech_recognizer::*;

    use crate::config::AsrConfig;

    /// The recognizer the settings ask for; None: recognition is off.
    pub fn create_recognizer(config: &AsrConfig) -> Option<Arc<dyn SpeechRecognizer>> {
        duowave_speech::asr::speech_recognizer::create_recognizer(config, &crate::speech::program::program())
    }
}

pub mod openai_transcriber {
    use std::sync::Arc;

    use duowave_speech::asr::openai_transcriber as core;
    #[cfg(any(test, feature = "testing"))]
    pub use duowave_speech::asr::openai_transcriber::testing;

    use crate::config::AsrConfig;
    use crate::core::account::Counted;
    use crate::speech::program;

    /// Makes the core's transcriber with DuoWave's own HTTP client, language and home.
    pub enum OpenAiTranscriber {}

    #[allow(clippy::new_ret_no_self)]
    impl OpenAiTranscriber {
        pub fn new(config: AsrConfig) -> core::OpenAiTranscriber {
            core::OpenAiTranscriber::new(config, &program::program())
        }

        /// Over an HTTP client of its own: a helper's hearing (duowave-home, helpers/remote.rs) follows no redirect.
        pub fn with_client(config: AsrConfig, http: reqwest::Client) -> core::OpenAiTranscriber {
            core::OpenAiTranscriber::new(config, &program::with_client(http))
        }

        /// DuoWave's hearing by subscription: its calls are counted on the account's board, and a sound longer than
        /// one call carries goes in parts.
        pub fn counted(config: AsrConfig, counted: Counted, max_upload: Option<u64>) -> core::OpenAiTranscriber {
            core::OpenAiTranscriber::counted(config, &program::program(), Arc::new(counted), max_upload)
        }
    }

    #[cfg(test)]
    mod tests;
}
