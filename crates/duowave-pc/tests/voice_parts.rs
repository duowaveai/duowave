//! Pokka, GigaEdge and Supertonic for real: their parts installed by their pins, and a voice server started with them. Run by hand
//! after a pin has changed:
//! `VOICE_PARTS_DIR=<an empty folder> cargo test -p duowave-pc --features pc --test voice_parts -- --ignored --nocapture`.
//! With VOICE_PARTS_MODELS, a folder of their models (`<any name>/config.json`, `<any name>/gigaedge-*.gguf`,
//! `<any name>/vector_estimator.bin`), each
//! voice says a phrase too.
#![cfg(feature = "pc")]

use duowave_pc::core::events::EventBus;
use duowave_pc::speech::tts::managed::{Kit, ManagedTts, ManagedTtsOptions};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PORT: u16 = 18_093;

#[tokio::test]
#[ignore = "downloads the light voice kit, Pokka and audio.cpp into VOICE_PARTS_DIR"]
async fn the_parts_come_by_their_pins_and_speak() {
    let dir = PathBuf::from(std::env::var("VOICE_PARTS_DIR").expect("VOICE_PARTS_DIR is a folder"));
    let models = std::env::var("VOICE_PARTS_MODELS").map(PathBuf::from).ok();
    let options = ManagedTtsOptions {
        dir: dir.join("speech").join("tts"),
        server_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tts-server"),
        models_dir: models.clone().unwrap_or_else(|| dir.join("voices")),
        piper_root: dir.join("piper"),
        port: PORT,
    };
    std::fs::create_dir_all(&options.models_dir).unwrap();
    let tts = ManagedTts::new(options, EventBus::new());
    tts.start();
    for kit in [Kit::Pokka, Kit::GigaEdge, Kit::Supertonic] {
        if !kit.runs_here() {
            println!("{kit:?} is not built for this system");
            continue;
        }
        if tts.installed_for(kit) {
            continue;
        }
        println!("{kit:?}: {:?} MB to come", tts.sizes_now(kit));
        tts.install_kit(kit);
        for _ in 0..1_200 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if tts.installed_for(kit) || tts.status().error.is_some() {
                break;
            }
        }
        assert!(tts.installed_for(kit), "{kit:?}: {:?}", tts.status().error);
    }
    tts.want(true);
    let http = duowave_pc::utils::http::client();
    let base = format!("http://127.0.0.1:{PORT}");
    let mut health = serde_json::Value::Null;
    for _ in 0..120 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if let Ok(answer) = http.get(format!("{base}/health")).send().await {
            health = answer.json().await.unwrap();
            break;
        }
    }
    println!("{health}");
    let has = |part: &str| health["features"].as_array().is_some_and(|all| all.iter().any(|one| one == part));
    for (part, kit) in [("pokka", Kit::Pokka), ("gigaedge", Kit::GigaEdge), ("supertonic", Kit::Supertonic)] {
        assert_eq!(has(part), kit.runs_here(), "{part}");
    }
    if models.is_some() {
        for (model, voice) in [
            ("pokka", "ru-f"),
            ("pokka", "ru"),
            ("pokka", "en-us-f"),
            ("pokka", "en-us-m2"),
            ("pokka", "en-gb-m3"),
            ("gigaedge", "voice_1"),
            ("gigaedge", "voice_2"),
            ("supertonic", "uk-f5"),
            ("supertonic", "uk-m1"),
            ("supertonic", "uk-m4"),
            ("supertonic", "uk-m5"),
        ] {
            if !has(model) {
                continue;
            }
            let input = match voice.split('-').next() {
                Some("en") => "All right, I will remind you in ten minutes.",
                Some("uk") => "Добре, нагадаю за десять хвилин.",
                _ => "Хорошо, напомню через десять минут.",
            };
            let body = serde_json::json!({"model": model, "voice": voice, "input": input});
            let answer = http.post(format!("{base}/v1/audio/speech")).json(&body).send().await.unwrap();
            let status = answer.status();
            let sound = answer.bytes().await.unwrap();
            println!("{model} {voice}: {status}, {} bytes", sound.len());
            assert!(status.is_success() && sound.len() > 40_000, "{}", String::from_utf8_lossy(&sound));
        }
    }
    tts.shutdown().await;
}
