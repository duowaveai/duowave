//! Gemini hears a phrase while it is said: its Live API with a model that only transcribes (aistudio.google.com/docs,
//! «Live transcription» and «Live API», read on 29.12.2026). For a short phrase by itself it has no request: a file is
//! uploaded first, so a phrase goes by a line too. Tried with a key on 29.12.2026.
//!
//! - We say where a phrase begins and ends, as a push-to-talk key does there.
//! - It names no `turnComplete` after the words, though its documentation does: `voiceActivity` with `ACTIVITY_END` is the
//!   last word of a phrase, a tenth to a third of a second after our `activityEnd`. A phrase of silence has only that,
//!   and the phrase after a silent one may never get its settled words: the unsettled ones are what there is.
//! - The key goes in the address, there is no other way in the documentation: no address of this line may get into a log
//!   or an error (services/line.rs drops them).
//! - Urdu is not on its list of languages. It is told none then, and hears what it can.

use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use super::line::{Speaks, Told, RATE};
use crate::asr::AsrConfig;

/// When Google retires it, this is the line to change.
pub const MODEL: &str = "gemini-transcribe-live-1";

/// The Live API's method. It lies beside the version of the requests, not under it.
pub(super) const METHOD: &str = "ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";

pub struct GeminiHearing {
    url: String,
    key: String,
    model: String,
}

impl GeminiHearing {
    pub fn new(config: &AsrConfig) -> GeminiHearing {
        let url = config.base_url.trim_end_matches('/').trim_end_matches("/v1beta");
        GeminiHearing {
            url: format!("{url}/{METHOD}"),
            key: config.api_key.clone().unwrap_or_default(),
            model: config.model.clone(),
        }
    }
}

/// A language as its list has it: with a country, and with each country where it has several.
fn codes(language: &str) -> &'static [&'static str] {
    match language {
        "bn" => &["bn-BD", "bn-IN"],
        "de" => &["de-DE"],
        "en" => &["en-US", "en-GB", "en-IN"],
        "es" => &["es-419", "es-US"],
        "fr" => &["fr-FR"],
        "hi" => &["hi-IN"],
        "id" => &["id-ID"],
        "pt" => &["pt-BR", "pt-PT"],
        "ru" => &["ru-RU"],
        "tl" => &["fil-PH"],
        "tr" => &["tr-TR"],
        "uk" => &["uk-UA"],
        "vi" => &["vi-VN"],
        _ => &[],
    }
}

fn message(body: Value) -> Message {
    Message::text(body.to_string())
}

