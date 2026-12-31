//! ElevenLabs' voice, for the talk: one phrase is one `POST /v1/text-to-speech/{voice}`, the answer is the sound itself,
//! asked for as WAV at 24 kHz. A voice is named by its id, and which ones an account has is read from the service
//! (elevenlabs.io/docs, «Create speech», read on 29.12.2026). Apps have a client of their own, with the time of each
//! letter (duowave-pc, capabilities/voices.rs). Tried with a key on 29.12.2026.

use anyhow::{bail, Result};
use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Value};

use super::{answered, kind_and_words, Phrase, Says, Sound};
use crate::tts::own_speech::OwnSpeechConfig;
use crate::tts::say_long_numbers::say_long_numbers;
use crate::tts::say_numbers::say_numbers;

pub const URL: &str = "https://api.elevenlabs.io";
/// The quick one of the current models. When ElevenLabs retires it, this is the line to change.
pub const MODEL: &str = "eleven_v4_turbo";
pub const MODELS: &[&str] = &[MODEL, "eleven_v4", "eleven_flash_v2_5", "eleven_multilingual_v2"];
/// George, a voice of the service's own that its documentation speaks by.
pub const VOICE: &str = "JBFqnCBsd6RMkjVDRZzb";

pub struct ElevenLabsVoice {
    http: reqwest::Client,
    url: String,
    key: Option<String>,
    model: String,
}

impl ElevenLabsVoice {
    pub fn new(config: &OwnSpeechConfig, http: reqwest::Client) -> ElevenLabsVoice {
        ElevenLabsVoice {
            http,
            url: format!("{}/v1/text-to-speech", config.base_url.trim_end_matches('/')),
            key: config.api_key.clone(),
            model: config.model.clone(),
        }
    }
}

impl Says for ElevenLabsVoice {
    fn say<'a>(&'a self, phrase: Phrase<'a>) -> BoxFuture<'a, Result<Sound>> {
        async move {
            if !is_id(phrase.voice) {
                bail!("ElevenLabs has no voice with such an id");
            }
            let mut request = self
                .http
                .post(format!("{}/{}", self.url, phrase.voice))
                .query(&[("output_format", "wav_24000")])
                .json(&asked(&self.model, phrase));
            if let Some(key) = &self.key {
                request = request.header("xi-api-key", key);
            }
            let sound = answered(request, "ElevenLabs", told).await?;
            if !sound.starts_with(b"RIFF") {
                bail!("ElevenLabs: no sound in the answer");
            }
            Ok(Sound::Wav(sound))
        }
        .boxed()
    }
}

/// Whether a voice's name may stand in the address of a request.
pub fn is_id(voice: &str) -> bool {
    !voice.is_empty() && voice.chars().all(|one| one.is_ascii_alphanumeric() || matches!(one, '_' | '-'))
}

fn asked(model: &str, phrase: Phrase<'_>) -> Value {
    // What stands in square brackets is a mark for the model («[laughs]»), not a word.
    let mut text = phrase.text.replace(['[', ']'], " ");
    // The quick models of the second generation do not read numbers well.
    if model.contains("flash") {
        text = match phrase.language {
            "ru" => say_numbers(&text),
            language => say_long_numbers(&text, language).unwrap_or(text),
        };
    }
    let mut body = json!({ "text": text, "model_id": model });
    // The service calls Filipino by another name, and finds it by the letters.
    if phrase.language != "tl" {
        body["language_code"] = json!(phrase.language);
    }
    body
}

/// ElevenLabs' words of a refusal: a sentence, a status with a message, or a list of what is wrong in the request.
pub fn told(answer: &Value) -> Option<String> {
    let detail = &answer["detail"];
    match detail {
        Value::String(words) => Some(words.clone()),
        Value::Array(list) => list.first().and_then(|one| kind_and_words(&one["type"], &one["msg"])),
        _ => kind_and_words(&detail["status"], &detail["message"]),
    }
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;

    use super::super::pretend::{service, wav};
    use super::*;

    #[tokio::test]
    async fn a_phrase_is_asked_for_as_elevenlabs_documents_it() {
        let eleven = service(|_| (StatusCode::OK, wav())).await;
        let voice = ElevenLabsVoice::new(&eleven.config(MODEL, VOICE), crate::test_http());
        let phrase = Phrase { text: "Ужин [laughs] в 19:00.", language: "ru", voice: VOICE };
        assert_eq!(voice.say(phrase).await.unwrap(), Sound::Wav(wav().into()));
        let asked = eleven.last();
        assert_eq!(asked.path, "/v1/text-to-speech/JBFqnCBsd6RMkjVDRZzb?output_format=wav_24000");
        assert_eq!(asked.headers["xi-api-key"], "test-key");
        assert_eq!(
            asked.body,
            json!({ "text": "Ужин  laughs  в 19:00.", "model_id": "eleven_v4_turbo", "language_code": "ru" })
        );
        // A voice's name is a part of the address.
        assert!(voice.say(Phrase { voice: "../user", ..phrase }).await.is_err());
        assert_eq!(eleven.asked.lock().unwrap().len(), 1, "nothing was asked for it");
    }

    #[test]
    fn the_quick_models_get_their_numbers_in_words() {
        let body = |model: &str, language: &str, text: &str| asked(model, Phrase { text, language, voice: VOICE });
        assert_eq!(body("eleven_flash_v2_5", "ru", "Код 567.")["text"], "Код пятьсот шестьдесят семь.");
        assert_eq!(body("eleven_flash_v2_5", "de", "Code 567.")["text"], "Code fünfhundertsiebenundsechzig.");
        assert_eq!(body("eleven_v4", "ru", "Код 567.")["text"], "Код 567.");
        assert!(body("eleven_v4", "tl", "Magandang umaga")["language_code"].is_null());
    }

    #[test]
    fn a_refusal_is_told_in_each_form_it_comes_in() {
        let words = |answer: Value| told(&answer).unwrap_or_default();
        assert_eq!(words(json!({ "detail": "Not found" })), "Not found");
        let status = json!({ "detail": { "status": "quota_exceeded", "message": "0 credits left" } });
        assert_eq!(words(status), "quota_exceeded 0 credits left");
        let list = json!({ "detail": [{ "loc": ["body"], "msg": "field required", "type": "missing" }] });
        assert_eq!(words(list), "missing field required");
        assert_eq!(words(json!([])), "");
    }
}
