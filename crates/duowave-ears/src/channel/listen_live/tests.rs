//! The live ear's tests on synthesized phrases (no room recordings, no voice of anybody): each word is a tone of its
//! own pitch, and the test's «Слух» hears a word in each run of tone by its pitch. The sound goes up as PCM and as Opus,
//! cut in pieces of odd sizes, as a phone's line may cut it.

use std::sync::atomic::{AtomicUsize, Ordering};

use futures::future::BoxFuture;

use super::super::tests::settle;
use super::*;
use crate::speech::audio::opus::{Application, Encoder};
use crate::speech::audio::opus_frames;
use crate::speech::test_audio;

/// The words and their pitches, far enough apart that none is near another's double.
const WORDS: [(&str, f64); 4] = [("купи", 180.0), ("хлеб", 260.0), ("и", 370.0), ("молоко", 520.0)];
/// One window, 20 ms.
const WINDOW: usize = 320;

/// The pitch of a window of tone: the shortest lag nearly as alike as the most alike one.
fn pitch(window: &[i16]) -> f64 {
    let lags = (RATE as usize / 700)..=(RATE as usize / 150);
    let alike = |lag: usize| -> f64 {
        let (mut sum, mut a, mut b) = (0.0, 0.0, 0.0);
        for i in 0..window.len() - lag {
            let (x, y) = (f64::from(window[i]), f64::from(window[i + lag]));
            sum += x * y;
            a += x * x;
            b += y * y;
        }
        sum / (a * b).sqrt().max(1.0)
    };
    let scores: Vec<(usize, f64)> = lags.map(|lag| (lag, alike(lag))).collect();
    let best = scores.iter().map(|(_, score)| *score).fold(f64::MIN, f64::max);
    let lag = scores.iter().find(|(_, score)| *score >= 0.9 * best).map_or(1, |(lag, _)| *lag);
    f64::from(RATE) / lag as f64
}

/// The words in this sound: each run of tone (two windows or more) is the word of the nearest pitch.
fn words_in(pcm: &[i16]) -> String {
    let mut words = Vec::new();
    let mut run: Vec<f64> = Vec::new();
    let close = |run: &mut Vec<f64>, words: &mut Vec<&str>| {
        if run.len() >= 2 {
            let heard = run[run.len() / 2];
            let word = WORDS.iter().min_by(|a, b| (a.1 - heard).abs().total_cmp(&(b.1 - heard).abs())).unwrap();
            words.push(word.0);
        }
        run.clear();
    };
    for window in pcm.as_chunks::<WINDOW>().0 {
        let rms = (window.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / WINDOW as f64).sqrt();
        if 20.0 * (rms / 32768.0).max(1e-9).log10() > -45.0 {
            run.push(pitch(window));
        } else {
            close(&mut run, &mut words);
        }
    }
    close(&mut run, &mut words);
    words.join(" ")
}

/// «Слух» for the test: the words of the tones, at home or in a cloud; it may be slow, or fail, or hear by a line.
#[derive(Default)]
struct ToneHear {
    home: bool,
    calls: AtomicUsize,
    slow: Option<Duration>,
    fails: bool,
    line: Mutex<Option<Line>>,
}

impl ToneHear {
    fn at_home(home: bool) -> Arc<ToneHear> {
        Arc::new(ToneHear { home, ..ToneHear::default() })
    }
}

impl Hear for ToneHear {
    fn ready(&self) -> bool {
        true
    }

    fn at_home(&self) -> bool {
        self.home
    }

    fn model(&self) -> Option<String> {
        Some("tones".into())
    }

    fn line(&self) -> Option<Line> {
        self.line.lock().unwrap().take()
    }

    fn recognize(&self, pcm: Vec<i16>) -> BoxFuture<'static, Result<Recognized, String>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let (slow, fails) = (self.slow, self.fails);
        Box::pin(async move {
            if let Some(slow) = slow {
                tokio::time::sleep(slow).await;
            }
            if fails {
                return Err("no answer".into());
            }
            Ok(Recognized { text: words_in(&pcm), language: Some("ru".into()), model: None })
        })
    }
}

fn tone(word: usize, ms: f64) -> Vec<i16> {
    test_audio::voice_at_pitch(ms, -20.0, WORDS[word].1)
}

fn quiet(ms: f64) -> Vec<i16> {
    test_audio::silence(ms)
}

