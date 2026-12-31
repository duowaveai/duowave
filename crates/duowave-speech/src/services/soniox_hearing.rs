//! Soniox hears a phrase while it is said, and tells the language of each word (docs.soniox.com, «WebSocket API» and
//! «Manual finalization», read on 29.12.2026). A phrase by itself it takes as an uploaded file and a job, so a phrase
//! goes by a line too. A key was tried on 29.12.2026 only as far as a refusal: the account had no money.
//!
//! - It writes the words down as it hears them, final ones once and the others anew each time. Asked to finalize, it
//!   settles all it has heard and says so by a word of its own, `<fin>`.
//! - It counts the time a line is open, not the sound.

use std::time::Duration;

use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use super::line::{Speaks, Told, RATE};
use crate::asr::AsrConfig;

/// A key belongs to one region. This is the one a key is made in unless a person chose another.
pub const URL: &str = "https://stt-rt.soniox.com";
/// When Soniox retires it, this is the line to change.
pub const MODEL: &str = "stt-rt-v6";

/// The silence it wants after the last word before it is asked to finalize. A key let go in the middle of a word leaves
/// none.
const SILENCE: usize = RATE as usize / 5;

pub struct SonioxHearing {
    url: String,
    key: Option<String>,
    model: String,
}

impl SonioxHearing {
    pub fn new(config: &AsrConfig) -> SonioxHearing {
        SonioxHearing {
            url: format!("{}/transcribe-websocket", config.base_url.trim_end_matches('/')),
            key: config.api_key.clone(),
            model: config.model.clone(),
        }
    }
}

impl Speaks for SonioxHearing {
    fn who(&self) -> &'static str {
        "Soniox"
    }

    fn opens(&self, http: &reqwest::Client) -> reqwest::RequestBuilder {
        let request = http.get(&self.url);
        match &self.key {
            Some(key) => request.bearer_auth(key),
            None => request,
        }
    }

    fn begins(&self, language: Option<&str>) -> Message {
        let first = json!({
            "model": self.model,
            "audio_format": "pcm_s16le",
            "sample_rate": RATE,
            "num_channels": 1,
            // A hint: it hears another language all the same.
            "language_hints": language.into_iter().collect::<Vec<_>>(),
            "enable_language_identification": true,
        });
        Message::text(first.to_string())
    }

    fn hears_language(&self) -> bool {
        true
    }

    /// Five hours at most, by the documentation.
    fn lasts(&self) -> Duration {
        Duration::from_secs(4 * 60 * 60)
    }

    fn sound(&self, pcm: &[i16]) -> Message {
        Message::binary(pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect::<Vec<u8>>())
    }

    fn over(&self) -> Vec<Message> {
        vec![self.sound(&[0; SILENCE]), Message::text(json!({ "type": "finalize" }).to_string())]
    }

    fn tells(&self, message: &Value) -> Vec<Told> {
        if let Some(code) = message.get("error_code") {
            // Its codes are those of HTTP: told as such, a refusal by the line reads as one of a request.
            let words = super::kind_and_words(&message["error_type"], &message["error_message"]).unwrap_or_default();
            return vec![Told::Refused(format!("HTTP {code} {words}").trim().to_string())];
        }
        let Some(tokens) = message["tokens"].as_array() else { return Vec::new() };
        let (mut told, mut unsettled, mut whole) = (Vec::new(), String::new(), false);
        for token in tokens {
            let (text, settled) = (token["text"].as_str().unwrap_or_default(), token["is_final"] == true);
            match text {
                "<fin>" => whole = true,
                "<end>" => {}
                _ if settled => {
                    told.push(Told::Settled(text.to_string(), token["language"].as_str().map(str::to_string)));
                }
                _ => unsettled.push_str(text),
            }
        }
        told.push(Told::Unsettled(unsettled));
        if whole {
            told.push(Told::Whole);
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use super::super::line::Lines;
    use super::super::pretend::{line_service, Got};
    use super::super::{Hears, Recording};
    use super::*;

    fn lines(url: &str) -> Lines {
        let config = AsrConfig {
            enabled: true,
            base_url: url.to_string(),
            api_key: Some("test-key".into()),
            model: MODEL.into(),
            language: None,
            prompt: None,
            timeout_ms: 5_000,
            wake_words: Vec::new(),
            local: None,
        };
        Lines::new(SonioxHearing::new(&config), crate::test_http())
    }

    fn token(text: &str, settled: bool, language: &str) -> Value {
        json!({ "text": text, "is_final": settled, "language": language, "confidence": 0.9 })
    }

    fn tokens(tokens: &[Value]) -> Got {
        Got::Text(json!({ "tokens": tokens, "final_audio_proc_ms": 0, "total_audio_proc_ms": 0 }).to_string())
    }

    /// Soniox as its documentation shows it, asked to finalize.
    fn answers(message: &Got) -> Vec<Got> {
        if !matches!(message, Got::Text(text) if text.contains("finalize")) {
            return Vec::new();
        }
        vec![
            tokens(&[token("По", true, "ru"), token("ставь", true, "ru"), token(" Daf", false, "en")]),
            tokens(&[token(" Daft", true, "en"), token(" Pun", true, "en"), token("k", false, "en")]),
            tokens(&[token("k", true, "en"), token(".", true, "en"), json!({ "text": "<fin>", "is_final": true })]),
        ]
    }

    #[tokio::test]
    async fn a_phrase_goes_as_soniox_documents_it_and_its_language_is_heard() {
        let service = line_service(answers).await;
        let pcm: Vec<i16> = (0..4_000).collect();
        let recording = Recording { pcm: &pcm, rate: 16_000, language: Some("uk") };
        let heard = lines(&service.url).hear(recording).await.unwrap();
        assert_eq!(heard.text, "Поставь Daft Punk.");
        assert_eq!(heard.detected(), Some("en"), "it was told Ukrainian, and heard more English letters than Russian");

        let asked = &service.lines()[0];
        assert_eq!(asked.path, "/transcribe-websocket");
        assert_eq!(asked.headers["authorization"], "Bearer test-key");
        let texts = asked.texts();
        assert_eq!(
            serde_json::from_str::<Value>(&texts[0]).unwrap(),
            json!({
                "model": "stt-rt-v6",
                "audio_format": "pcm_s16le",
                "sample_rate": 16000,
                "num_channels": 1,
                "language_hints": ["uk"],
                "enable_language_identification": true,
            })
        );
        assert_eq!(texts[1..], [r#"{"type":"finalize"}"#]);
        let mut sound: Vec<u8> = pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        sound.extend([0; SILENCE * 2]);
        assert_eq!(asked.sound(), sound, "the phrase, and a little silence after it");
    }

    #[tokio::test]
    async fn a_refusal_is_told_in_its_own_words() {
        let service = line_service(|_| {
            let words = "The organization has run out of funds.";
            let refusal = json!({
                "tokens": [], "error_code": 402, "error_type": "organization_balance_exhausted", "error_message": words,
            });
            vec![Got::Text(refusal.to_string()), Got::Close(1000, "")]
        })
        .await;
        let recording = Recording { pcm: &[1; 1_600], rate: 16_000, language: None };
        let why = lines(&service.url).hear(recording).await.unwrap_err().to_string();
        assert_eq!(why, "Soniox: HTTP 402 organization_balance_exhausted The organization has run out of funds.");
    }
}
