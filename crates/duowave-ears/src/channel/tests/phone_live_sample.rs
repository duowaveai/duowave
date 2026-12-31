//! The calls both phone apps are tested against (docs/plans/phone-samples): a talk with a live model, event by event as
//! the hub sends it. Another order or another shape than the sample's fails here, so a change of the wire is seen before a
//! phone sees it. `WRITE_PHONE_SAMPLES=1 cargo test -p duowave-ears --lib phone_live_sample` writes them again.

use std::f32::consts::TAU;
use std::path::Path;

use super::live::FakeLive;
use super::phone::hub_live;
use super::phone_live::{exchange, sound, Call, ALOUD};
use super::*;
use crate::channel::listen_live::Format;
use crate::speech::audio::opus::Decoder;
use crate::speech::audio::opus_frames::LengthPrefixed;
use crate::speech::services::live::{Event as Line, Request, VOICE_RATE};

/// The model speaks, faster than it is said, and its words come along. A tone stands for the voice, another one in every
/// answer. `to`: the person's words that it answers by itself.
async fn speaks(call: &Call, ms: u64, hz: f32, words: &[&str], to: Option<&str>) {
    let samples = ms * u64::from(VOICE_RATE) / 1_000;
    let at = |n: u64| ((TAU * hz * n as f32 / VOICE_RATE as f32).sin() * 6_000.0) as i16;
    let sound: Vec<i16> = (0..samples).map(at).collect();
    let mut words = words.iter();
    for piece in sound.chunks(VOICE_RATE as usize / 5) {
        call.model().tell(Line::Sound(piece.to_vec()));
        wait(20).await;
        match (words.next(), to) {
            (Some(words), Some(to)) => call.answers(words, to),
            (Some(words), None) => call.model().tell(Line::Says(words.to_string())),
            (None, _) => {}
        }
        wait(40).await;
    }
}

