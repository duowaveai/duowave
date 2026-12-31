//! Call notes with a fake app and a recognizer that says what it is told: a meeting is recorded only through the app,
//! its two sides come out as «Вы» and «Собеседники», it is listed and found by its owner only, its notes come from the
//! writer, it is removed whole, and a meeting a stop cut short comes back at the next start.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use duowave_hearing::heard::Heard;
use duowave_hearing::recognizer::Recognizer;
use duowave_hearing::vad::energy_vad::EnergyVadEngine;
use duowave_meetings::summaries::{Asked, Summarizer};
use tokio_util::sync::CancellationToken;

use super::notes::{NotesWriter, Writer};
use super::port::{Frames, MeetingsPort, Microphone, Recording, Who};
use super::search::MEETINGS as KIND;
use super::*;
use crate::core::events::EventBus;
use crate::dictation::hearing::Hearings;
use crate::search::{index, Search, SearchSource, Seeker};
use crate::settings::definitions::{Meetings, MEETINGS};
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

/// A track that stopped by itself, as the recording tells it.
type Broken = Arc<Mutex<Option<(Who, String)>>>;

/// The app's ears: the test pushes the frames.
#[derive(Default)]
struct FakeEars {
    frames: Mutex<Option<Frames>>,
    no_system_sound: bool,
    revealed: Mutex<Vec<String>>,
    broken: Broken,
}

struct Open(Broken);

impl Recording for Open {
    fn microphone(&self) -> String {
        "Test microphone".into()
    }

    fn fell_back(&self) -> bool {
        false
    }

    fn system_sound(&self) -> bool {
        true
    }

    fn without_system_sound(&self) -> Option<String> {
        None
    }

    fn failed(&self) -> Option<(Who, String)> {
        self.0.lock().unwrap().clone()
    }
}

impl MeetingsPort for FakeEars {
    fn system_sound(&self) -> Result<(), String> {
        if self.no_system_sound {
            Err("macOS 13.6 cannot record what it plays".into())
        } else {
            Ok(())
        }
    }

    fn record(&self, _: Option<&str>, _: bool, frames: Frames) -> Result<Box<dyn Recording>, String> {
        *self.frames.lock().unwrap() = Some(frames);
        Ok(Box::new(Open(self.broken.clone())))
    }

    fn microphones(&self) -> Vec<Microphone> {
        Vec::new()
    }

    fn reveal(&self, folder: &Path) -> Result<(), String> {
        self.revealed.lock().unwrap().push(folder.display().to_string());
        Ok(())
    }
}

/// Writes notes that name the meeting's first line.
struct FakeWriter;

#[async_trait]
impl Summarizer for FakeWriter {
    async fn summarize(&self, asked: &Asked<'_>, _: &CancellationToken) -> anyhow::Result<String> {
        let first = asked.transcript.segments.first().map(|line| line.text.clone()).unwrap_or_default();
        Ok(format!("# Планёрка\n\n- {first}"))
    }
}

impl NotesWriter for FakeWriter {
    fn writer(&self) -> Writer {
        Writer { model: Some("Test model".into()), in_cloud: false }
    }
}

struct Rig {
    service: Arc<MeetingsService>,
    ears: Arc<FakeEars>,
    db: Arc<Db>,
    _data: tempfile::TempDir,
}

