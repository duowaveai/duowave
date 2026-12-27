use futures::future::BoxFuture;

use super::*;
use crate::speech::asr::speech_recognizer::SpeechRecognizer;
use crate::speech::asr::LanguageBy;
use crate::speech::audio::pcm::encode_wav;
use crate::speech::vad::energy_vad::EnergyVadEngine;

/// A recogniser that says how long each piece is, by the language it was told; the pieces of `fails` it does not hear.
#[derive(Default)]
pub(crate) struct Lengths {
    asked: std::sync::Mutex<Vec<(f64, Option<String>)>>,
    fails: Vec<usize>,
    /// The time of each word too: three words over the piece, a long gap before the last.
    words: bool,
    only: bool,
}

impl SpeechRecognizer for Lengths {
    fn description(&self) -> String {
        "lengths".into()
    }
    fn model(&self) -> String {
        "lengths".into()
    }
    fn recognize<'a>(
        &'a self,
        _pcm: &'a [i16],
        _rate: u32,
        _cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, anyhow::Result<String>> {
        Box::pin(async { Ok(String::new()) })
    }
    fn recognize_heard<'a>(
        &'a self,
        pcm: &'a [i16],
        rate: u32,
        language: Option<&'a str>,
        _cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, anyhow::Result<Heard>> {
        Box::pin(async move {
            let long = pcm.len() as f64 / f64::from(rate);
            let nth = {
                let mut asked = self.asked.lock().unwrap();
                asked.push((long, language.map(str::to_string)));
                asked.len() - 1
            };
            anyhow::ensure!(!self.fails.contains(&nth), "the ear is busy");
            let word = |word: &str, start: f64| HeardWord { word: word.into(), start, end: start + 0.3 };
            let (language, by) = match self.only {
                true => (Some("ru".to_string()), Some(LanguageBy::Model)),
                false => (Some(if nth == 0 { "ru" } else { "en" }.to_string()), Some(LanguageBy::Detected)),
            };
            Ok(Heard {
                text: format!("Кусок {nth}, конец."),
                language,
                language_by: by,
                words: match self.words {
                    true => vec![word("Кусок", 0.2), word(&nth.to_string(), 0.6), word("конец", 2.0)],
                    false => Vec::new(),
                },
            })
        })
    }
    fn probe(&self) -> BoxFuture<'_, String> {
        Box::pin(async { "ok".into() })
    }
    fn refresh(&self) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }
    fn forget(&self) {}
}

/// Speech of these spans in a recording this long, as a WAV of 16 kHz.
pub(crate) fn recording(dir: &Path, long: f64, spoken: &[(f64, f64)]) -> PathBuf {
    let pcm: Vec<i16> = (0..(long * f64::from(RATE)) as usize)
        .map(|n| {
            let at = n as f64 / f64::from(RATE);
            let speaks = spoken.iter().any(|(from, to)| (*from..*to).contains(&at));
            if speaks {
                ((at * 220.0 * std::f64::consts::TAU).sin() * 9_000.0) as i16
            } else {
                0
            }
        })
        .collect();
    let file = dir.join("запись.wav");
    std::fs::write(&file, encode_wav(&pcm, RATE)).unwrap();
    file
}

pub(crate) fn ear(recognizer: Arc<Lengths>, at_home: bool) -> FileEar {
    FileEar { recognizer, vad: Arc::new(EnergyVadEngine::new(-40.0)), at_home }
}

fn ask() -> Ask {
    Ask { from: 0.0, to: None, language: None, letters: 10_000, wait: Duration::from_secs(60) }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.45
}

