//! DuoWave's voice by subscription (docs/plans/cloud-subscription.md, stage 2): what the account's board learns from it.

use std::sync::Mutex;

use axum::http::HeaderMap;
use axum::routing::post;
use axum::Router;
use serde_json::Value;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::core::account::testing::{example, signed_in};
use crate::core::account::{held_of, Held, HoldWhy, Use};
use crate::speech::audio::pcm::{encode_wav, resample};
use crate::speech::test_audio::voice;

/// What a pretend voice service was asked: the body and the header with the use.
type Asked = Arc<Mutex<Vec<(Value, Option<String>)>>>;

/// A cloud hub's voice: `vera` speaks, `mark` is a voice of another plan, `spent` meets a spent budget.
async fn duowave_voice_server() -> (String, Asked) {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;

    let asked = Asked::default();
    let wav = encode_wav(&resample(&voice(300.0, -20.0), 16000, 22050), 22050);
    let heard = asked.clone();
    let app = Router::new().route(
        "/v1/audio/speech",
        post(move |headers: HeaderMap, body: String| {
            let (heard, wav) = (heard.clone(), wav.clone());
            async move {
                let body: Value = serde_json::from_str(&body).unwrap();
                let mark = headers.get("x-duowave-contract").and_then(|v| v.to_str().ok()).map(str::to_string);
                let voice = body["voice"].as_str().unwrap_or_default().to_string();
                heard.lock().unwrap().push((body, mark));
                match voice.as_str() {
                    "mark" => (StatusCode::FORBIDDEN, [("x-duowave-code", "voice_not_in_plan")]).into_response(),
                    "spent" => (
                        StatusCode::PAYMENT_REQUIRED,
                        [("x-duowave-code", "quota_exhausted"), ("x-budget-pocket", "plan")],
                    )
                        .into_response(),
                    _ => (
                        [
                            ("content-type", "audio/wav"),
                            ("x-budget-pocket", "plan"),
                            ("x-budget-used", "2500000"),
                            ("x-budget-limit", "6000000"),
                        ],
                        wav,
                    )
                        .into_response(),
                }
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, asked)
}

#[tokio::test]
async fn duowaves_voice_marks_its_phrases_counts_them_and_a_refusal_closes_it() {
    let (url, asked) = duowave_voice_server().await;
    let board = signed_in("llm:duowave:key", "https://api.duowave.dev/v1", &example());
    let refused: Arc<Mutex<Vec<String>>> = Arc::default();
    let speech_in = |voice: &str| {
        let refused = refused.clone();
        OwnSpeech::counted(
            OwnSpeechConfig {
                base_url: url.clone(),
                api_key: None,
                model: "duowave-voice".into(),
                voice: voice.into(),
                format: "wav".into(),
                timeout_ms: 20_000,
            },
            Counted::new(board.clone(), Use::Voice),
            6,
            Box::new(move |voice| refused.lock().unwrap().push(voice.to_string())),
        )
    };
    let cancel = CancellationToken::new();

    speech_in("vera").synthesize_wav("Привет.", &cancel).await.unwrap();
    assert_eq!(asked.lock().unwrap()[0].1.as_deref(), Some("2"), "the contract's mark");
    let plan = board.account().unwrap().pocket("plan").map(|pocket| pocket.used);
    assert_eq!(plan, Some(2_500_000), "the answer's headers say what is spent");

    // A voice of another plan: whoever picks the voice is told, and nothing is closed.
    assert!(speech_in("mark").synthesize_wav("Привет.", &cancel).await.is_err());
    assert_eq!(*refused.lock().unwrap(), ["mark"]);
    assert!(board.open_now(Use::Voice));

    // A spent budget: an error of its own kind, and the voice is closed until the account says otherwise.
    let error = speech_in("spent").synthesize_wav("Привет.", &cancel).await.unwrap_err();
    assert_eq!(held_of(&error), Some(Held { usage: Use::Voice, why: HoldWhy::Budget }));
    assert!(!board.open_now(Use::Voice));
}