fn rig_in(data: tempfile::TempDir, phrases: &[&'static str]) -> Rig {
    let db = Arc::new(Db::memory());
    let store = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
    store.set(&MEETINGS, &Meetings::default(), None).unwrap();
    let service =
        MeetingsService::new(store, db.clone(), Some(data.path().to_path_buf()), Arc::new(EnergyVadEngine::new(-45.0)));
    let ears = Arc::new(FakeEars::default());
    service.use_port(ears.clone());
    let scripted: Arc<dyn Recognizer> = Arc::new(Scripted(Mutex::new(phrases.iter().copied().collect())));
    service.set_hearings(Hearings { test: Some((scripted, "whisper-small".into())), ..Hearings::default() });
    service.set_writer(Arc::new(FakeWriter));
    service.start();
    Rig { service, ears, db, _data: data }
}

fn rig(phrases: &[&'static str]) -> Rig {
    rig_in(tempfile::tempdir().unwrap(), phrases)
}

fn tone(millis: usize) -> Vec<i16> {
    let n = millis * 16;
    (0..n).map(|i| ((i as f64 * 300.0 * std::f64::consts::TAU / 16000.0).sin() * 8000.0) as i16).collect()
}

fn silence(millis: usize) -> Vec<i16> {
    vec![0; millis * 16]
}

impl Rig {
    /// Both tracks on one clock: `you` and `others` are each track's sound from the start, sent in 100 ms frames.
    async fn play(&self, you: &[i16], others: &[i16]) {
        let mut sink = self.ears.frames.lock().unwrap().take().expect("the app records");
        let frame = 1600;
        let longest = you.len().max(others.len());
        let mut at = 0;
        while at < longest {
            for (who, track) in [(Who::You, you), (Who::Others, others)] {
                if at < track.len() {
                    let end = (at + frame).min(track.len());
                    sink(who, &track[at..end], Duration::from_nanos(at as u64 * 62_500));
                }
            }
            at += frame;
            tokio::task::yield_now().await;
        }
        *self.ears.frames.lock().unwrap() = Some(sink);
    }

    fn rows(&self) -> Vec<(String, String)> {
        self.db
            .with(|conn| {
                let mut statement = conn.prepare("SELECT ref, owner FROM search_rows WHERE kind = ?1")?;
                let rows = statement.query_map([KIND], |row| Ok((row.get(0)?, row.get(1)?)))?;
                rows.collect()
            })
            .unwrap()
    }
}

fn speech_then_quiet() -> Vec<i16> {
    [tone(1500), silence(1500)].concat()
}

#[tokio::test]
async fn both_sides_are_written_down_listed_and_found_by_their_owner_only() {
    let rig = rig(&["Привет, это мы", "А это они"]);
    let started = rig.service.begin(Some("person-1")).expect("a meeting starts");
    assert!(started.system_sound);
    assert!(rig.service.recording());
    let you = [speech_then_quiet(), silence(3000)].concat();
    let others = [silence(3000), speech_then_quiet()].concat();
    rig.play(&you, &others).await;
    let recorded = rig.service.end().await.expect("the meeting is saved");
    assert!(!rig.service.recording());

    let lines: Vec<(Who, &str)> =
        recorded.transcript.segments.iter().map(|line| (line.who, line.text.as_str())).collect();
    assert_eq!(lines, vec![(Who::You, "Привет, это мы"), (Who::Others, "А это они")]);
    let listed = rig.service.library().unwrap().list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, recorded.info.id);

    // In the search for the person who recorded it, never for the household's voice.
    assert_eq!(rig.rows(), vec![(recorded.info.id.clone(), "person-1".to_string())]);
    let source = search::MeetingsSource::new(&rig.service);
    let opened = source.open(&recorded.info.id, &Seeker::Person("person-1".into())).expect("its owner opens it");
    assert!(
        opened.text.contains("You: Привет, это мы") && opened.text.contains("Others: А это они"),
        "{}",
        opened.text
    );
    assert_eq!(source.open(&recorded.info.id, &Seeker::Household), None);
    assert_eq!(source.rows(0, 10).len(), 1, "the search is filled again from the list");
}

#[tokio::test]
async fn nothing_is_recorded_without_the_app_and_a_second_start_waits() {
    let rig = rig(&[]);
    *rig.service.port.lock().unwrap() = None;
    assert!(matches!(rig.service.begin(None), Err(Problem::NoApp)));
    assert!(rig.service.library().unwrap().list().is_empty());

    rig.service.use_port(rig.ears.clone());
    rig.service.begin(None).expect("a meeting starts");
    assert!(matches!(rig.service.begin(None), Err(Problem::Already)));
    rig.service.end().await.expect("it ends");
    assert!(matches!(rig.service.end().await, Err(Problem::NotRecording)));
}

/// «Заметки встреч» switched off (docs/plans/simpler-hub.md, H8): nothing is recorded, the meetings already kept stay;
/// a home whose settings were saved before the switch has it on.
#[tokio::test]
async fn switched_off_nothing_is_recorded_and_the_notes_made_stay() {
    let rig = rig(&[]);
    rig.service.begin(None).expect("a meeting starts");
    rig.service.end().await.expect("it ends");
    assert_eq!(rig.service.library().unwrap().list().len(), 1);
    *rig.ears.frames.lock().unwrap() = None;

    rig.service.save(&Meetings { on: false, ..Meetings::default() }, None).unwrap();
    assert!(matches!(rig.service.begin(None), Err(Problem::Off)));
    assert!(rig.ears.frames.lock().unwrap().is_none(), "the microphone stays closed");
    assert_eq!(rig.service.library().unwrap().list().len(), 1, "the meeting made before stays");

    rig.service.save(&Meetings::default(), None).unwrap();
    rig.service.begin(None).expect("on again, it records");
    rig.service.end().await.unwrap();

    let before: Meetings =
        serde_json::from_value(serde_json::json!({ "systemSound": false, "template": "client_call" }))
            .expect("settings saved before the switch");
    assert!(before.on, "a home that had call notes keeps them");
}

#[tokio::test]
async fn nothing_hears_without_a_recognizer() {
    let rig = rig(&[]);
    rig.service.set_hearings(Hearings::default());
    assert!(matches!(rig.service.begin(None), Err(Problem::Deaf(_))));
    assert!(rig.ears.frames.lock().unwrap().is_none(), "the microphone stays closed");
}

#[tokio::test]
async fn the_notes_come_from_the_writer_and_go_into_the_list_and_the_search() {
    let rig = rig(&["Обсудили релиз"]);
    let mut shown = rig.service.subscribe();
    rig.service.begin(Some("person-1")).unwrap();
    rig.play(&speech_then_quiet(), &silence(3000)).await;
    let recorded = rig.service.end().await.unwrap();
    let id = recorded.info.id.clone();

    let summary = rig.service.write_notes(&id, Some("daily_standup")).await.expect("the notes are written");
    assert_eq!(summary.template, "daily_standup");
    assert!(summary.text.contains("Обсудили релиз"));
    let listed = rig.service.library().unwrap().list();
    assert_eq!(listed[0].title.as_deref(), Some("Планёрка"));
    let kept = rig.service.meeting(&id).unwrap();
    assert_eq!(kept.summary.as_ref().map(|summary| summary.template.as_str()), Some("daily_standup"));
    let title: String = rig
        .db
        .with(|conn| conn.query_row("SELECT title FROM search_rows WHERE ref = ?1", [&id], |row| row.get(0)))
        .unwrap();
    assert_eq!(title, "Планёрка");

    let mut states = Vec::new();
    while let Ok(event) = shown.try_recv() {
        if let Shown::Notes { state, .. } = event {
            states.push(state);
        }
    }
    assert_eq!(states, vec!["writing", "done"]);
    assert!(matches!(rig.service.write_notes(&id, Some("no_such")).await, Err(Problem::NoTemplate)));
    assert!(matches!(rig.service.write_notes("nobody", None).await, Err(Problem::NotFound)));
}

#[tokio::test]
async fn a_meeting_without_words_gets_no_notes() {
    let rig = rig(&[]);
    rig.service.begin(None).unwrap();
    rig.play(&silence(2000), &silence(2000)).await;
    let recorded = rig.service.end().await.unwrap();
    assert!(recorded.transcript.is_empty());
    assert!(matches!(rig.service.write_notes(&recorded.info.id, None).await, Err(Problem::Empty)));
}

#[tokio::test]
async fn a_removed_meeting_leaves_its_folder_the_list_and_the_search() {
    let rig = rig(&["Раз"]);
    rig.service.begin(None).unwrap();
    rig.play(&speech_then_quiet(), &silence(3000)).await;
    let recorded = rig.service.end().await.unwrap();
    assert!(recorded.folder.is_dir());
    assert_eq!(rig.rows().len(), 1);

    rig.service.delete(&recorded.info.id).expect("it is removed");
    assert!(!recorded.folder.exists());
    assert!(rig.service.library().unwrap().list().is_empty());
    assert!(rig.rows().is_empty());
    assert!(matches!(rig.service.delete(&recorded.info.id), Err(Problem::NotFound)));
}

#[tokio::test]
async fn a_meeting_a_stop_cut_short_comes_back_at_the_next_start() {
    let data = tempfile::tempdir().unwrap();
    let kept = data.path().to_path_buf();
    let first = rig_in(data, &["Успели сказать"]);
    first.service.begin(Some("person-1")).unwrap();
    first.play(&speech_then_quiet(), &silence(3000)).await;
    // The app goes away in the middle: the hearing core writes what it has, and the folder stays «recording».
    first.service.shutdown();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let Rig { _data: data, .. } = first;

    let again = rig_in(data, &[]);
    let listed = again.service.library().unwrap().list();
    assert_eq!(listed.len(), 1, "the cut meeting is in the list again");
    assert!(listed[0].folder.starts_with(&kept));
    assert_eq!(listed[0].state.as_str(), "cut");
    assert_eq!(again.rows().len(), 1, "and in the search");
}

#[tokio::test]
async fn the_folder_is_shown_by_the_app() {
    let rig = rig(&["Раз"]);
    rig.service.begin(None).unwrap();
    rig.play(&speech_then_quiet(), &silence(3000)).await;
    let recorded = rig.service.end().await.unwrap();
    let port = rig.service.port().unwrap();
    port.reveal(&recorded.folder).unwrap();
    assert_eq!(rig.ears.revealed.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_search_and_the_page_know_the_kind() {
    let rig = rig(&[]);
    let search = Search::new(rig.db.clone());
    search.add(search::MeetingsSource::new(&rig.service));
    assert!(search.kinds().iter().any(|(kind, _)| *kind == "meetings"));
    assert!(routes::templates().contains(&"standard_meeting"));
    assert!(!routes::templates().contains(&"psychiatric_session"));
    let _ = index::HOUSEHOLD;
}

#[tokio::test]
async fn a_track_that_stops_by_itself_is_said_once() {
    let rig = rig(&[]);
    let mut shown = rig.service.subscribe();
    rig.service.begin(None).expect("a meeting starts");
    *rig.ears.broken.lock().unwrap() = Some((Who::You, "the microphone went away".into()));
    // Two checkpoints pass on the meeting's clock (every 30 s): each asks the recording, the page hears it once.
    rig.play(&silence(65_000), &silence(65_000)).await;
    let (mut saved, mut said) = (0, Vec::new());
    while saved < 2 {
        // A minute of sound is heard here: on a busy computer it takes longer than ten seconds.
        match tokio::time::timeout(Duration::from_secs(60), shown.recv()).await {
            Ok(Ok(Shown::Saved { .. })) => saved += 1,
            Ok(Ok(Shown::TrackFailed { who, error })) => said.push((who, error)),
            Ok(Ok(_)) => {}
            other => panic!("the checkpoints did not come: {other:?}"),
        }
    }
    assert_eq!(said, vec![("you", "the microphone went away".to_string())]);
    rig.service.end().await.expect("the meeting is saved");
}
