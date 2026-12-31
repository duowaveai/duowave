//! DuoWave's hearing by subscription (docs/plans/cloud-subscription.md, stage 2): what the account's board learns from it.

use tokio_util::sync::CancellationToken;

use super::testing::{Reply, ScriptedServer};
use super::*;
use crate::core::account::testing::{example, signed_in};
use crate::core::account::{held_of, Held, HoldWhy, Use};

fn marked(status: u16, headers: &[(&'static str, &str)], body: &str) -> Reply {
    Reply::Marked {
        status,
        headers: headers.iter().map(|(name, value)| (*name, value.to_string())).collect(),
        body: body.to_string(),
    }
}

#[tokio::test]
async fn duowaves_hearing_marks_its_calls_counts_them_and_a_refusal_closes_it() {
    let server = ScriptedServer::start().await;
    let board = signed_in("llm:duowave:key", "https://api.duowave.dev/v1", &example());
    let asr = OpenAiTranscriber::counted(
        AsrConfig {
            enabled: true,
            base_url: format!("{}/v1", server.origin),
            api_key: None,
            model: "duowave-hearing".into(),
            language: None,
            prompt: None,
            timeout_ms: 8000,
            wake_words: vec![],
            local: None,
        },
        Counted::new(board.clone(), Use::Hearing),
        None,
    );
    let budget = [("x-budget-pocket", "plan"), ("x-budget-used", "3000000"), ("x-budget-limit", "6000000")];
    server.then(marked(200, &budget, r#"{"text":"привет"}"#));
    let heard = asr.recognize_spoken(&[0; 1600], 16_000, &CancellationToken::new()).await.unwrap();
    assert_eq!(heard.text, "привет");
    assert!(server.requests.lock().unwrap()[0].head.to_ascii_lowercase().contains("x-duowave-contract: 2"));
    let plan = board.account().unwrap().pocket("plan").map(|pocket| pocket.used);
    assert_eq!(plan, Some(3_000_000), "the answer's headers say what is spent");

    // The cloud hub hears with the model it is asked for: its list of models is never read for that.
    asr.refresh().await;
    assert_eq!(server.count(), 1);

    // The budget is spent: an error of its own kind, and the hearing is closed until the account says otherwise.
    let spent = [
        ("x-duowave-code", "quota_exhausted"),
        ("x-budget-pocket", "plan"),
        ("x-budget-used", "6000000"),
        ("x-budget-limit", "6000000"),
    ];
    server.then(marked(402, &spent, r#"{"error":{"message":"The budget is spent."}}"#));
    let error = asr.recognize_spoken(&[0; 1600], 16_000, &CancellationToken::new()).await.unwrap_err();
    assert_eq!(held_of(&error), Some(Held { usage: Use::Hearing, why: HoldWhy::Budget }));
    assert!(!board.open_now(Use::Hearing));
    assert!(board.open_now(Use::Agent), "another use has a pocket of its own");
}
