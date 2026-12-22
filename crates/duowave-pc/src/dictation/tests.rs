//! Dictation with a fake app (port.rs, `fake`) and a recognizer that says what it is told: the gestures open the
//! microphone, the text goes where the field allows, nothing goes anywhere from a password field or without a hearing,
//! the test shows instead of inserting, and the journal never gets the words.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use duowave_dictation::gesture::{Gesture, KeyInput, Mode};
use duowave_hearing::heard::Heard;
use duowave_hearing::recognizer::Recognizer;
use duowave_hearing::vad::energy_vad::EnergyVadEngine;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use super::hearing::Hearings;
use super::port::fake::FakePort;
use super::port::{self, Field, Tone};
use super::*;
use crate::core::events::EventBus;
use crate::settings::definitions::{Dictation, DictationHearing, DICTATION};
use crate::settings::SettingsService;
use crate::storage::Db;

/// Says its phrases in turn, one a piece.
struct Scripted(Mutex<VecDeque<&'static str>>);

#[async_trait]
impl Recognizer for Scripted {
    async fn recognize(&self, _: &[i16], _: u32, _: bool, _: &CancellationToken) -> anyhow::Result<Heard> {
        let text = self.0.lock().unwrap().pop_front().unwrap_or("").to_string();
        Ok(Heard { text, language: Some("ru".into()), language_by: None, words: Vec::new() })
    }

    fn ready(&self) -> bool {
        true
    }
}

struct Rig {
    service: Arc<DictationService>,
    port: Arc<FakePort>,
    shown: broadcast::Receiver<Shown>,
}

fn rig_with(settings: Dictation, phrases: &[&'static str], hearing: bool) -> Rig {
    let store = Arc::new(SettingsService::new(Arc::new(Db::memory()), EventBus::new()));
    store.set(&DICTATION, &settings, None).unwrap();
    let service = DictationService::new(store, Arc::new(EnergyVadEngine::new(-45.0)));
    let port = FakePort::new();
    service.use_port(port.clone());
    if hearing {
        let scripted: Arc<dyn Recognizer> = Arc::new(Scripted(Mutex::new(phrases.iter().copied().collect())));
        service.set_hearings(Hearings { test: Some((scripted, "gigaam-v3-e2e-rnnt".into())), ..Hearings::default() });
    }
    service.start();
    let shown = service.subscribe();
    Rig { service, port, shown }
}

fn on() -> Dictation {
    Dictation { on: true, sounds: true, ..Dictation::default() }
}

fn rig(phrases: &[&'static str]) -> Rig {
    rig_with(on(), phrases, true)
}

fn tone(millis: usize) -> Vec<i16> {
    let n = millis * 16;
    (0..n).map(|i| ((i as f64 * 300.0 * std::f64::consts::TAU / 16000.0).sin() * 8000.0) as i16).collect()
}

fn silence(millis: usize) -> Vec<i16> {
    vec![0; millis * 16]
}

impl Rig {
    /// Speaks into the open microphone, a chunk at a time.
    async fn say(&self, parts: &[Vec<i16>]) {
        let frames = self.port.frames().expect("the microphone is open");
        for part in parts {
            for chunk in part.chunks(1600) {
                frames.send(chunk.to_vec()).await.unwrap();
                tokio::task::yield_now().await;
            }
        }
    }

    /// What the pill hears until the dictation's end.
    async fn until_end(&mut self) -> Vec<Shown> {
        let mut seen = Vec::new();
        loop {
            let shown = tokio::time::timeout(Duration::from_secs(30), self.shown.recv())
                .await
                .expect("the dictation ends")
                .expect("the stream goes on");
            let end = matches!(shown, Shown::Done { .. } | Shown::Tried { .. });
            seen.push(shown);
            if end {
                return seen;
            }
        }
    }
}

fn ending(seen: &[Shown]) -> Ending {
    match seen.last() {
        Some(Shown::Done { ending, .. }) => *ending,
        other => panic!("no ending: {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_held_key_dictates_into_the_field_and_the_last_dictation_stays_in_memory() {
    let mut rig = rig(&["Привет, мир."]);
    assert_eq!(rig.port.state().watched.as_deref(), Some(Dictation::default().key.as_str()), "the key is watched");
    rig.service.act(Gesture::Start(Mode::Hold));
    assert_eq!(rig.port.state().opened, 1, "the microphone opened");
    assert!(rig.port.state().escape_held, "Esc cancels while dictating");
    rig.say(&[tone(1000), silence(300)]).await;
    rig.service.act(Gesture::Finish);
    let seen = rig.until_end().await;
    assert!(matches!(seen.first(), Some(Shown::Listening { hands_free: false, trying: false, .. })));
    assert_eq!(ending(&seen), Ending::Inserted);
    let state = rig.port.state();
    assert_eq!(state.inserted, vec!["Привет, мир.".to_string()]);
    assert!(state.copied.is_empty(), "a field DuoWave sees gets the clipboard back");
    assert_eq!(state.tones.first(), Some(&Tone::Start));
    assert!(state.tones.contains(&Tone::Stop));
    assert!(!state.escape_held);
    drop(state);
    let last = rig.service.last().expect("the last dictation");
    assert_eq!(last.text, "Привет, мир.");
    assert_eq!(last.ending, Ending::Inserted);
    assert!(!rig.service.dictating());
}

#[tokio::test(start_paused = true)]
async fn a_password_field_never_opens_the_microphone() {
    let mut rig = rig(&["секрет"]);
    rig.port.state().field = Some(Field::Password);
    rig.service.act(Gesture::Start(Mode::Hold));
    let seen = rig.until_end().await;
    assert_eq!(ending(&seen), Ending::PasswordField);
    assert_eq!(rig.port.state().opened, 0);
    assert!(rig.port.state().pill, "the pill says why");
    assert!(rig.port.state().tones.contains(&Tone::Nothing));
}

#[tokio::test(start_paused = true)]
async fn without_a_hearing_nothing_listens_and_home_never_goes_to_the_cloud() {
    let mut rig = rig_with(on(), &[], false);
    rig.service.act(Gesture::Start(Mode::Hold));
    assert_eq!(ending(&rig.until_end().await), Ending::NoHome);
    assert_eq!(rig.port.state().opened, 0);

    let mut rig = rig_with(Dictation { hearing: DictationHearing::Cloud, ..on() }, &[], false);
    rig.service.act(Gesture::Start(Mode::Hold));
    assert_eq!(ending(&rig.until_end().await), Ending::NoCloud);
    assert_eq!(rig.port.state().opened, 0);
}

#[tokio::test(start_paused = true)]
async fn a_field_changed_meanwhile_gets_nothing_and_the_text_waits_in_the_clipboard() {
    let mut rig = rig(&["Купить молоко"]);
    rig.port.state().same_field = false;
    rig.service.act(Gesture::Start(Mode::Hold));
    rig.say(&[tone(800), silence(300)]).await;
    rig.service.act(Gesture::Finish);
    assert_eq!(ending(&rig.until_end().await), Ending::FieldChanged);
    let state = rig.port.state();
    assert!(state.inserted.is_empty());
    assert_eq!(state.copied, vec!["Купить молоко".to_string()]);
}

#[tokio::test(start_paused = true)]
async fn escape_drops_the_dictation_and_nothing_goes_in() {
    let mut rig = rig(&["не надо"]);
    rig.service.act(Gesture::Start(Mode::Hold));
    rig.say(&[tone(800)]).await;
    rig.service.act(Gesture::Cancel(duowave_dictation::gesture::Cancelled::Escape));
    assert_eq!(ending(&rig.until_end().await), Ending::Cancelled);
    let state = rig.port.state();
    assert!(state.inserted.is_empty() && state.copied.is_empty());
    assert!(!state.tones.contains(&Tone::Nothing), "a cancel by the person is quiet");
    drop(state);
    assert!(rig.service.last().is_none());
}

#[tokio::test(start_paused = true)]
async fn silence_alone_inserts_nothing() {
    let mut rig = rig(&["что-то"]);
    rig.service.act(Gesture::Start(Mode::Hold));
    rig.say(&[silence(2000)]).await;
    rig.service.act(Gesture::Finish);
    assert_eq!(ending(&rig.until_end().await), Ending::NothingHeard);
    assert!(rig.port.state().inserted.is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_test_shows_the_text_and_inserts_nothing() {
    let mut rig = rig(&["Давай в среду в три."]);
    rig.service.try_next(true).unwrap();
    rig.say(&[tone(1500), silence(300)]).await;
    rig.service.finish(false);
    let seen = rig.until_end().await;
    assert!(matches!(seen.first(), Some(Shown::Listening { hands_free: true, trying: true, .. })));
    match seen.last() {
        Some(Shown::Tried { text, at_home, words, .. }) => {
            assert_eq!(text, "Давай в среду в три.");
            assert!(at_home);
            assert_eq!(*words, 5);
        }
        other => panic!("not a test's result: {other:?}"),
    }
    assert!(rig.port.state().inserted.is_empty());
    assert!(rig.service.last().is_none(), "a test is not the last dictation");
}

#[tokio::test(start_paused = true)]
async fn the_next_dictation_after_try_is_a_test_even_by_the_key() {
    let mut rig = rig(&["проверка."]);
    rig.service.try_next(false).unwrap();
    rig.service.act(Gesture::Start(Mode::Hold));
    rig.say(&[tone(800), silence(300)]).await;
    rig.service.act(Gesture::Finish);
    assert!(matches!(rig.until_end().await.last(), Some(Shown::Tried { .. })));
    assert!(rig.port.state().inserted.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_cancel_takes_back_the_waiting_test_and_the_pill_goes_after_a_test() {
    let mut rig = rig(&["Настоящая.", "Проба."]);
    rig.service.try_next(false).unwrap();
    // The test window closed: the next dictation by the key is a real one again.
    rig.service.finish(true);
    rig.service.act(Gesture::Start(Mode::Hold));
    rig.say(&[tone(800), silence(300)]).await;
    rig.service.act(Gesture::Finish);
    assert_eq!(ending(&rig.until_end().await), Ending::Inserted);

    rig.service.try_next(true).unwrap();
    rig.say(&[tone(800), silence(300)]).await;
    rig.service.finish(false);
    assert!(matches!(rig.until_end().await.last(), Some(Shown::Tried { .. })));
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!rig.port.state().pill, "the pill goes after a test too");
}

#[tokio::test(start_paused = true)]
async fn the_key_rests_while_the_panel_records_a_new_one() {
    let rig = rig(&[]);
    assert!(rig.port.state().watched.is_some());
    rig.service.pause(true);
    assert_eq!(rig.port.state().watched, None, "paused: pressing the key starts nothing");
    rig.service.pause(false);
    assert!(rig.port.state().watched.is_some());
    rig.service.pause(true);
    tokio::time::sleep(Duration::from_secs(61)).await;
    assert!(rig.port.state().watched.is_some(), "a pause ends by itself");
}

#[tokio::test(start_paused = true)]
async fn off_watches_no_key_and_a_typing_key_is_refused() {
    let rig = rig_with(Dictation::default(), &[], true);
    assert_eq!(rig.port.state().watched, None, "off: the key is not watched");
    rig.service.act(Gesture::Start(Mode::Hold));
    assert_eq!(rig.port.state().opened, 0, "off: no dictation");

    let rig = rig_with(Dictation { key: "A".into(), ..on() }, &[], true);
    assert_eq!(rig.port.state().watched, None);
    assert!(rig.service.key_problem().is_some());

    rig.service.save(&Dictation { key: "OptRight".into(), ..on() }, None).unwrap();
    assert_eq!(rig.port.state().watched.as_deref(), Some("OptRight"));
    assert_eq!(rig.service.key_kind(), Some(duowave_dictation::gesture::KeyKind::Modifier));
    assert!(rig.service.key_problem().is_none());
}

#[tokio::test(start_paused = true)]
async fn the_key_s_presses_drive_the_dictation() {
    let mut rig = rig(&["ключ."]);
    rig.port.press(KeyInput::Down);
    assert_eq!(rig.port.state().opened, 1, "a combination dictates at once");
    rig.say(&[tone(800), silence(300)]).await;
    // Released at once: hands-free; the next press finishes.
    rig.port.press(KeyInput::Up);
    rig.port.press(KeyInput::Down);
    let seen = rig.until_end().await;
    assert!(seen.iter().any(|shown| matches!(shown, Shown::Listening { hands_free: true, .. })));
    assert_eq!(ending(&seen), Ending::Inserted);
    rig.port.press(KeyInput::Up);
    assert!(!rig.service.dictating());
}

#[test]
fn gigaam_without_e2e_needs_the_marks_said() {
    assert!(hearing::punctuates("whisper-large-v3-turbo"));
    assert!(hearing::punctuates("parakeet-tdt-0.6b-v3"));
    assert!(hearing::punctuates("gigaam-v3-e2e-rnnt"));
    assert!(!hearing::punctuates("gigaam-v3-rnnt"));
}

#[test]
fn per_minute_counts_words_by_the_time_listened() {
    assert_eq!(per_minute(30, Duration::from_secs(20)), 90);
    assert_eq!(per_minute(3, Duration::from_millis(100)), 0);
}

#[tokio::test(start_paused = true)]
async fn the_sounds_are_off_until_turned_on() {
    let mut rig = rig_with(Dictation { on: true, ..Dictation::default() }, &["Тихо."], true);
    rig.service.act(Gesture::Start(Mode::Hold));
    rig.say(&[tone(800), silence(300)]).await;
    rig.service.act(Gesture::Finish);
    assert_eq!(ending(&rig.until_end().await), Ending::Inserted);
    assert!(rig.port.state().tones.is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_computer_is_muted_after_the_start_sound_and_given_back_before_the_stop() {
    let settings = Dictation { mute_while_dictating: true, sound_volume: 40, ..on() };
    let mut rig = rig_with(settings, &["Привет."], true);
    rig.service.act(Gesture::Start(Mode::Hold));
    assert!(!rig.port.state().muted, "the start's sound plays first");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(rig.port.state().muted);
    rig.say(&[tone(800), silence(300)]).await;
    rig.service.act(Gesture::Finish);
    assert_eq!(ending(&rig.until_end().await), Ending::Inserted);
    let state = rig.port.state();
    assert_eq!(state.mutes, vec![true, false]);
    assert_eq!(state.tones, vec![Tone::Start, Tone::Stop]);
    assert_eq!(state.sounds[0], port::Sound { volume: 0.4, output: None });
}

#[tokio::test(start_paused = true)]
async fn a_dictation_over_before_the_mute_never_mutes() {
    let mut rig = rig_with(Dictation { mute_while_dictating: true, ..on() }, &[], true);
    rig.service.act(Gesture::Start(Mode::Hold));
    rig.service.act(Gesture::Cancel(duowave_dictation::gesture::Cancelled::Escape));
    assert_eq!(ending(&rig.until_end().await), Ending::Cancelled);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(rig.port.state().mutes.is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_gateways_stop_gives_the_sound_back() {
    let rig = rig_with(Dictation { mute_while_dictating: true, ..on() }, &[], true);
    rig.service.act(Gesture::Start(Mode::Hold));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(rig.port.state().muted);
    rig.service.shutdown();
    assert!(!rig.port.state().muted);
}
