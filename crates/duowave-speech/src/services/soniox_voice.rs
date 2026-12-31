//! Soniox's voice. One phrase is one `POST /tts`, the answer is the sound itself. It is asked for as WAV: the pages do not
//! say what its Opus is packed in, and a WAV is played by a computer at its own rate (docs.soniox.com, «Generate
//! speech», read on 29.12.2026). Every voice speaks every language, the language of the text is named in the request.
//! A key was tried on 29.12.2026 only as far as a refusal: the account had no money.

use anyhow::{bail, Result};
use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Value};

use super::{answered, kind_and_words, Phrase, Says, Sound};
use crate::tts::own_speech::OwnSpeechConfig;

pub const URL: &str = "https://tts-rt.soniox.com";
/// When Soniox retires it, this is the line to change.
pub const MODEL: &str = "tts-rt-v2";
pub const MODELS: &[&str] = &[MODEL];
pub const VOICE: &str = "Maya";
pub const VOICES: &[&str] = &[
    "Maya", "Daniel", "Noah", "Nina", "Emma", "Jack", "Adrian", "Claire", "Grace", "Owen", "Mina", "Kenji", "Rafael",
    "Mateo", "Lucia", "Sofia", "Oliver", "Arthur", "Isla", "Victoria", "Cooper", "Mason", "Ruby", "Elise", "Arjun",
    "Rohan", "Priya", "Meera",
];

pub struct SonioxVoice {
    http: reqwest::Client,
    url: String,
    key: Option<String>,
    model: String,
}

impl SonioxVoice {
    pub fn new(config: &OwnSpeechConfig, http: reqwest::Client) -> SonioxVoice {
        SonioxVoice {
            http,
            url: format!("{}/tts", config.base_url.trim_end_matches('/')),
            key: config.api_key.clone(),
            model: config.model.clone(),
        }
    }
}

impl Says for SonioxVoice {
    fn say<'a>(&'a self, phrase: Phrase<'a>) -> BoxFuture<'a, Result<Sound>> {
        async move {
            let mut request = self.http.post(&self.url).json(&json!({
                "model": self.model,
                "voice": phrase.voice,
                "language": phrase.language,
                "text": phrase.text,
                "audio_format": "wav",
                "sample_rate": 24_000,
            }));
            if let Some(key) = &self.key {
                request = request.bearer_auth(key);
            }
            let sound = answered(request, "Soniox", told).await?;
            if !sound.starts_with(b"RIFF") {
                bail!("Soniox: no sound in the answer");
            }
            Ok(Sound::Wav(sound))
        }
        .boxed()
    }
}

/// Soniox's words of a refusal.
fn told(answer: &Value) -> Option<String> {
    kind_and_words(&answer["error_type"], &answer["error_message"])
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;

    use super::super::pretend::{service, wav};
    use super::*;

    #[tokio::test]
    async fn a_phrase_is_asked_for_as_soniox_documents_it_and_a_refusal_is_told() {
        let soniox = service(|asked| match asked.body["voice"] == "Maya" {
            true => (StatusCode::OK, wav()),
            false => {
                let error =
                    json!({ "error_code": 400, "error_type": "invalid_request", "error_message": "No such voice" });
                (StatusCode::BAD_REQUEST, error.to_string().into_bytes())
            }
        })
        .await;
        let voice = SonioxVoice::new(&soniox.config(MODEL, VOICE), crate::test_http());
        let phrase = Phrase { text: "Ужин в 19:00.", language: "ru", voice: "Maya" };
        assert_eq!(voice.say(phrase).await.unwrap(), Sound::Wav(wav().into()));
        let asked = soniox.last();
        assert_eq!(
            (asked.path.as_str(), &asked.headers["authorization"]),
            ("/tts", &"Bearer test-key".parse().unwrap())
        );
        assert_eq!(
            asked.body,
            json!({
                "model": "tts-rt-v2",
                "voice": "Maya",
                "language": "ru",
                "text": "Ужин в 19:00.",
                "audio_format": "wav",
                "sample_rate": 24_000,
            })
        );
        let refused = voice.say(Phrase { voice: "Nobody", ..phrase }).await.unwrap_err().to_string();
        assert_eq!(refused, "Soniox: HTTP 400 invalid_request No such voice");
    }

    #[tokio::test]
    async fn an_answer_that_is_no_sound_is_a_failure() {
        let soniox = service(|_| (StatusCode::OK, b"<html>".to_vec())).await;
        let voice = SonioxVoice::new(&soniox.config(MODEL, VOICE), crate::test_http());
        let phrase = Phrase { text: "Раз.", language: "ru", voice: "Maya" };
        assert_eq!(voice.say(phrase).await.unwrap_err().to_string(), "Soniox: no sound in the answer");
    }
}
