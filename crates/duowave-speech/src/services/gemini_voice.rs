//! Gemini's voice. One phrase is one `POST /v1beta/interactions`, its sound comes whole in the JSON of the answer: a WAV
//! at 24 kHz in base64. The text is a transcript for the model to read as it is, and it finds the language by itself
//! (ai.google.dev, «Speech generation», read on 29.12.2026). Tried with a key on 29.12.2026.

use anyhow::{anyhow, bail, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Value};

use super::cards::Sex;
use super::{answered, kind_and_words, Phrase, Says, Sound};
use crate::audio::pcm::{decode_wav, encode_wav};
use crate::tts::own_speech::OwnSpeechConfig;

pub const URL: &str = "https://generativelanguage.googleapis.com/v1beta";
/// The quick one of the two models. When Google retires it, this is the line to change.
pub const MODEL: &str = "gemini-3.8-flash-lite-tts";
pub const MODELS: &[&str] = &[MODEL, "gemini-3.8-flash-tts"];
pub const VOICE: &str = "Kore";
pub const VOICES: &[&str] = &[
    "Kore",
    "Puck",
    "Zephyr",
    "Charon",
    "Fenrir",
    "Leda",
    "Orus",
    "Aoede",
    "Callirrhoe",
    "Autonoe",
    "Enceladus",
    "Iapetus",
    "Umbriel",
    "Algieba",
    "Despina",
    "Erinome",
    "Algenib",
    "Rasalgethi",
    "Laomedeia",
    "Achernar",
    "Alnilam",
    "Schedar",
    "Gacrux",
    "Pulcherrima",
    "Achird",
    "Zubenelgenubi",
    "Vindemiatrix",
    "Sadachbia",
    "Sadaltager",
    "Sulafat",
];

/// The men's voices among them, as Google's own list of these voices tells («Voice options» of Cloud Text-to-Speech, read
/// 30.12.2026). The rest are women's.
const MEN: &[&str] = &[
    "Puck",
    "Charon",
    "Fenrir",
    "Orus",
    "Enceladus",
    "Iapetus",
    "Umbriel",
    "Algieba",
    "Algenib",
    "Rasalgethi",
    "Alnilam",
    "Schedar",
    "Achird",
    "Zubenelgenubi",
    "Sadachbia",
    "Sadaltager",
];

/// Whose voice it sounds like. None: a voice this version does not know.
pub fn sex(voice: &str) -> Option<Sex> {
    let known = VOICES.contains(&voice);
    known.then(|| if MEN.contains(&voice) { Sex::Male } else { Sex::Female })
}
/// The rate of a sound that says no rate of its own.
const RATE: u32 = 24_000;

pub struct GeminiVoice {
    http: reqwest::Client,
    url: String,
    key: Option<String>,
    model: String,
}

impl GeminiVoice {
    pub fn new(config: &OwnSpeechConfig, http: reqwest::Client) -> GeminiVoice {
        GeminiVoice {
            http,
            url: format!("{}/interactions", config.base_url.trim_end_matches('/')),
            key: config.api_key.clone(),
            model: config.model.clone(),
        }
    }
}

impl Says for GeminiVoice {
    fn say<'a>(&'a self, phrase: Phrase<'a>) -> BoxFuture<'a, Result<Sound>> {
        async move {
            let mut request = self.http.post(&self.url).json(&asked(&self.model, phrase));
            if let Some(key) = &self.key {
                request = request.header("x-goog-api-key", key);
            }
            let answer = answered(request, "Gemini", |answer| {
                kind_and_words(&answer["error"]["code"], &answer["error"]["message"])
            });
            let answer: Value =
                serde_json::from_slice(&answer.await?).map_err(|_| anyhow!("Gemini's answer is not JSON"))?;
            Ok(Sound::Wav(sound(&answer)?.into()))
        }
        .boxed()
    }
}

fn asked(model: &str, phrase: Phrase<'_>) -> Value {
    // What stands in angle brackets is a mark for the model («<laugh>»), not a word.
    let text = phrase.text.replace(['<', '>'], " ");
    json!({
        "model": model,
        "input": [{ "type": "user_input", "content": [{ "type": "text", "text": text }] }],
        "response_format": { "type": "audio" },
        "generation_config": { "speech_config": [{ "voice": phrase.voice }] },
    })
}