async fn wait(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

async fn call(script: Script, heard: &[&str], format: Format) -> Call {
    let live = Arc::<FakeLive>::default();
    Call::on(hub_live(script, heard, Some(live.clone())), live, ALOUD, format).await
}

fn asks(id: &str, words: &str) -> Line {
    Line::Asks(Request { id: id.into(), words: words.into(), reading: None })
}

/// All that a call has: answered by the model itself, by DuoWave, cut by a press, words of nobody's, the line that breaks,
/// the usual ear and voice after it.
async fn whole() -> Vec<Value> {
    let script = Script::answering(|phrase| {
        let words = match phrase.text.as_str() {
            "Какая завтра погода?" => "Завтра солнечно.",
            "А в субботу?" => "В субботу дождь.",
            _ => "Сейчас пять часов.",
        };
        vec![Does::say(words), Does::end(Outcome::Answered)]
    });
    let mut call = call(script, &["который час"], Format::Opus).await;
    let model = call.model();

    model.hears("Как");
    wait(200).await;
    model.hears(" дела?");
    wait(400).await;
    speaks(&call, 1_200, 440.0, &["Хорошо, спасибо.", " А у вас?"], Some("Как дела?")).await;
    call.tells(0, true);
    wait(1_200).await;
    call.tells(1_200, false);
    call.state("listening").await;
    model.tell(Line::Aside(exchange("Как дела?", "Хорошо, спасибо. А у вас?")));

    wait(1_000).await;
    model.hears("Какая завтра погода?");
    wait(200).await;
    model.tell(asks("a1", "Какая завтра погода?"));
    until("the answer goes to the model", || model.answered("a1")).await;
    speaks(&call, 2_000, 330.0, &["Завтра солнечно."], None).await;
    call.tells(1_200, true);
    wait(700).await;
    assert!(call.hub.talks.press(&call.phone.ear, "u-1"));
    call.phone.until("silence", |event| event["hush"] == true).await;
    call.state("listening").await;

    wait(1_000).await;
    model.hears("А в субботу?");
    wait(200).await;
    model.tell(asks("a2", "А в субботу?"));
    until("the answer goes to the model", || model.answered("a2")).await;
    speaks(&call, 600, 523.0, &["В субботу дождь."], None).await;
    call.tells(3_200, true);
    wait(600).await;
    call.tells(3_800, false);
    call.state("listening").await;

    wait(2_000).await;
    model.hears("И о погоде");
    call.phone.until("they came to nothing", |event| event["partial"] == "").await;

    model.tell(Line::Over("429 insufficient_quota".into()));
    call.phone.until("why it broke", |event| event.get("problem").is_some()).await;
    call.room.abort();
    call.phone.say(&said(900));
    let play = call.phone.until("our own voice answers", |event| event["play"]["ms"] == 100).await;
    let id = play["play"]["id"].as_str().unwrap().to_string();
    call.phone.until("its line", |event| event.get("line").is_some()).await;
    assert!(call.hub.talks.played(&call.phone.ear, "u-1", &id, true));
    call.phone.until("it listens again", |event| event["state"] == "window").await;
    assert!(call.hub.talks.cancel(&call.phone.ear, "u-1"));
    while call.phone.next().await.is_some() {}
    std::mem::take(&mut call.phone.seen)
}

/// One answer of the model's own, for an app without Opus.
async fn short() -> Vec<Value> {
    let mut call = call(Script::saying("—"), &[], Format::Pcm).await;
    let model = call.model();
    model.hears("Привет");
    wait(400).await;
    speaks(&call, 600, 440.0, &["Здравствуйте!"], Some("Привет")).await;
    call.tells(0, true);
    wait(600).await;
    call.tells(600, false);
    call.state("listening").await;
    assert!(call.hub.talks.cancel(&call.phone.ear, "u-1"));
    while call.phone.next().await.is_some() {}
    std::mem::take(&mut call.phone.seen)
}

/// What is the same from run to run and from computer to computer: a piece of the voice by its length.
fn steady(events: &[Value], format: Format) -> Vec<Value> {
    let mut decoder = Decoder::new(VOICE_RATE, 1).unwrap();
    let mut told = |event: &Value| {
        let mut event = event.clone();
        if event.get("ear").is_some() {
            event["ear"] = "e-000000000001".into();
        }
        if event.get("voice").is_some() {
            let bytes = sound(&event);
            let samples = match format {
                Format::Pcm => bytes.len() / 2,
                Format::Opus => {
                    let packets = LengthPrefixed::new().push(&bytes).unwrap();
                    packets.iter().map(|packet| decoder.decode(packet).unwrap().len()).sum()
                }
            };
            event["voice"]["sound"] = json!({ "ms": samples / (VOICE_RATE as usize / 1_000) });
        }
        event
    };
    events.iter().map(&mut told).collect()
}

fn are_kept(name: &str, events: Vec<Value>, format: Format) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/plans/phone-samples");
    let file = folder.join(format!("{name}.ndjson"));
    if std::env::var_os("WRITE_PHONE_SAMPLES").is_some() {
        let line = |event: &Value| match event.get("ear") {
            Some(_) => json!({ "ear": "e-000000000001" }).to_string() + "\n",
            None => format!("{event}\n"),
        };
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&file, events.iter().map(line).collect::<String>()).unwrap();
        return;
    }
    // The public tree goes without docs/plans (scripts/release/exclude.txt): nothing to compare with there.
    if !folder.is_dir() {
        return;
    }
    let kept = std::fs::read_to_string(&file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
    let kept: Vec<Value> = kept.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let (now, kept) = (steady(&events, format), steady(&kept, format));
    assert_eq!(now, kept, "{name}: the call changed. Tell the phones, then write the samples again");
}

#[tokio::test(start_paused = true)]
async fn the_apps_sample_calls_are_what_this_hub_sends() {
    are_kept("live-call", whole().await, Format::Opus);
    are_kept("live-call-pcm", short().await, Format::Pcm);
}
