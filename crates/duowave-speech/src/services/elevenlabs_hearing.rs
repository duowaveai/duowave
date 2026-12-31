//! ElevenLabs' hearing: a phrase or a whole recording is one `POST /v1/speech-to-text`, the answer has the time of each
//! word and the language heard (elevenlabs.io/docs, «Create transcript», read on 29.12.2026). The sound goes as WAV:
//! the service takes files up to 5 GB, and WAV is the one form that needs no trial. Tried with a key on 29.12.2026.

use anyhow::{anyhow, Result};
use futures::future::BoxFuture;
use futures::FutureExt;
use reqwest::multipart::{Form, Part};
use serde_json::Value;

use super::elevenlabs_voice::told;
use super::{answered, Hears, Recording};
use crate::asr::AsrConfig;
use crate::asr::{Heard, HeardWord, LanguageBy};
use crate::audio::pcm::encode_wav;
use crate::languages::{normalize, LANGUAGES};

/// When ElevenLabs retires it, this is the line to change.
pub const MODEL: &str = "scribe_v3";

pub struct ElevenLabsHearing {
    http: reqwest::Client,
    url: String,
    key: Option<String>,
    model: String,
}

impl ElevenLabsHearing {
    pub fn new(config: &AsrConfig, http: reqwest::Client) -> ElevenLabsHearing {
        ElevenLabsHearing {
            http,
            url: format!("{}/v1/speech-to-text", config.base_url.trim_end_matches('/')),
            key: config.api_key.clone(),
            model: config.model.clone(),
        }
    }
}

impl Hears for ElevenLabsHearing {
    fn hear<'a>(&'a self, recording: Recording<'a>) -> BoxFuture<'a, Result<Heard>> {
        async move {
            let wav = encode_wav(recording.pcm, recording.rate);
            let file = Part::bytes(wav).file_name("speech.wav").mime_str("audio/wav")?;
            let mut form = Form::new()
                .part("file", file)
                .text("model_id", self.model.clone())
                .text("timestamps_granularity", "word")
                // A laugh or a door is no word of the phrase.
                .text("tag_audio_events", "false");
            // The service calls Filipino by another name, and hears it by itself.
            let language = recording.language.filter(|language| *language != "tl");
            if let Some(language) = language {
                form = form.text("language_code", language.to_string());
            }
            let mut request = self.http.post(&self.url).multipart(form);
            if let Some(key) = &self.key {
                request = request.header("xi-api-key", key);
            }
            let answer: Value = serde_json::from_slice(&answered(request, "ElevenLabs", told).await?)
                .map_err(|_| anyhow!("ElevenLabs' answer is not JSON"))?;
            heard(&answer, language)
        }
        .boxed()
    }
}

fn heard(answer: &Value, told: Option<&str>) -> Result<Heard> {
    let text = answer["text"].as_str().ok_or_else(|| anyhow!("ElevenLabs' answer has no text"))?;
    let words = answer["words"].as_array().into_iter().flatten().filter(|word| word["type"] == "word");
    let words = words.filter_map(|word| {
        let (start, end) = (word["start"].as_f64()?, word["end"].as_f64()?);
        Some(HeardWord { word: word["text"].as_str()?.trim().to_string(), start, end })
    });
    let (language, by) = match told {
        Some(told) => (Some(told.to_string()), LanguageBy::Told),
        None => (answer["language_code"].as_str().and_then(two_letters), LanguageBy::Detected),
    };
    Ok(Heard {
        text: text.trim().to_string(),
        language_by: language.is_some().then_some(by),
        language,
        words: words.filter(|word| !word.word.is_empty() && word.end >= word.start).collect(),
    })
}

/// A language as we keep it: the service names it by two letters or by three.
fn two_letters(code: &str) -> Option<String> {
    let code = normalize(code)?;
    if code == "fil" {
        return Some("tl".into());
    }
    let known = LANGUAGES.iter().find(|(_, _, three)| *three == Some(code.as_str()));
    Some(known.map_or(code, |(two, ..)| two.to_string()))
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use serde_json::json;

    use super::super::pretend::{samples, service};
    use super::*;
    use crate::test_http as client;

    fn config(url: &str) -> AsrConfig {
        AsrConfig { api_key: Some("test-key".into()), model: MODEL.into(), ..AsrConfig::for_tests(url) }
    }

    #[tokio::test]
    async fn a_phrase_is_asked_for_as_elevenlabs_documents_it() {
        let answer = json!({ "language_code": "rus", "text": "Включи свет ", "words": [
            { "text": "Включи", "type": "word", "start": 0.1, "end": 0.5 },
            { "text": " ", "type": "spacing", "start": 0.5, "end": 0.6 },
            { "text": "свет", "type": "word", "start": 0.6, "end": 0.9 },
            { "text": "(шум)", "type": "audio_event", "start": 1.0, "end": 1.4 },
        ] });
        let eleven = service(move |_| (StatusCode::OK, answer.to_string().into_bytes())).await;
        let hearing = ElevenLabsHearing::new(&config(&eleven.url), client());
        let samples = samples();
        let recording = Recording { pcm: &samples, rate: 16_000, language: Some("ru") };
        let heard = hearing.hear(recording).await.unwrap();
        assert_eq!((heard.text.as_str(), heard.language.as_deref()), ("Включи свет", Some("ru")));
        assert_eq!(heard.language_by, Some(LanguageBy::Told));
        let words: Vec<_> = heard.words.iter().map(|word| word.word.as_str()).collect();
        assert_eq!(words, ["Включи", "свет"]);
        let asked = eleven.last();
        assert_eq!(asked.path, "/v1/speech-to-text");
        assert_eq!(asked.headers["xi-api-key"], "test-key");
        let field = |name: &str| asked.field(name);
        assert_eq!(field("model_id").as_deref(), Some("scribe_v3"));
        assert_eq!(field("language_code").as_deref(), Some("ru"));
        assert_eq!(field("timestamps_granularity").as_deref(), Some("word"));
        assert!(asked.raw.windows(4).any(|four| four == b"RIFF"), "the sound is a WAV");

        // Told none, the language is the one heard, in our two letters.
        let heard = hearing.hear(Recording { language: None, ..recording }).await.unwrap();
        assert_eq!((heard.language.as_deref(), heard.language_by), (Some("ru"), Some(LanguageBy::Detected)));
        assert_eq!(eleven.last().field("language_code"), None);
    }

    #[test]
    fn a_language_comes_in_our_two_letters() {
        for (said, ours) in [("en", "en"), ("eng", "en"), ("deu", "de"), ("fil", "tl"), ("tgl", "tl"), ("swe", "swe")] {
            assert_eq!(two_letters(said).as_deref(), Some(ours));
        }
        assert_eq!(two_letters(""), None);
    }
}