impl Speaks for GeminiHearing {
    fn who(&self) -> &'static str {
        "Gemini"
    }

    fn opens(&self, http: &reqwest::Client) -> reqwest::RequestBuilder {
        http.get(&self.url).query(&[("key", &self.key)])
    }

    fn begins(&self, language: Option<&str>) -> Message {
        message(json!({
            "setup": {
                "model": format!("models/{}", self.model),
                "generationConfig": { "responseModalities": ["TEXT"] },
                "inputAudioTranscription": { "languageCodes": language.map_or(&[][..], codes) },
                "realtimeInputConfig": { "automaticActivityDetection": { "disabled": true } },
            },
        }))
    }

    fn answers(&self) -> bool {
        true
    }

    /// Ten minutes at most, by the documentation.
    fn lasts(&self) -> Duration {
        Duration::from_secs(9 * 60)
    }

    fn phrase(&self) -> Option<Message> {
        Some(message(json!({ "realtimeInput": { "activityStart": {} } })))
    }

    fn sound(&self, pcm: &[i16]) -> Message {
        let bytes: Vec<u8> = pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        let audio = json!({ "data": B64.encode(bytes), "mimeType": format!("audio/pcm;rate={RATE}") });
        message(json!({ "realtimeInput": { "audio": audio } }))
    }

    fn over(&self) -> Vec<Message> {
        vec![message(json!({ "realtimeInput": { "activityEnd": {} } }))]
    }

    fn tells(&self, message: &Value) -> Vec<Told> {
        let mut told = Vec::new();
        if message.get("setupComplete").is_some() {
            told.push(Told::Ready);
        }
        if message.get("goAway").is_some() {
            told.push(Told::Leaves);
        }
        let content = &message["serverContent"];
        // Its words come in pieces of a phrase, each without the space before it.
        let words = |part: &Value| {
            let text = part["text"].as_str().map(str::trim).filter(|text| !text.is_empty())?;
            Some(format!(" {text}"))
        };
        let settled = &content["inputTranscription"];
        if let Some(text) = words(settled) {
            told.push(Told::Settled(text, settled["languageCode"].as_str().map(str::to_string)));
        }
        if let Some(text) = words(&content["interimInputTranscription"]) {
            told.push(Told::Unsettled(text));
        }
        if content["turnComplete"] == true || message["voiceActivity"]["type"] == "ACTIVITY_END" {
            told.push(Told::Whole);
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use duowave_hearing::heard::LanguageBy;

    use super::super::line::Lines;
    use super::super::pretend::{line_service, Got};
    use super::super::{Hears, Recording};
    use super::*;

    fn config(url: &str) -> AsrConfig {
        AsrConfig {
            enabled: true,
            base_url: format!("{url}/v1beta"),
            api_key: Some("test-key".into()),
            model: MODEL.into(),
            language: None,
            prompt: None,
            timeout_ms: 5_000,
            wake_words: Vec::new(),
            local: None,
        }
    }

    fn lines(url: &str) -> Lines {
        Lines::new(GeminiHearing::new(&config(url)), crate::test_http())
    }

    fn content(body: Value) -> Got {
        // Its JSON comes in binary messages.
        Got::Binary(json!({ "serverContent": body }).to_string().into_bytes())
    }

    fn activity(kind: &str) -> Got {
        Got::Binary(json!({ "serverContent": {}, "voiceActivity": { "type": kind } }).to_string().into_bytes())
    }

    /// Gemini as it answered on 29.12.2026: it is ready after the setup, and tells the words once the phrase is over.
    fn answers(message: &Got) -> Vec<Got> {
        let Got::Text(message) = message else { panic!("Gemini takes JSON only") };
        let message: Value = serde_json::from_str(message).unwrap();
        if message.get("setup").is_some() {
            return vec![Got::Binary(json!({ "setupComplete": {} }).to_string().into_bytes())];
        }
        if message.pointer("/realtimeInput/activityEnd").is_none() {
            return Vec::new();
        }
        vec![
            content(json!({ "interimInputTranscription": { "text": "включи свет на" } })),
            content(json!({ "inputTranscription": { "text": "Включи свет", "languageCode": "ru-RU" } })),
            content(json!({ "inputTranscription": { "text": "на кухне." } })),
            content(json!({ "generationComplete": true })),
            activity("ACTIVITY_END"),
        ]
    }

    #[tokio::test]
    async fn words_that_never_settle_are_taken_as_they_are_and_silence_ends_at_once() {
        // What it did after a phrase of silence: the words of the next one stayed unsettled.
        let service = line_service(|message| {
            let Got::Text(message) = message else { panic!("Gemini takes JSON only") };
            let message: Value = serde_json::from_str(message).unwrap();
            let words = || content(json!({ "interimInputTranscription": { "text": "сколько будет 237 * 42?" } }));
            let is_nothing = |audio: &Value| audio["data"].as_str().unwrap().trim_matches(['A', '=']).is_empty();
            match &message["realtimeInput"] {
                Value::Null => vec![Got::Binary(json!({ "setupComplete": {} }).to_string().into_bytes())],
                input if input.get("audio").is_some_and(|audio| !is_nothing(audio)) => vec![words()],
                input if input.get("activityEnd").is_some() => vec![activity("ACTIVITY_END")],
                _ => Vec::new(),
            }
        })
        .await;
        let lines = lines(&service.url);
        let said = |pcm| Recording { pcm, rate: 16_000, language: Some("ru") };
        let began = std::time::Instant::now();
        assert_eq!(lines.hear(said(&[0, 0])).await.unwrap().text, "", "there was nothing to hear");
        assert_eq!(lines.hear(said(&[5, 6, 7])).await.unwrap().text, "сколько будет 237 * 42?");
        assert!(began.elapsed() < Duration::from_secs(3), "nobody waits for more: {:?}", began.elapsed());
    }

    #[tokio::test]
    async fn a_phrase_goes_as_gemini_documents_it() {
        let service = line_service(answers).await;
        let pcm: Vec<i16> = (0..4_000).collect();
        let recording = |language| Recording { pcm: &pcm, rate: 16_000, language };
        let heard = lines(&service.url).hear(recording(Some("ru"))).await.unwrap();
        assert_eq!(heard.text, "Включи свет на кухне.");
        assert_eq!((heard.language.as_deref(), heard.language_by), (Some("ru"), Some(LanguageBy::Told)));

        let asked = service.lines();
        assert_eq!(asked[0].path, format!("/{METHOD}?key=test-key"));
        let messages: Vec<Value> = asked[0].texts().iter().map(|text| serde_json::from_str(text).unwrap()).collect();
        assert_eq!(
            messages[0],
            json!({
                "setup": {
                    "model": "models/gemini-transcribe-live-1",
                    "generationConfig": { "responseModalities": ["TEXT"] },
                    "inputAudioTranscription": { "languageCodes": ["ru-RU"] },
                    "realtimeInputConfig": { "automaticActivityDetection": { "disabled": true } },
                },
            })
        );
        assert_eq!(messages[1], json!({ "realtimeInput": { "activityStart": {} } }));
        assert_eq!(messages[messages.len() - 1], json!({ "realtimeInput": { "activityEnd": {} } }));
        let mut sound = Vec::new();
        for message in &messages[2..messages.len() - 1] {
            let audio = &message["realtimeInput"]["audio"];
            assert_eq!(audio["mimeType"], "audio/pcm;rate=16000");
            sound.extend(B64.decode(audio["data"].as_str().unwrap()).unwrap());
        }
        assert_eq!(sound, pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect::<Vec<u8>>());

        // Told no language, it says which it heard.
        let heard = lines(&service.url).hear(recording(None)).await.unwrap();
        assert_eq!(heard.detected(), Some("ru"));
        let setup: Value = serde_json::from_str(&service.lines()[1].texts()[0]).unwrap();
        assert_eq!(setup["setup"]["inputAudioTranscription"]["languageCodes"], json!([]));
    }

    #[tokio::test]
    async fn a_wrong_key_is_told_without_the_key() {
        let service = line_service(|_| vec![Got::Close(1008, "API key not valid.")]).await;
        let recording = Recording { pcm: &[1; 1_600], rate: 16_000, language: Some("ru") };
        let why = lines(&service.url).hear(recording).await.unwrap_err().to_string();
        assert_eq!(why, "Gemini hung up: 1008 API key not valid.");
        // Nobody at the address at all.
        let nobody = lines("http://127.0.0.1:9");
        let why = format!("{:#}", nobody.hear(recording).await.unwrap_err());
        assert!(!why.contains("test-key") && !why.contains("127.0.0.1:9/"), "{why}");
    }

    #[test]
    fn a_language_goes_with_its_countries() {
        for (code, ..) in crate::languages::LANGUAGES {
            assert!(codes(code).iter().all(|one| one.starts_with(code) || *one == "fil-PH"), "{code}");
        }
        assert!(codes("ur").is_empty(), "not on its list");
    }
}