/// «Купи хлеб … и молоко»: two pieces, a pause between them, and the silence after.
fn phrase() -> Vec<i16> {
    [
        quiet(300.0),
        tone(0, 300.0),
        quiet(100.0),
        tone(1, 300.0),
        quiet(600.0),
        tone(2, 300.0),
        quiet(100.0),
        tone(3, 400.0),
        quiet(1500.0),
    ]
    .concat()
}

fn pcm_bytes(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|sample| sample.to_le_bytes()).collect()
}

/// The sound as a phone's Opus: 20 ms packets, each after its length.
fn opus_bytes(samples: &[i16]) -> Vec<u8> {
    let mut encoder = Encoder::new(RATE, 1, Application::Voip).unwrap();
    let packets: Vec<Vec<u8>> =
        samples.as_chunks::<WINDOW>().0.iter().map(|frame| encoder.encode(frame, WINDOW).unwrap()).collect();
    opus_frames::frame(&packets)
}

/// Bytes in pieces of odd sizes, in turn.
fn odd_pieces(bytes: &[u8]) -> Vec<Bytes> {
    let sizes = [1, 333, 4097, 7, 999, 2, 1601];
    let mut pieces = Vec::new();
    let mut at = 0;
    for size in sizes.iter().cycle() {
        if at >= bytes.len() {
            break;
        }
        let end = (at + size).min(bytes.len());
        pieces.push(Bytes::copy_from_slice(&bytes[at..end]));
        at = end;
    }
    pieces
}

/// A body the test sends piece by piece, and keeps open until it lets it go.
fn streamed() -> (mpsc::UnboundedSender<Result<Bytes, std::io::Error>>, Body) {
    let (sender, pieces) = mpsc::unbounded_channel();
    (sender, Body::from_stream(UnboundedReceiverStream::new(pieces)))
}

/// The answer's events, line by line.
struct Events {
    body: axum::body::BodyDataStream,
    held: Vec<u8>,
}

impl Events {
    fn of(response: Response) -> Events {
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/x-ndjson; charset=utf-8");
        Events { body: response.into_body().into_data_stream(), held: Vec::new() }
    }

    /// The next event; None once the stream ended.
    async fn next(&mut self) -> Option<Value> {
        loop {
            if let Some(at) = self.held.iter().position(|&byte| byte == b'\n') {
                let line: Vec<u8> = self.held.drain(..=at).collect();
                return Some(serde_json::from_slice(&line).unwrap());
            }
            let piece =
                tokio::time::timeout(Duration::from_secs(300), self.body.next()).await.expect("an event in time");
            self.held.extend_from_slice(&piece?.unwrap());
        }
    }

    /// Every event up to the stream's end.
    async fn rest(&mut self) -> Vec<Value> {
        let mut events = Vec::new();
        while let Some(event) = self.next().await {
            events.push(event);
        }
        events
    }
}

fn partials(events: &[Value]) -> Vec<String> {
    events.iter().filter_map(|event| event["partial"].as_str().map(str::to_string)).collect()
}

/// The ear over a whole phrase sent at once in odd pieces, the body kept open: its id first, the words as each piece
/// is read, the hub's silence, then the thought — and the ear closed.
async fn heard_whole(format: Format, bytes: Vec<u8>) {
    let ears = LiveEars::new();
    let hear = ToneHear::at_home(false);
    let (sender, body) = streamed();
    let mut events = Events::of(open(ears.clone(), hear.clone(), format, body, "u-1"));
    let first = events.next().await.unwrap();
    assert!(first["ear"].as_str().is_some_and(|ear| ear.starts_with("e-") && ear.len() == 14), "{first}");
    assert_eq!(ears.open_ears(), 1);
    for piece in odd_pieces(&bytes) {
        sender.send(Ok(piece)).unwrap();
    }
    let events = events.rest().await;
    assert_eq!(partials(&events), ["купи хлеб", "купи хлеб и молоко"], "{events:?}");
    let silence = events.iter().position(|event| event["silence"] == true).expect("the hub heard the end");
    let last = events.last().unwrap();
    assert_eq!(last, &json!({ "text": "купи хлеб и молоко", "heard": "cloud", "model": "tones", "final": true }));
    assert!(silence < events.len() - 1, "the silence before the thought");
    assert_eq!(hear.calls.load(Ordering::SeqCst), 2, "a cloud «Слух» reads each piece once, nothing again");
    drop(sender);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(ears.open_ears(), 0, "the ear closed with its thought");
}