#[tokio::test]
async fn a_recording_is_heard_in_pieces_at_its_pauses_with_their_times() {
    let dir = tempfile::tempdir().unwrap();
    let file = recording(dir.path(), 12.0, &[(1.0, 3.0), (5.0, 6.5), (9.0, 11.0)]);
    let lengths = Arc::new(Lengths::default());
    let said = said_in(&ear(lengths.clone(), true), &file, &ask(), &CancellationToken::new()).await.unwrap();
    assert_eq!(said.lines.len(), 3, "{said:?}");
    for (line, (from, to)) in said.lines.iter().zip([(1.0, 3.0), (5.0, 6.5), (9.0, 11.0)]) {
        assert!(near(line.from, from) && near(line.to, to), "{line:?}");
    }
    assert_eq!((said.rest, said.long.map(f64::round), said.upto.round()), (None, Some(12.0), 12.0));
    assert_eq!(said.languages, ["ru", "en"]);
    // The household's language is told to nobody: the engine hears which it is.
    assert!(lengths.asked.lock().unwrap().iter().all(|(_, language)| language.as_deref() == Some("")));

    // A part of it, in a language named.
    let part = Ask { from: 4.0, to: Some(7.0), language: Some("de".into()), ..ask() };
    let lengths = Arc::new(Lengths::default());
    let said = said_in(&ear(lengths.clone(), true), &file, &part, &CancellationToken::new()).await.unwrap();
    assert_eq!(said.lines.len(), 1);
    assert!(near(said.lines[0].from, 5.0) && near(said.upto, 7.0), "{said:?}");
    assert_eq!(lengths.asked.lock().unwrap()[0].1.as_deref(), Some("de"));
    let words = said.in_words("запись.wav", &part, false, |_| String::new());
    assert!(
        words.starts_with("What is said in «запись.wav», 0:12.0 long, heard from 0:04.0 to 0:07.0:\n[0:0"),
        "{words}"
    );
}

#[tokio::test]
async fn a_call_ends_at_its_letters_and_names_where_to_go_on() {
    let dir = tempfile::tempdir().unwrap();
    let file = recording(dir.path(), 12.0, &[(1.0, 3.0), (5.0, 6.5), (9.0, 11.0)]);
    let few = Ask { letters: 5, ..ask() };
    let said = said_in(&ear(Arc::default(), true), &file, &few, &CancellationToken::new()).await.unwrap();
    let rest = said.rest.unwrap();
    assert!(said.lines.len() == 1 && near(rest, 5.0) && said.upto == rest, "{said:?}");
    assert!(said.in_words("a", &few, false, |rest| format!("on from {rest:.0}")).contains("on from"));
    // From there on nothing is lost and nothing comes twice.
    let next = Ask { from: rest, ..ask() };
    let said = said_in(&ear(Arc::default(), true), &file, &next, &CancellationToken::new()).await.unwrap();
    assert!(said.lines.len() == 2 && near(said.lines[0].from, 5.0) && said.rest.is_none(), "{said:?}");
    // Out of time before the first piece: nothing of the speech is passed over.
    let late = Ask { wait: Duration::ZERO, ..ask() };
    let said = said_in(&ear(Arc::default(), true), &file, &late, &CancellationToken::new()).await.unwrap();
    assert!(said.lines.is_empty() && said.rest.unwrap() < 1.1, "{said:?}");
}

#[tokio::test]
async fn what_the_ear_failed_on_is_named_and_an_ear_that_is_gone_ends_it() {
    let dir = tempfile::tempdir().unwrap();
    let speech: Vec<(f64, f64)> = (0..6).map(|n| (f64::from(n) * 3.0 + 1.0, f64::from(n) * 3.0 + 2.5)).collect();
    let file = recording(dir.path(), 20.0, &speech);
    let once = Arc::new(Lengths { fails: vec![1], ..Lengths::default() });
    let said = said_in(&ear(once, true), &file, &ask(), &CancellationToken::new()).await.unwrap();
    assert!(said.lines.len() == 5 && said.missed.len() == 1 && near(said.missed[0].0, 4.0), "{said:?}");
    let gone = Arc::new(Lengths { fails: vec![1, 2, 3, 4, 5, 6, 7], ..Lengths::default() });
    let said = said_in(&ear(gone.clone(), true), &file, &ask(), &CancellationToken::new()).await.unwrap();
    assert!(said.lines.len() == 1 && said.missed.is_empty() && near(said.rest.unwrap(), 4.0), "{said:?}");
    assert_eq!(gone.asked.lock().unwrap().len(), 1 + FAILED_MOST);
    let never = Arc::new(Lengths { fails: (0..9).collect(), ..Lengths::default() });
    let said = said_in(&ear(never, true), &file, &ask(), &CancellationToken::new()).await;
    assert!(said.unwrap_err().contains("the ear is busy"));
}