/// The sound among the steps of an answer, all its parts as one WAV.
fn sound(answer: &Value) -> Result<Vec<u8>> {
    let steps = answer["steps"].as_array().into_iter().flatten().filter(|step| step["type"] == "model_output");
    let parts = steps.flat_map(|step| step["content"].as_array().into_iter().flatten());
    let (mut pcm, mut rate) = (Vec::new(), RATE);
    for part in parts.filter(|part| part["type"] == "audio") {
        let bytes = B64
            .decode(part["data"].as_str().unwrap_or_default())
            .map_err(|error| anyhow!("Gemini's sound is damaged: {error}"))?;
        if bytes.starts_with(b"RIFF") {
            let wav = decode_wav(&bytes)?;
            rate = wav.sample_rate;
            pcm.extend(wav.pcm);
        } else {
            pcm.extend(bytes.as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)));
        }
    }
    if pcm.is_empty() {
        bail!("Gemini: no sound in the answer");
    }
    Ok(encode_wav(&pcm, rate))
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;

    use super::super::pretend::{samples, service, wav};
    use super::*;

    fn phrase(text: &str) -> Phrase<'_> {
        Phrase { text, language: "ru", voice: "Puck" }
    }

    fn with_sound(parts: &[Vec<u8>]) -> Vec<u8> {
        let content: Vec<_> = parts.iter().map(|part| json!({ "type": "audio", "data": B64.encode(part) })).collect();
        let steps = json!([{ "type": "thought" }, { "type": "model_output", "content": content }]);
        json!({ "id": "one", "steps": steps }).to_string().into_bytes()
    }

    #[tokio::test]
    async fn a_phrase_is_asked_for_as_google_documents_it() {
        let gemini = service(|_| (StatusCode::OK, with_sound(&[wav()]))).await;
        let voice = GeminiVoice::new(&gemini.config(MODEL, VOICE), crate::test_http());
        assert_eq!(voice.say(phrase("Ужин <laugh> в 19:00.")).await.unwrap(), Sound::Wav(wav().into()));
        let asked = gemini.last();
        assert_eq!(asked.path, "/interactions");
        assert_eq!(asked.headers["x-goog-api-key"], "test-key");
        assert_eq!(
            asked.body,
            json!({
                "model": "gemini-3.8-flash-lite-tts",
                "input": [{ "type": "user_input", "content": [{ "type": "text", "text": "Ужин  laugh  в 19:00." }] }],
                "response_format": { "type": "audio" },
                "generation_config": { "speech_config": [{ "voice": "Puck" }] },
            })
        );
    }

    #[tokio::test]
    async fn a_sound_in_parts_or_with_no_header_is_one_wav() {
        let raw: Vec<u8> = samples().iter().flat_map(|one| one.to_le_bytes()).collect();
        let gemini = service(move |_| (StatusCode::OK, with_sound(&[wav(), raw.clone()]))).await;
        let voice = GeminiVoice::new(&gemini.config(MODEL, VOICE), crate::test_http());
        let Sound::Wav(sound) = voice.say(phrase("Раз, два.")).await.unwrap() else { panic!("a WAV") };
        assert_eq!(decode_wav(&sound).unwrap().pcm, [samples(), samples()].concat());
    }

    #[tokio::test]
    async fn a_refusal_and_an_answer_with_no_sound_are_told_without_the_phrase() {
        let refused = json!({ "error": { "code": "authentication", "message": "The API key is invalid" } });
        let gemini = service(move |_| (StatusCode::UNAUTHORIZED, refused.to_string().into_bytes())).await;
        let voice = GeminiVoice::new(&gemini.config(MODEL, VOICE), crate::test_http());
        let told = voice.say(phrase("Секрет")).await.unwrap_err().to_string();
        assert_eq!(told, "Gemini: HTTP 401 authentication The API key is invalid");

        let silent = service(|_| (StatusCode::OK, json!({ "steps": [] }).to_string().into_bytes())).await;
        let voice = GeminiVoice::new(&silent.config(MODEL, VOICE), crate::test_http());
        assert_eq!(voice.say(phrase("Секрет")).await.unwrap_err().to_string(), "Gemini: no sound in the answer");
    }
}