#[tokio::test]
async fn a_phrase_sent_as_pcm_in_odd_pieces_comes_back_as_words_and_the_thought() {
    heard_whole(Format::Pcm, pcm_bytes(&phrase())).await;
}

#[tokio::test]
async fn a_phrase_sent_as_opus_in_odd_pieces_comes_back_as_the_same_thought() {
    heard_whole(Format::Opus, opus_bytes(&phrase())).await;
}

/// With «Слух» at home the open piece is read again each half second of it: «купи» shows before its piece is cut.
/// Another ear opened meanwhile gets whole pieces only: one ear of the hub reads again at a time.
#[tokio::test]
async fn at_home_the_open_piece_is_read_again_and_only_by_one_ear_at_a_time() {
    let ears = LiveEars::new();
    let hear = ToneHear::at_home(true);
    let (first, body) = streamed();
    let mut one = Events::of(open(ears.clone(), hear.clone(), Format::Pcm, body, "u-1"));
    let (second, body) = streamed();
    let mut two = Events::of(open(ears.clone(), hear.clone(), Format::Opus, body, "u-2"));
    one.next().await.unwrap();
    two.next().await.unwrap();
    let (pcm, opus) = (pcm_bytes(&phrase()), opus_bytes(&phrase()));
    // As the phones send it: 100 ms of sound a piece, the first phone a little ahead.
    let pcm_pieces: Vec<&[u8]> = pcm.chunks(3200).collect();
    let opus_pieces: Vec<&[u8]> = opus.chunks(opus.len() / pcm_pieces.len() + 1).collect();
    for at in 0..pcm_pieces.len() + 1 {
        if let Some(piece) = pcm_pieces.get(at) {
            // An ear whose thought is over reads no more: what the phone still sends goes nowhere.
            let _ = first.send(Ok(Bytes::copy_from_slice(piece)));
        }
        if let Some(piece) = at.checked_sub(1).and_then(|at| opus_pieces.get(at)) {
            let _ = second.send(Ok(Bytes::copy_from_slice(piece)));
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    let (one, two) = (one.rest().await, two.rest().await);
    let words = partials(&one);
    assert_eq!(words.first().map(String::as_str), Some("купи"), "a word before its piece's end: {words:?}");
    assert!(words.contains(&"купи хлеб и".to_string()), "the second piece grows too: {words:?}");
    assert_eq!(one.last().unwrap()["text"], "купи хлеб и молоко");
    assert_eq!(one.last().unwrap()["heard"], "home");
    assert_eq!(partials(&two), ["купи хлеб", "купи хлеб и молоко"], "whole pieces only");
    assert_eq!(two.last().unwrap()["text"], "купи хлеб и молоко");
}

/// A cloud «Слух» with a line: the words come as they are said, each replaced by what is settled, and no piece is read
/// again.
#[tokio::test]
async fn a_cloud_that_hears_as_one_speaks_gives_the_words_at_once() {
    let (line, mut hearing) = Line::open();
    let hear = Arc::new(ToneHear { line: Mutex::new(Some(line)), ..ToneHear::default() });
    let (sender, body) = streamed();
    let mut events = Events::of(open(LiveEars::new(), hear.clone(), Format::Pcm, body, "u-1"));
    events.next().await.unwrap();
    let say = |sound: &[Vec<i16>]| sender.send(Ok(Bytes::from(pcm_bytes(&sound.concat())))).unwrap();
    say(&[quiet(300.0), tone(0, 300.0)]);
    assert!(matches!(hearing.next().await, Some(line::Order::Sound(_))));
    hearing.say("купи".into());
    assert_eq!(events.next().await.unwrap(), json!({ "partial": "купи" }));
    say(&[quiet(100.0), tone(1, 300.0), quiet(600.0), tone(2, 300.0)]);
    settle(&mut hearing, "Купи хлеб").await;
    assert_eq!(events.next().await.unwrap(), json!({ "partial": "Купи хлеб" }));
    hearing.say("и".into());
    assert_eq!(events.next().await.unwrap(), json!({ "partial": "Купи хлеб и" }));
    say(&[quiet(100.0), tone(3, 400.0), quiet(1500.0)]);
    settle(&mut hearing, "и молоко").await;
    let rest = events.rest().await;
    assert_eq!(partials(&rest), ["Купи хлеб и молоко"], "{rest:?}");
    assert_eq!(rest.last().unwrap()["text"], "Купи хлеб и молоко");
    assert_eq!(hear.calls.load(Ordering::SeqCst), 0);
}

/// The phone's «готово» — the body's own end — reads what was said to its end, with no silence of the hub's.
#[tokio::test]
async fn the_bodys_end_reads_what_was_said_so_far() {
    let ears = LiveEars::new();
    let (sender, body) = streamed();
    let mut events = Events::of(open(ears, ToneHear::at_home(false), Format::Pcm, body, "u-1"));
    let said = [quiet(300.0), tone(0, 300.0), quiet(100.0), tone(3, 300.0)].concat();
    for piece in odd_pieces(&pcm_bytes(&said)) {
        sender.send(Ok(piece)).unwrap();
    }
    drop(sender);
    let events = events.rest().await;
    assert!(!events.iter().any(|event| event["silence"] == true), "{events:?}");
    assert_eq!(events.last().unwrap()["text"], "купи молоко");
}

/// ✕: only the person's own, and nothing comes after it — no thought. The stream dropped (the phone's `up-cancel`)
/// closes the ear the same way.
#[tokio::test]
async fn cancel_keeps_nothing_and_only_the_persons_own_ear_is_cancelled() {
    let ears = LiveEars::new();
    let (sender, body) = streamed();
    let mut events = Events::of(open(ears.clone(), ToneHear::at_home(false), Format::Pcm, body, "u-1"));
    let ear = events.next().await.unwrap()["ear"].as_str().unwrap().to_string();
    let said = [quiet(300.0), tone(0, 300.0), quiet(100.0), tone(1, 300.0), quiet(600.0), tone(2, 300.0)].concat();
    sender.send(Ok(Bytes::from(pcm_bytes(&said)))).unwrap();
    assert_eq!(events.next().await.unwrap()["partial"], "купи хлеб");
    assert!(!ears.cancel(&ear, "u-2"), "another person's ✕ does nothing");
    assert!(!ears.cancel("e-000000000000", "u-1"));
    assert!(ears.cancel(&ear, "u-1"));
    let rest = events.rest().await;
    assert!(rest.is_empty(), "nothing after ✕: {rest:?}");
    assert_eq!(ears.open_ears(), 0);
    assert!(!ears.cancel(&ear, "u-1"), "gone");

    let (sender, body) = streamed();
    let response = open(ears.clone(), ToneHear::at_home(false), Format::Pcm, body, "u-1");
    sender.send(Ok(Bytes::from(pcm_bytes(&said)))).unwrap();
    drop(response);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(ears.open_ears(), 0, "the answer's reader gone: the ear stops");
    let (sender, body) = streamed();
    let mut events = Events::of(open(ears.clone(), ToneHear::at_home(false), Format::Pcm, body, "u-1"));
    events.next().await.unwrap();
    sender.send(Err(std::io::Error::other("the line broke"))).unwrap();
    assert!(events.rest().await.is_empty(), "a broken line: no thought");
}

/// «Слух» that does not answer, and sound that does not read, end the ear with an error and no thought.
#[tokio::test]
async fn a_silent_hearing_or_broken_sound_ends_with_an_error() {
    let ears = LiveEars::new();
    let failing = Arc::new(ToneHear { fails: true, ..ToneHear::default() });
    let (sender, body) = streamed();
    let mut events = Events::of(open(ears.clone(), failing, Format::Pcm, body, "u-1"));
    sender.send(Ok(Bytes::from(pcm_bytes(&phrase())))).unwrap();
    let events = events.rest().await;
    assert!(events.last().unwrap()["error"].as_str().is_some_and(|error| error.contains("no answer")), "{events:?}");
    assert!(!events.iter().any(|event| event["final"] == true));

    let (sender, body) = streamed();
    let mut events = Events::of(open(ears, ToneHear::at_home(false), Format::Opus, body, "u-1"));
    sender.send(Ok(Bytes::from_static(&[0xff, 0xff, 1, 2, 3]))).unwrap();
    let events = events.rest().await;
    assert!(events.last().unwrap()["error"].as_str().is_some_and(|error| error.contains("Opus")), "{events:?}");
}

/// «Слух» that never answers does not hold the ear: it ends with an error at its time.
#[tokio::test(start_paused = true)]
async fn a_hearing_that_never_answers_ends_the_ear_in_its_time() {
    let ears = LiveEars::new();
    let stuck = Arc::new(ToneHear { slow: Some(Duration::from_secs(3600)), ..ToneHear::default() });
    let (sender, body) = streamed();
    let mut events = Events::of(open(ears.clone(), stuck, Format::Pcm, body, "u-1"));
    let started = Instant::now();
    sender.send(Ok(Bytes::from(pcm_bytes(&phrase())))).unwrap();
    drop(sender);
    let events = events.rest().await;
    assert!(events.last().unwrap()["error"].is_string(), "{events:?}");
    assert!(started.elapsed() <= WALL_MAX + LAST_READ, "{:?}", started.elapsed());
    assert_eq!(ears.open_ears(), 0);
}

/// Nobody spoke: the hub says so and gives an empty thought.
#[tokio::test]
async fn nobody_speaking_ends_with_an_empty_thought() {
    let ears = LiveEars::new();
    let (sender, body) = streamed();
    let mut events = Events::of(open(ears, ToneHear::at_home(false), Format::Pcm, body, "u-1"));
    sender.send(Ok(Bytes::from(pcm_bytes(&quiet(START_WAIT_MS as f64 + 500.0))))).unwrap();
    let events = events.rest().await;
    assert_eq!(events[1], json!({ "silence": true }));
    assert_eq!(events[2]["text"], "");
}

#[test]
fn the_query_takes_dictation_in_pcm_or_opus_only() {
    let query = |mode: Option<&str>, format: Option<&str>| LiveQuery {
        mode: mode.map(str::to_string),
        format: format.map(str::to_string),
        ..LiveQuery::default()
    };
    assert_eq!(query(Some("dictate"), Some("pcm")).dictation().unwrap(), Format::Pcm);
    assert_eq!(query(Some("dictate"), Some("opus")).dictation().unwrap(), Format::Opus);
    for (mode, format) in [(Some("talk"), Some("pcm")), (None, Some("pcm")), (Some("dictate"), None)] {
        let refused = query(mode, format).dictation().unwrap_err();
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    }
    assert_eq!(query(Some("dictate"), Some("wav")).dictation().unwrap_err().status, StatusCode::BAD_REQUEST);
}

/// The talk through the phone (stage 2): its format, its own settings, one part it knows.
#[test]
fn the_query_of_a_talk_says_its_format_its_settings_and_its_part() {
    let talk = |echo: Option<&str>, aloud: Option<&str>, part: Option<&str>| LiveQuery {
        mode: Some("talk".into()),
        format: Some("opus".into()),
        echo: echo.map(str::to_string),
        aloud: aloud.map(str::to_string),
        part: part.map(str::to_string),
        voice: None,
    };
    let plain = talk(None, None, None);
    assert!(plain.talk());
    assert_eq!(plain.format().unwrap(), Format::Opus);
    assert_eq!(plain.own(), Own { aloud: true, echo: false }, "aloud unless the phone says not");
    assert_eq!(talk(Some("1"), Some("0"), None).own(), Own { aloud: false, echo: true });
    assert_eq!(talk(None, None, Some("touch")).talk_part().unwrap(), Some("touch"));
    assert_eq!(talk(None, None, Some("desk")).talk_part().unwrap_err().status, StatusCode::BAD_REQUEST);
    let plays = |voice: &str| LiveQuery { voice: Some(voice.into()), ..talk(None, None, None) }.voice();
    assert_eq!((plays("opus"), plays("pcm")), (Some(Format::Opus), Some(Format::Pcm)));
    assert_eq!((plays("mp3"), plain.voice()), (None, None), "in no way this hub knows: whole sounds, and no refusal");
}

/// The test's own «Слух» hears the tones' words, through Opus too.
#[test]
fn the_tones_read_as_their_words() {
    let said = [quiet(200.0), tone(0, 300.0), quiet(100.0), tone(1, 300.0), quiet(100.0), tone(2, 300.0)].concat();
    let said = [said, quiet(100.0), tone(3, 300.0), quiet(200.0)].concat();
    assert_eq!(words_in(&said), "купи хлеб и молоко");
    let bytes = opus_bytes(&said);
    let mut sound = Sound::new(Format::Opus).unwrap();
    let decoded: Vec<i16> = odd_pieces(&bytes).iter().flat_map(|piece| sound.samples(piece).unwrap()).collect();
    assert_eq!(decoded.len(), said.len() / WINDOW * WINDOW);
    assert_eq!(words_in(&decoded), "купи хлеб и молоко");
    let mut pcm = Sound::new(Format::Pcm).unwrap();
    let read: Vec<i16> = odd_pieces(&pcm_bytes(&said)).iter().flat_map(|piece| pcm.samples(piece).unwrap()).collect();
    assert_eq!(read, said, "a sample cut between pieces waits for its other byte");
}