/// An engine that takes its time over each window.
struct Slow;

impl VadEngine for Slow {
    fn name(&self) -> &'static str {
        "slow"
    }
    fn window_samples(&self) -> usize {
        512
    }
    fn create_stream(&self) -> Box<dyn crate::speech::vad::vad_engine::VadStream> {
        Box::new(SlowStream)
    }
}

struct SlowStream;

impl crate::speech::vad::vad_engine::VadStream for SlowStream {
    fn probability(&mut self, _window: &[f32]) -> anyhow::Result<f64> {
        std::thread::sleep(Duration::from_millis(4));
        Ok(0.0)
    }
}

/// Where nobody speaks there is no piece to stop at: the call ends in its time all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_silence_ends_in_time_too() {
    let dir = tempfile::tempdir().unwrap();
    let file = recording(dir.path(), 60.0, &[]);
    let slow = FileEar { recognizer: Arc::new(Lengths::default()), vad: Arc::new(Slow), at_home: true };
    let short = Ask { wait: Duration::from_millis(500), ..ask() };
    let said = said_in(&slow, &file, &short, &CancellationToken::new()).await.unwrap();
    let rest = said.rest.unwrap();
    assert!(said.lines.is_empty() && rest > 0.5 && rest < 50.0, "{said:?}");
}

#[tokio::test]
async fn silence_has_no_words_and_a_file_with_no_sound_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let file = recording(dir.path(), 4.0, &[]);
    let said = said_in(&ear(Arc::default(), true), &file, &ask(), &CancellationToken::new()).await.unwrap();
    assert!(said.lines.is_empty() && said.rest.is_none());
    assert!(said.in_words("a", &ask(), false, |_| String::new()).contains("No speech was found"));
    std::fs::write(&file, "nothing").unwrap();
    assert!(said_in(&ear(Arc::default(), true), &file, &ask(), &CancellationToken::new()).await.is_err());
}

/// Words with their times make lines at the gaps, and a model of one language says so.
#[tokio::test]
async fn words_with_times_make_finer_lines() {
    let dir = tempfile::tempdir().unwrap();
    let file = recording(dir.path(), 6.0, &[(1.0, 4.0)]);
    let words = Arc::new(Lengths { words: true, only: true, ..Lengths::default() });
    let said = said_in(&ear(words, true), &file, &ask(), &CancellationToken::new()).await.unwrap();
    let texts: Vec<&str> = said.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["Кусок 0,", "конец."], "{said:?}");
    assert!(near(said.lines[1].from, said.lines[0].from + 1.8));
    let told = said.in_words("a", &ask(), true, |_| String::new());
    assert!(told.contains("  Кусок ") && told.contains("knows one language only (ru)"), "{told}");
    assert!(said.languages.is_empty(), "nobody heard it, the model knows no other");
}

#[test]
fn a_text_without_spaces_is_cut_by_its_words_too() {
    let word = |word: &str, start: f64, end: f64| HeardWord { word: word.into(), start, end };
    let words = [word("你好", 0.0, 0.8), word("世界", 0.9, 1.8), word("再见", 2.0, 2.5)];
    let lines = by_words("你好，世界。再见！", &words).unwrap();
    let said: Vec<(&str, f64)> = lines.iter().map(|line| (line.text.as_str(), line.to)).collect();
    assert_eq!(said, [("你好，世界。", 1.8), ("再见！", 2.5)]);
    assert_eq!(by_words("другое", &words), None, "words that are not the text's make no lines");
    assert_eq!(by_words("текст", &[]), None);
    assert_eq!((clock(63.25), clock(3_723.0)), ("1:03.3".to_string(), "1:02:03.0".to_string()));
}

