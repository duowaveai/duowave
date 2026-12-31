//! The exchange docs/ear.md describes, run against a hub: an ear at home signs in with an access key over plain HTTP,
//! with no paired line. Dictation with PCM and with Opus, a talk with its sounds and buttons, the refusals, and the
//! sample client (examples/ear/ear.py) where Python is installed. What changes here changes the page too.

mod fakes;
mod support;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use duowave::speech::audio::ogg_opus_encoder::{EncodeRate, OpusPcmEncoder};
use duowave::speech::audio::opus_frames;
use duowave::speech::audio::pcm::{encode_wav, resample};
use duowave::speech::test_audio::{silence, voice};
use fakes::{AsrStub, ChatStub};
use futures::channel::mpsc::{unbounded, UnboundedSender};
use reqwest::{RequestBuilder, StatusCode};
use serde_json::{json, Value};
use support::{bearer, message, send, Gateway};

const WORDS: &str = "Который сейчас час?";
const ANSWER: &str = "Сейчас полдень.";

/// A hub that hears, thinks and speaks through stand-ins, and its admin's token.
struct Hub {
    gateway: Gateway,
    admin: String,
    _asr: AsrStub,
    _llm: ChatStub,
}

async fn hub() -> Hub {
    let (asr, llm) = (AsrStub::start().await, ChatStub::start().await);
    asr.set_reply(WORDS);
    llm.set_reply(ANSWER);
    let tts = voice_server().await;
    let gateway = Gateway::start(&[
        ("ASR_PROVIDER", "openai"),
        ("ASR_BASE_URL", asr.url.as_str()),
        ("DIALOG_PROVIDER", "openai"),
        ("LLM_BASE_URL", llm.url.as_str()),
        ("LLM_MODEL", "test-llm"),
        ("TTS_PROVIDER", "own"),
        ("TTS_OWN_URL", tts.as_str()),
    ])
    .await;
    let admin = setup(&gateway).await;
    Hub { gateway, admin, _asr: asr, _llm: llm }
}

async fn voice_server() -> String {
    let wav = encode_wav(&resample(&voice(300.0, -20.0), 16000, 22050), 22050);
    let app = axum::Router::new().route(
        "/v1/audio/speech",
        axum::routing::post(move || {
            let wav = wav.clone();
            async move { ([("content-type", "audio/wav")], wav) }
        }),
    );
    format!("{}/v1", fakes::serve(app).await)
}

async fn setup(gateway: &Gateway) -> String {
    let request = gateway.post("/api/v1/auth/setup").json(&json!({ "password": "admin-password-1" }));
    message(request, StatusCode::CREATED).await["token"].as_str().expect("a token").to_string()
}

fn signed(request: RequestBuilder, key: &str) -> RequestBuilder {
    let (name, value) = bearer(key);
    request.header(name, value)
}

/// An access key with these rights, as an admin makes it.
async fn access_key(hub: &Hub, name: &str, grants: &[&str]) -> String {
    let request =
        signed(hub.gateway.post("/api/v1/api-keys"), &hub.admin).json(&json!({ "name": name, "grants": grants }));
    let made = message(request, StatusCode::CREATED).await;
    made["secret"].as_str().expect("the key's secret").to_string()
}

fn pcm(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|sample| sample.to_le_bytes()).collect()
}

/// A second of quiet, as a microphone has before the person speaks (the hub measures the room on it), then speech.
fn phrase() -> Vec<i16> {
    let mut samples = silence(1000.0);
    samples.extend(voice(1200.0, -20.0));
    samples
}

/// One open ear: what it records goes up, the hub's events come down one line at a time.
struct Ear {
    sound: Option<UnboundedSender<Result<Vec<u8>, std::io::Error>>>,
    recording: Arc<AtomicBool>,
    response: reqwest::Response,
    lines: VecDeque<Value>,
    rest: Vec<u8>,
}

