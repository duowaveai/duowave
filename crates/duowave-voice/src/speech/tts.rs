//! Our own synthesis: the speech core's (crates/duowave-speech), with what DuoWave hands it already in.

pub use duowave_speech::tts::*;

pub mod own_speech {
    use std::ops::Deref;
    use std::sync::Arc;

    use duowave_speech::tts::own_speech as core;
    pub use duowave_speech::tts::own_speech::*;

    use crate::core::account::Counted;
    use crate::speech::program;

    /// The core's voice, made with DuoWave's own HTTP client, languages and home.
    pub struct OwnSpeech(core::OwnSpeech);

    impl Deref for OwnSpeech {
        type Target = core::OwnSpeech;

        fn deref(&self) -> &core::OwnSpeech {
            &self.0
        }
    }

    impl OwnSpeech {
        pub fn new(config: OwnSpeechConfig) -> OwnSpeech {
            OwnSpeech(core::OwnSpeech::new(config, program::program()))
        }

        /// Over an HTTP client of its own: a helper's voice (duowave-home, helpers/remote.rs) follows no redirect.
        pub fn with_client(config: OwnSpeechConfig, http: reqwest::Client) -> OwnSpeech {
            OwnSpeech(core::OwnSpeech::new(config, program::with_client(http)))
        }

        /// DuoWave's voice by subscription: its calls are counted on the account's board.
        pub fn counted(
            config: OwnSpeechConfig,
            counted: Counted,
            at_once: usize,
            voice_refused: VoiceRefused,
        ) -> OwnSpeech {
            OwnSpeech(core::OwnSpeech::counted(config, program::program(), Arc::new(counted), at_once, voice_refused))
        }
    }

    #[cfg(test)]
    mod tests;
}