/// Talk without a pause is cut where it is quietest, and nothing of it is lost.
#[test]
fn a_piece_cut_by_force_ends_at_a_quiet_place() {
    let loud = |seconds: f64| vec![5_000i16; (seconds * f64::from(RATE)) as usize];
    let hush = vec![10i16; RATE as usize / 5];
    let mut pcm = loud(16.0);
    pcm.extend(&hush);
    pcm.extend(loud(1.8));
    let whole = pcm.len();
    let mut joined = Joined::new(10.0, Duration::from_secs(18));
    let first = joined.take(Piece { pcm, start: 0, forced: true });
    assert!(first.len() == 1 && near(first[0].to(), 26.1), "{}", first[0].to());
    let second = joined.take(Piece { pcm: loud(1.0), start: whole as u64, forced: false });
    assert!(second.len() == 1 && (second[0].from - first[0].to()).abs() < 1e-6);
    assert_eq!(first[0].pcm.len() + second[0].pcm.len(), whole + RATE as usize);
    assert!(joined.rest().is_none());
}

/// A word by itself goes with what follows it at once, and alone when nothing does.
#[test]
fn a_short_piece_goes_with_the_next_one() {
    let rate = u64::from(RATE);
    let piece = |from: u64, tenths: u64| Piece {
        pcm: vec![1_000; (tenths * rate / 10) as usize],
        start: from * rate / 10,
        forced: false,
    };
    let mut joined = Joined::new(0.0, Duration::from_secs(18));
    assert!(joined.take(piece(0, 8)).is_empty(), "it waits");
    let both = joined.take(piece(10, 30));
    assert_eq!((both.len(), both[0].from, both[0].to()), (1, 0.0, 4.0), "with the silence between them");
    // The lead of the next piece is of the first one already: not heard twice.
    assert!(joined.take(piece(50, 10)).is_empty());
    let both = joined.take(piece(58, 30));
    assert!((both[0].from - 5.0).abs() < 1e-6 && (both[0].to() - 8.8).abs() < 1e-6);
    // Nothing follows at once.
    assert!(joined.take(piece(100, 5)).is_empty());
    let apart = joined.take(piece(200, 30));
    assert_eq!(apart.iter().map(|cut| cut.from).collect::<Vec<_>>(), [10.0, 20.0]);
    assert!(joined.take(piece(300, 5)).is_empty());
    assert_eq!(joined.rest().map(|cut| cut.from), Some(30.0));
}

/// An engine that gives no times: a sentence ends at the silence that is where its letters end.
#[test]
fn sentences_end_at_the_silences_between_them() {
    // Three sentences and a comma's silence inside the second: 1.5 s, 2 + 2 s, 2 s of talk.
    let mut pcm = Vec::new();
    for (seconds, silence) in [(1.5, 0.2), (2.0, 0.2), (2.0, 0.2), (2.0, 0.0)] {
        pcm.extend((0..(seconds * f64::from(RATE)) as usize).map(|n| if n % 40 < 20 { 6_000i16 } else { -6_000 }));
        pcm.extend(vec![20i16; (silence * f64::from(RATE)) as usize]);
    }
    let text =
        "Сегодня будет дождь. Возьмите с собой зонтики, наденьте сапоги и тёплые куртки. До встречи в понедельник!";
    let lines = by_pauses(&pcm, text);
    let ends: Vec<(&str, f64)> = lines.iter().map(|(said, ends)| (*said, ends.unwrap_or(0.0))).collect();
    assert_eq!(ends.iter().map(|(said, _)| *said).collect::<Vec<_>>(), sentences(text));
    assert!((ends[0].1 - 1.6).abs() < 0.05 && (ends[1].1 - 6.0).abs() < 0.05, "{ends:?}");
    // Music under the talk leaves no silence: one line, and no made-up times.
    let noise: Vec<i16> = (0..RATE * 8).map(|n| if n % 40 < 20 { 6_000 } else { -6_000 }).collect();
    assert_eq!(by_pauses(&noise, text), [(text, None)]);
    assert_eq!(by_pauses(&[], "Да."), [("Да.", None)]);
    assert_eq!(
        sentences("Стоит 3.5 рубля, т. е. дорого! Да… 你好。再见"),
        ["Стоит 3.5 рубля, т. е. дорого!", "Да…", "你好。", "再见"]
    );
}