impl Ear {
    async fn open(hub: &Hub, key: &str, query: &str) -> Ear {
        let (sound, body) = unbounded();
        let request = signed(hub.gateway.post(&format!("/api/v1/listen/live?{query}")), key)
            .header("content-type", "application/octet-stream")
            .body(reqwest::Body::wrap_stream(body));
        let response = request.send().await.expect("the hub answers at once");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "application/x-ndjson; charset=utf-8");
        let recording = Arc::new(AtomicBool::new(true));
        Ear { sound: Some(sound), recording, response, lines: VecDeque::new(), rest: Vec::new() }
    }

    /// The samples, then silence, 100 ms every 100 ms, until the ear stops recording.
    fn record(&mut self, samples: Vec<i16>) {
        let (sound, recording) = (self.sound.take().expect("not recording yet"), self.recording.clone());
        tokio::spawn(async move {
            let mut sent = 0;
            while recording.load(Ordering::SeqCst) {
                let mut piece = samples[sent.min(samples.len())..(sent + 1600).min(samples.len())].to_vec();
                piece.resize(1600, 0);
                sent += 1600;
                if sound.unbounded_send(Ok(pcm(&piece))).is_err() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
    }

    /// Bytes as they are, then the body's end: the ear's «done».
    fn send_all(&mut self, bytes: Vec<u8>) {
        let sound = self.sound.take().expect("not recording yet");
        sound.unbounded_send(Ok(bytes)).expect("the body is read");
    }

    fn stop(&self) {
        self.recording.store(false, Ordering::SeqCst);
    }

    /// The next event; None when the stream is over.
    async fn next(&mut self) -> Option<Value> {
        loop {
            if let Some(event) = self.lines.pop_front() {
                return Some(event);
            }
            let chunk = tokio::time::timeout(Duration::from_secs(30), self.response.chunk())
                .await
                .expect("the hub says something within 30 s")
                .expect("the stream reads")?;
            self.rest.extend_from_slice(&chunk);
            while let Some(end) = self.rest.iter().position(|&byte| byte == b'\n') {
                let line: Vec<u8> = self.rest.drain(..=end).collect();
                self.lines.push_back(serde_json::from_slice(&line).expect("a line of JSON"));
            }
        }
    }

    /// Everything until an event the check takes, that one last.
    async fn until(&mut self, check: impl Fn(&Value) -> bool) -> Vec<Value> {
        let mut seen = Vec::new();
        while let Some(event) = self.next().await {
            let done = check(&event);
            seen.push(event);
            if done {
                return seen;
            }
        }
        panic!("the stream ended before what was waited for: {seen:?}");
    }

    async fn ear_id(&mut self) -> String {
        let first = self.next().await.expect("the ear's id first");
        let id = first["ear"].as_str().expect("an ear").to_string();
        assert!(id.starts_with("e-"), "{id}");
        id
    }
}

fn path(ear: &str, what: &str) -> String {
    format!("/api/v1/listen/live/{ear}{what}")
}

#[tokio::test]
async fn an_ear_with_a_key_gets_its_words_as_the_page_says() {
    let hub = hub().await;
    let key = access_key(&hub, "Test ear", &["station.say"]).await;

    // The hub ends the thought itself: words so far, `silence`, the thought with `final`, and the stream ends.
    let mut ear = Ear::open(&hub, &key, "mode=dictate&format=pcm").await;
    ear.ear_id().await;
    ear.record(phrase());
    let events = ear.until(|event| event["silence"] == true).await;
    ear.stop();
    assert!(events.iter().any(|event| event["partial"] == WORDS), "{events:?}");
    let last = ear.until(|event| event["final"] == true).await.pop().unwrap();
    assert_eq!(last["text"], WORDS, "{last}");
    assert_eq!(last["heard"], "home", "{last}");
    assert_eq!(ear.next().await, None, "the stream ends after `final`");

    // The ear says «done» by ending its body: the thought comes with no `silence` before it. Opus goes the same way, as
    // packets each after its length.
    let mut encoder = OpusPcmEncoder::new(EncodeRate::Speech).unwrap();
    let packets = encoder.encode(&phrase()).unwrap();
    let mut ear = Ear::open(&hub, &key, "mode=dictate&format=opus").await;
    ear.ear_id().await;
    ear.send_all(opus_frames::frame(&packets));
    let events = ear.until(|event| event["final"] == true).await;
    assert!(events.iter().all(|event| event.get("silence").is_none()), "{events:?}");
    assert_eq!(events.last().unwrap()["text"], WORDS, "{events:?}");

    // The person's cancel: nothing more comes, and the ear is gone.
    let mut ear = Ear::open(&hub, &key, "mode=dictate&format=pcm").await;
    let id = ear.ear_id().await;
    ear.record(Vec::new());
    let cancel = signed(hub.gateway.delete(&path(&id, "")), &key);
    assert_eq!(message(cancel, StatusCode::OK).await, json!({ "cancelled": true }));
    assert_eq!(ear.next().await, None, "no `final` after the cancel");
    let again = signed(hub.gateway.delete(&path(&id, "")), &key);
    assert_eq!(send(again).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_ear_talks_plays_the_answer_and_ends_as_the_page_says() {
    let hub = hub().await;
    let key = access_key(&hub, "Test ear", &["station.say"]).await;
    let mut ear = Ear::open(&hub, &key, "mode=talk&format=pcm&echo=0").await;
    let id = ear.ear_id().await;
    ear.record(phrase());

    // Every sound is fetched and reported, as the page says, until the hub listens again after the answer.
    let (mut seen, mut answered) = (Vec::new(), false);
    while let Some(event) = ear.next().await {
        if let Some(play) = event.get("play") {
            let sound = play["id"].as_str().expect("an id").to_string();
            assert!(play["ms"].as_u64().is_some_and(|ms| ms > 0), "{play}");
            let fetch = signed(hub.gateway.get(&path(&id, &format!("/play/{sound}"))), &key);
            let response = fetch.send().await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers()["content-type"], "audio/wav");
            assert_eq!(&response.bytes().await.unwrap()[0..4], b"RIFF");
            let report =
                || signed(hub.gateway.post(&path(&id, "/played")), &key).json(&json!({ "id": sound, "end": true }));
            assert_eq!(message(report(), StatusCode::OK).await, json!({ "ok": true }));
            assert_eq!(send(report()).await.0, StatusCode::NOT_FOUND, "a sound is reported once");
        }
        answered |= event["line"] == ANSWER && event["aloud"] == true;
        let listens_again = answered && event["state"] == "window";
        seen.push(event);
        if listens_again {
            break;
        }
    }
    assert!(answered, "the answer is said: {seen:?}");
    assert!(seen.iter().any(|event| event["state"] == "listening"), "{seen:?}");
    assert!(seen.iter().any(|event| event["phrase"] == WORDS), "{seen:?}");
    assert!(seen.iter().any(|event| event["state"] == "speaking"), "{seen:?}");
    assert_eq!(seen.last().unwrap()["why"], "session", "{seen:?}");

    let press = signed(hub.gateway.post(&path(&id, "/press")), &key);
    assert_eq!(message(press, StatusCode::OK).await, json!({ "ok": true }));

    let end = signed(hub.gateway.delete(&path(&id, "")), &key);
    assert_eq!(message(end, StatusCode::OK).await, json!({ "cancelled": true }));
    let last = ear.until(|event| event.get("end").is_some()).await.pop().unwrap();
    assert_eq!(last["end"], "stopped");
    ear.stop();
    assert_eq!(ear.next().await, None, "the stream ends after `end`");
}

#[tokio::test]
async fn a_second_talk_with_the_same_key_moves_it_and_another_key_cannot_touch_it() {
    let hub = hub().await;
    let key = access_key(&hub, "Kitchen ear", &["station.say"]).await;
    let other = access_key(&hub, "Hall ear", &["station.say"]).await;

    let mut first = Ear::open(&hub, &key, "mode=talk&format=pcm").await;
    first.ear_id().await;
    first.record(Vec::new());
    first.until(|event| event["state"] == "listening").await;

    let mut second = Ear::open(&hub, &key, "mode=talk&format=pcm").await;
    let id = second.ear_id().await;
    second.record(Vec::new());
    let last = first.until(|event| event.get("end").is_some()).await.pop().unwrap();
    assert_eq!(last["end"], "moved");

    let theirs = signed(hub.gateway.delete(&path(&id, "")), &other);
    assert_eq!(send(theirs).await.0, StatusCode::NOT_FOUND, "another key's ear is not there for this one");
    let own = signed(hub.gateway.delete(&path(&id, "")), &key);
    assert_eq!(send(own).await.0, StatusCode::OK);
    first.stop();
    second.stop();
}

#[tokio::test]
async fn the_hub_refuses_as_the_page_says() {
    let hub = hub().await;
    let key = access_key(&hub, "Test ear", &["station.say"]).await;
    let viewer = access_key(&hub, "Looks only", &["station.view"]).await;
    let live = |query: &str| hub.gateway.post(&format!("/api/v1/listen/live?{query}"));
    let dictate = "mode=dictate&format=pcm";

    assert_eq!(send(live(dictate)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(send(signed(live(dictate), "vgw_000000000000_nothing")).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(send(signed(live(dictate), &viewer)).await.0, StatusCode::FORBIDDEN);
    for query in ["mode=sing&format=pcm", "mode=talk&format=mp3", "mode=talk&format=pcm&part=x", "mode=dictate"] {
        assert_eq!(send(signed(live(query), &key)).await.0, StatusCode::BAD_REQUEST, "{query}");
    }
    let elsewhere = signed(live(dictate), &key).header("host", "hub.example.com");
    assert_eq!(send(elsewhere).await.0, StatusCode::MISDIRECTED_REQUEST);

    let gone = "e-000000000000";
    for request in [
        hub.gateway.delete(&path(gone, "")),
        hub.gateway.post(&path(gone, "/press")),
        hub.gateway.get(&path(gone, "/play/p-1")),
        hub.gateway.post(&path(gone, "/played")).json(&json!({ "id": "p-1", "end": true })),
    ] {
        assert_eq!(send(signed(request, &key)).await.0, StatusCode::NOT_FOUND);
    }

    // Nothing hears: «Слух» is off.
    let deaf = Gateway::start(&[]).await;
    let admin = setup(&deaf).await;
    for query in ["mode=dictate&format=pcm", "mode=talk&format=pcm"] {
        let request = signed(deaf.post(&format!("/api/v1/listen/live?{query}")), &admin);
        assert_eq!(send(request).await.0, StatusCode::CONFLICT, "{query}");
    }
}

/// `python3`, or `python` where that is its name; None where there is none.
fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|program| {
        std::process::Command::new(program).arg("--version").output().is_ok_and(|output| output.status.success())
    })
}

#[tokio::test]
async fn the_sample_client_says_its_words_and_takes_the_answer() {
    let Some(python) = python() else {
        eprintln!("no Python here: the sample client is not run");
        return;
    };
    let hub = hub().await;
    let key = access_key(&hub, "Sample ear", &["station.say"]).await;
    let file = hub.gateway.dir.path().join("phrase.wav");
    std::fs::write(&file, encode_wav(&phrase(), 16000)).unwrap();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/ear/ear.py");

    let run = |talk: bool| {
        let mut command = tokio::process::Command::new(python);
        command.arg(sample).arg(&hub.gateway.base).arg(&file).env("DUOWAVE_KEY", &key).kill_on_drop(true);
        if talk {
            command.arg("--talk");
        }
        async move {
            let output = tokio::time::timeout(Duration::from_secs(60), command.output()).await;
            let output = output.expect("the sample ends").expect("the sample runs");
            let printed = String::from_utf8_lossy(&output.stdout).into_owned();
            let errors = String::from_utf8_lossy(&output.stderr).into_owned();
            assert!(output.status.success(), "{printed}\n{errors}");
            printed
                .lines()
                .filter(|line| line.starts_with('{'))
                .map(|line| serde_json::from_str::<Value>(line).expect("a line of JSON"))
                .collect::<Vec<_>>()
        }
    };

    let events = run(false).await;
    let last = events.last().expect("events");
    assert_eq!((&last["final"], &last["text"]), (&json!(true), &json!(WORDS)), "{events:?}");

    let events = run(true).await;
    assert!(events.iter().any(|event| event.get("play").is_some()), "{events:?}");
    assert!(events.iter().any(|event| event["line"] == ANSWER), "{events:?}");
    assert_eq!(events.last().expect("events")["end"], "stopped", "{events:?}");
}
