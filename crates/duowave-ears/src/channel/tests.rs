//! The channel's tests: a fake port (frames in, what was played out), a scripted Thinking, a fake «Слух» that hears
//! the texts it is given, and a voice whose every phrase is a tenth of a second of sound.

use std::collections::VecDeque;
use std::sync::Mutex;

use futures::future::BoxFuture;
use serde_json::{json, Value};

use super::*;
use crate::core::events::EventBus;
use crate::core::requests::{monotonic_clock, RequestHooks, RequestKind, RequestView};
use crate::door::script::{Script, Step as Does};
use crate::door::{Expects, NoticeWhy, Outside, Urgency};
use crate::ear::player::ComputerPlayer;
use crate::ear::port::fake::FakePort;
use crate::ear::port::{Canceller, Echo};
use crate::speech::test_audio;
use crate::storage::db::Db;

/// A live model that hears and speaks in the call (channel/live.rs).
mod live;
/// A phone's talk on this channel (phone.rs).
mod phone;
/// A live model's call on a phone (docs/plans/phone-live-voice.md).
mod phone_live;
mod phone_live_sample;

/// «Слух» that hears these texts, one a piece, each with the language it reports (none: it tells none).
/// `FAILS` for a text: it does not answer.
struct FakeHear {
    texts: Mutex<VecDeque<(String, Option<String>)>>,
    voices_by: Mutex<Option<Arc<dyn VadEngine>>>,
    line: Mutex<Option<Line>>,
    /// It is not set up.
    deaf: std::sync::atomic::AtomicBool,
}

const FAILS: &str = "<no answer>";
/// It takes a second to hear the text after this.
const SLOWLY: &str = "<slowly>";

impl FakeHear {
    fn of(texts: &[&str]) -> Arc<FakeHear> {
        let texts = Mutex::new(texts.iter().map(|text| (text.to_string(), None)).collect());
        Arc::new(FakeHear { texts, voices_by: Mutex::new(None), line: Mutex::new(None), deaf: Default::default() })
    }

    /// It tells a voice from any other sound by this model.
    fn tells_voices_by(&self, model: impl VadEngine + 'static) {
        *self.voices_by.lock().unwrap() = Some(Arc::new(model));
    }

    /// The next ear is heard while one speaks: the recognizer's end of its line.
    fn hears_as_said(&self) -> line::Hearing {
        let (line, hearing) = Line::open();
        *self.line.lock().unwrap() = Some(line);
        hearing
    }

    fn more(&self, text: &str) {
        self.texts.lock().unwrap().push_back((text.to_string(), None));
    }

    /// A piece it hears in a language it reports.
    fn more_in(&self, text: &str, language: &str) {
        self.texts.lock().unwrap().push_back((text.to_string(), Some(language.to_string())));
    }
}

/// The recognizer's end of a line takes the sound up to the end of a piece, and settles its words.
pub(super) async fn settle(hearing: &mut line::Hearing, text: &str) {
    loop {
        match hearing.next().await.expect("the ear is open") {
            line::Order::Sound(_) => {}
            line::Order::End(settled) => {
                let heard = crate::speech::heard::Heard { text: text.to_string(), ..Default::default() };
                return settled.send(Ok(heard)).unwrap_or_else(|_| panic!("nobody waits for «{text}»"));
            }
        }
    }
}

impl Hear for FakeHear {
    fn ready(&self) -> bool {
        !self.deaf.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn at_home(&self) -> bool {
        true
    }

    fn voice_check(&self) -> Option<Arc<dyn VadEngine>> {
        self.voices_by.lock().unwrap().clone()
    }

    fn line(&self) -> Option<Line> {
        self.line.lock().unwrap().take()
    }

    fn recognize(&self, _pcm: Vec<i16>) -> BoxFuture<'static, Result<Recognized, String>> {
        let (text, language) = self.texts.lock().unwrap().pop_front().unwrap_or_default();
        Box::pin(async move {
            if text == FAILS {
                return Err("no answer".to_string());
            }
            let text = match text.strip_prefix(SLOWLY) {
                Some(text) => {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    text.to_string()
                }
                None => text,
            };
            Ok(Recognized { text, language, model: None })
        })
    }
}

/// A voice: every phrase is 100 ms of quiet sound; how many were made. Beside them the private ones, which the voice of
/// one answer said, each with whether only a voice of the home might. The last: it stands there and makes no sound.
#[derive(Default)]
struct FakeSpeak(Mutex<Vec<String>>, Arc<Mutex<Vec<(String, bool)>>>, std::sync::atomic::AtomicBool);

impl Speak for FakeSpeak {
    fn ready(&self) -> bool {
        true
    }

    fn synthesize(&self, text: &str, _cancel: &CancellationToken) -> BoxFuture<'static, Option<(Vec<i16>, u32)>> {
        self.0.lock().unwrap().push(text.to_string());
        let sound = (!self.2.load(std::sync::atomic::Ordering::Relaxed)).then(|| (vec![1; 1600], 16_000));
        Box::pin(async { sound })
    }

    fn for_private(&self, only_home: bool) -> Arc<dyn Speak> {
        Arc::new(FakePrivate(self.1.clone(), only_home))
    }
}

/// The voice of one private answer.
struct FakePrivate(Arc<Mutex<Vec<(String, bool)>>>, bool);

impl Speak for FakePrivate {
    fn ready(&self) -> bool {
        true
    }

    fn synthesize(&self, text: &str, _cancel: &CancellationToken) -> BoxFuture<'static, Option<(Vec<i16>, u32)>> {
        self.0.lock().unwrap().push((text.to_string(), self.1));
        Box::pin(async { Some((vec![1; 1600], 16_000)) })
    }
}

/// The trips the ear began, the oldest first, and those of them it offered to Thinking.
#[derive(Default)]
struct TestTrips {
    begun: Mutex<Vec<Arc<RequestHandle>>>,
    offered: Mutex<Vec<String>>,
}

/// The journal's own part of a trip: none here, a test looks at the trips itself.
struct NoJournal;

impl RequestHooks for NoJournal {
    fn changed(&self, _trip: &RequestHandle) {}

    fn ended(&self, _trip: &RequestHandle) {}
}

impl Trips for TestTrips {
    fn begin(&self) -> Option<Arc<RequestHandle>> {
        let mut begun = self.begun.lock().unwrap();
        let view = json!({
            "id": format!("trip-{}", begun.len() + 1),
            "device": DEVICE,
            "kind": "voice",
            "mode": "own",
            "status": "active",
            "startedAt": "2026-12-30T12:00:00.000Z",
        });
        let view: RequestView = serde_json::from_value(view).unwrap();
        let trip = Arc::new(RequestHandle::new(view, Arc::new(NoJournal), monotonic_clock()));
        begun.push(trip.clone());
        Some(trip)
    }

    fn offer(&self, trip: Arc<RequestHandle>) {
        self.offered.lock().unwrap().push(trip.id());
    }
}

impl TestTrips {
    /// Every trip, going or ended, the newest first.
    fn all(&self) -> Vec<RequestView> {
        self.begun.lock().unwrap().iter().rev().map(|trip| trip.snapshot()).collect()
    }
}

/// The computer's own player: how the channel ducked it, and the hands it was given. It is the computer's only.
#[derive(Default)]
struct TestPlayer {
    holds: std::sync::atomic::AtomicBool,
    ducked: Mutex<Vec<bool>>,
    hands: Mutex<Vec<Value>>,
}

impl ComputerPlayer for TestPlayer {
    fn duck(&self, on: bool) {
        self.ducked.lock().unwrap().push(on);
    }

    fn holds(&self) -> bool {
        self.holds.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn hand(&self, device: &str, args: &Value) -> Option<Result<(), String>> {
        (device == DEVICE).then(|| {
            self.hands.lock().unwrap().push(args.clone());
            Ok(())
        })
    }
}

/// Thinking that pauses the computer's player and says so, and the hand it sends.
fn pauses_the_player() -> (Script, Value) {
    let (hand, args) = crate::ear::hands::hand_of(&crate::ear::Command::PausePlayer);
    let sent = What::Hands { call: "h-1".into(), device: DEVICE.into(), hand, args: args.clone() };
    let script = Script::answering(move |_| {
        vec![Does::Event(sent.clone()), Does::say("Поставила на паузу."), Does::end(Outcome::Answered)]
    });
    (script, args)
}

/// The home's clock in a test: 23:00.
const MINUTE: u16 = 23 * 60;

struct Rig {
    port: Arc<FakePort>,
    script: Arc<Script>,
    hear: Arc<FakeHear>,
    speak: Arc<FakeSpeak>,
    settings: Arc<SettingsService>,
    channel: Arc<VoiceChannel>,
    trips: Arc<TestTrips>,
    player: Arc<TestPlayer>,
    /// What the channel wrote to the event log.
    course: Arc<Mutex<Vec<crate::course::Event>>>,
}

impl Rig {
    /// The `talk.joined` events written so far: how each phrase said while the hub thought went.
    /// The `talk.endpoint` events written.
    fn endpoints(&self) -> Vec<Value> {
        let course = self.course.lock().unwrap();
        course
            .iter()
            .filter(|event| event.kind == crate::course::kinds::TALK_ENDPOINT)
            .filter_map(|event| event.data.clone())
            .collect()
    }

    fn joined(&self) -> Vec<String> {
        let course = self.course.lock().unwrap();
        course
            .iter()
            .filter(|event| event.kind == crate::course::kinds::TALK_JOINED)
            .map(|event| event.field("how").unwrap_or_default().to_string())
            .collect()
    }

    /// The person speaks `sound` in time: frames of 0.1 s, as a microphone gives them (speaking over is measured by the
    /// clock).
    async fn say_in_time(&self, sound: Vec<i16>) {
        for frame in sound.chunks(1_600) {
            self.port.hear(frame);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The `talk.line` events written so far: (what, end, by).
    fn lines(&self) -> Vec<(String, String, Option<String>)> {
        let course = self.course.lock().unwrap();
        course
            .iter()
            .filter(|event| event.kind == crate::course::kinds::TALK_LINE)
            .map(|event| {
                (
                    event.field("what").unwrap_or_default().to_string(),
                    event.field("end").unwrap_or_default().to_string(),
                    event.field("by").map(str::to_string),
                )
            })
            .collect()
    }

    /// The `talk.session` events written so far: (phase, why).
    fn sessions(&self) -> Vec<(String, String)> {
        let course = self.course.lock().unwrap();
        course
            .iter()
            .filter(|event| event.kind == crate::course::kinds::TALK_SESSION)
            .map(|event| {
                (
                    event.field("phase").unwrap_or_default().to_string(),
                    event.field("why").unwrap_or_default().to_string(),
                )
            })
            .collect()
    }
}

fn rig(script: Script, heard: &[&str]) -> Rig {
    rig_with(script, heard, None)
}

/// A rig whose ear has a turn model (Smart Turn in shadow).
fn rig_with(script: Script, heard: &[&str], turn_model: Option<TurnModel>) -> Rig {
    rig_of(script, heard, turn_model, None)
}

fn rig_of(script: Script, heard: &[&str], turn_model: Option<TurnModel>, voice_model: Option<VoiceModel>) -> Rig {
    rig_live(script, heard, turn_model, voice_model, None)
}

/// A rig of a home that may have a live model (live.rs).
fn rig_live(
    script: Script,
    heard: &[&str],
    turn_model: Option<TurnModel>,
    voice_model: Option<VoiceModel>,
    live: Option<Arc<dyn LiveTalks>>,
) -> Rig {
    let port = Arc::new(FakePort::default());
    let script = Arc::new(script);
    let hear = FakeHear::of(heard);
    let speak = Arc::new(FakeSpeak::default());
    let course = Arc::new(Mutex::new(Vec::new()));
    let settings = Arc::new(SettingsService::new(Arc::new(Db::memory()), EventBus::new()));
    // No quiet hours in a test: the clock of the day is not the test's.
    settings.set(&QUIET_HOURS, &QuietHours { from: 0, to: 0 }, None).unwrap();
    let trips = Arc::new(TestTrips::default());
    let player = Arc::new(TestPlayer::default());
    let channel = VoiceChannel::start(Deps {
        port: port.clone(),
        thinking: script.clone(),
        hear: hear.clone(),
        speak: speak.clone(),
        settings: settings.clone(),
        events: EventBus::new(),
        others: Arc::new(|| vec!["Алиса".to_string()]),
        names: Arc::new(|| vec!["ДиВи".to_string(), "Deevi".to_string()]),
        trips: trips.clone(),
        course: {
            let course = course.clone();
            Arc::new(move |event| course.lock().unwrap().push(event))
        },
        says_work: Arc::new(|work: &str| work != "w-quiet"),
        place: computer_place(),
        player: player.clone(),
        home_minute: Arc::new(|| MINUTE),
        own: None,
        took: Arc::new(|_| {}),
        turn_model,
        voice_model,
        live,
    });
    Rig { port, script, hear, speak, settings, channel, trips, player, course }
}

fn silence(ms: u64) -> Vec<i16> {
    test_audio::silence(ms as f64)
}

fn voice(ms: u64) -> Vec<i16> {
    test_audio::voice(ms as f64, -20.0)
}

/// A phrase said after the tone: quiet, the speech, the pause that ends it.
fn said(ms: u64) -> Vec<i16> {
    [silence(400), voice(ms), silence(1400)].concat()
}

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..3000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never: {what}");
}

/// The same, saying what the channel and the port were at when it never came.
async fn until_in(rig: &Rig, what: &str, done: impl Fn() -> bool) {
    for _ in 0..3000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!(
        "never: {what}; the channel {:?}, capturing {:?}, played {}, said {:?}, phrases {:?}, news {:?}",
        rig.channel.view(),
        rig.port.capturing(),
        rig.port.played().len(),
        spoken(rig),
        rig.script.phrases().iter().map(|phrase| phrase.text.clone()).collect::<Vec<_>>(),
        rig.script.news()
    );
}

fn spoken(rig: &Rig) -> Vec<String> {
    rig.speak.0.lock().unwrap().clone()
}

#[tokio::test(start_paused = true)]
async fn a_press_hears_a_thought_and_the_answer_is_said_through_the_port() {
    let rig = rig(Script::saying("Сейчас пять часов."), &["который час"]);
    rig.channel.set_person("u-1", "Аня");
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing() == Some(true)).await;
    assert!(rig.port.hear(&said(900)));
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    let phrase = rig.script.phrases().remove(0);
    assert_eq!((phrase.text.as_str(), phrase.opened), ("который час", Opened::Button));
    assert_eq!((phrase.to.by, phrase.to.name.as_deref()), (By::Button, Some(APP)));
    assert_eq!(phrase.who.person.as_deref(), Some("u-1"), "the person on this computer's panel speaks");
    assert_eq!(phrase.place.kind, Kind::Computer);
    assert!(phrase.budget.voice);
    until("the answer is said", || spoken(&rig) == ["Сейчас пять часов."]).await;
    until("the channel is quiet again", || rig.channel.view().state == State::Quiet).await;
    assert!(
        rig.script
            .news()
            .iter()
            .any(|news| matches!(&news.what, Told::Said { turn, at: Some(_) } if *turn == phrase.turn)),
        "Thinking hears the answer was heard to its end"
    );
    assert_eq!(rig.port.capturing(), None, "the microphone is closed when the talk is over");
    assert!(rig.port.played().iter().any(|(samples, _)| samples.len() == 1600), "the phrase went out through the port");
}

/// 31.12: the Mac was busy, its voice made a phrase in half a minute, and two answers of a call went by in silence. The
/// person is told once that the words are in the chat, and hears a soft sound; the talk goes on.
#[tokio::test(start_paused = true)]
async fn an_answer_its_voice_made_no_sound_of_is_told_of_not_passed_in_silence() {
    let script = Script::answering(|_| {
        vec![Does::say("Сейчас пять часов."), Does::say("Завтра дождь."), Does::end(Outcome::Answered)]
    });
    let rig = rig(script, &["который час"]);
    rig.speak.2.store(true, std::sync::atomic::Ordering::Relaxed);
    // Every view: a problem is in one of them only.
    let mut views = rig.channel.follow();
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing() == Some(true)).await;
    rig.port.hear(&said(900));
    until("both phrases are given up", || rig.lines().len() == 2).await;
    until("the channel is quiet again", || rig.channel.view().state == State::Quiet).await;
    let unsaid = ("answer".to_string(), "unsaid".to_string(), Some("voice".to_string()));
    assert_eq!(rig.lines(), [unsaid.clone(), unsaid]);
    let told = ("voice".to_string(), Some("Голос не ответил вовремя. Ответ написан в чате.".to_string()));
    let mut problems = Vec::new();
    while let Ok(view) = views.try_recv() {
        problems.extend(view.problem.map(|problem| (problem, view.problem_why)));
    }
    assert_eq!(problems, [told], "once in an answer");
    // The next answer is said as ever.
    rig.speak.2.store(false, std::sync::atomic::Ordering::Relaxed);
}

#[tokio::test(start_paused = true)]
async fn a_question_opens_the_window_and_the_reply_goes_back_to_it() {
    let script = Script::answering(|phrase| {
        if phrase.context.answer_to.is_some() {
            vec![Does::say("Добавлю юань."), Does::end(Outcome::Answered)]
        } else {
            vec![Does::say("Что-то ещё добавить?"), Does::ask("question"), Does::end(Outcome::Asked)]
        }
    });
    let rig = rig(script, &["сделай виджет с курсом валют", "и ещё юань"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1200));
    until("the window opens by itself", || rig.channel.view().state == State::Window).await;
    assert_eq!(rig.channel.view().why.as_deref(), Some("question"));
    rig.port.hear(&said(800));
    until("the reply reaches Thinking", || rig.script.phrases().len() == 2).await;
    let reply = rig.script.phrases().remove(1);
    assert_eq!(reply.opened, Opened::Window);
    assert_eq!((reply.context.answer_to.as_deref(), reply.context.after), (Some("question"), Some(After::Ask)));
    assert_eq!(reply.to.by, By::Window);
}

/// Finding 20 of the hand check of 09.12: a phrase the window let go (not said to the home) got silence. Now a short
/// sound says it was heard and let go; an answer said to its end gets none.
#[tokio::test(start_paused = true)]
async fn a_phrase_the_window_lets_go_gets_a_short_sound_not_silence() {
    let script = Script::answering(|phrase| {
        if phrase.context.answer_to.is_some() {
            vec![Does::end(Outcome::Dropped)]
        } else {
            vec![Does::say("Что-то ещё добавить?"), Does::ask("question"), Does::end(Outcome::Asked)]
        }
    });
    let rig = rig(script, &["сделай виджет с курсом валют", "а что на ужин"]);
    let let_go = tones::let_go(100).samples;
    let let_go_played = |rig: &Rig| rig.port.played().iter().filter(|(samples, _)| *samples == let_go).count();
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1200));
    until("the window opens by itself", || rig.channel.view().state == State::Window).await;
    assert_eq!(let_go_played(&rig), 0, "an answer gets no such sound");
    rig.port.hear(&said(800));
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    until_in(&rig, "the window lets it go with a sound", || let_go_played(&rig) == 1).await;
    until("the channel is quiet", || rig.channel.view().state == State::Quiet).await;
}

#[tokio::test(start_paused = true)]
async fn a_window_nobody_answers_closes_without_a_word() {
    let script =
        Script::answering(|_| vec![Does::say("Поставить на стол?"), Does::ask("question"), Does::end(Outcome::Asked)]);
    let rig = rig(script, &["сделай игру"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("the window opens", || rig.channel.view().state == State::Window).await;
    rig.port.hear(&silence(7_000));
    until("the window closes", || rig.channel.view().state == State::Quiet).await;
    assert!(rig.script.news().iter().any(|news| news.what == Told::NoAnswer { question: "question".into() }));
    assert_eq!(rig.script.phrases().len(), 1, "nothing more went to Thinking");
}

#[tokio::test(start_paused = true)]
async fn a_station_s_word_in_the_window_is_the_station_s() {
    let script =
        Script::answering(|_| vec![Does::say("Что-то ещё?"), Does::ask("question"), Does::end(Outcome::Asked)]);
    let rig = rig(script, &["сделай игру", "Алиса включи музыку"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("the window opens", || rig.channel.view().state == State::Window).await;
    rig.port.hear(&said(900));
    until("the window closes", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(rig.script.phrases().len(), 1, "«Алиса, …» heard by itself is the station's");
}

#[tokio::test(start_paused = true)]
async fn a_press_while_speaking_cuts_the_answer_and_listens() {
    let script = Script::answering(|_| {
        vec![Does::say("Раз."), Does::say("Два."), Does::say("Три."), Does::end(Outcome::Answered)]
    });
    let rig = rig(script, &["посчитай", "хватит"]);
    *rig.port.speed.lock().unwrap() = 50.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(700));
    until_in(&rig, "it speaks", || rig.channel.view().state == State::Speaking).await;
    rig.channel.press();
    until("it listens again", || rig.channel.view().state == State::Listening).await;
    let stop = rig.script.news().into_iter().find_map(|news| match news.what {
        Told::Stop { why, .. } => Some(why),
        _ => None,
    });
    assert_eq!(stop, Some(StopWhy::Word), "Thinking hears that its answer was cut");
    assert!(!rig.script.news().iter().any(|news| matches!(news.what, Told::Said { .. })), "a cut answer is not said");
}

#[tokio::test(start_paused = true)]
async fn a_hanging_thought_waits_and_the_next_press_goes_on_with_it() {
    let rig = rig(Script::saying("Делаю."), &["сделай виджет чтобы", "показывал курс доллара"]);
    // The pause judged by «Чутьё» is the word's (and the window's): a thought the key began is the key's to end.
    rig.channel.woken(Woken {
        word: "Компьютер".into(),
        heard: Vec::new(),
        agent: None,
        before: Vec::new(),
        at_ms: None,
        check: None,
    });
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(900), silence(4_200)].concat());
    until("«Жду.»", || spoken(&rig).iter().any(|line| line == "Жду.")).await;
    until("quiet, the thought parked", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(rig.channel.view().parked.as_deref(), Some("сделай виджет чтобы"));
    assert!(rig.script.phrases().is_empty(), "nothing went to Thinking yet");
    rig.channel.press();
    until("the microphone opens again", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1000));
    until("the whole thought reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "сделай виджет чтобы показывал курс доллара");
}

#[tokio::test(start_paused = true)]
async fn the_key_let_go_after_holding_ends_the_thought_at_once() {
    let rig = rig(Script::saying("Хорошо."), &["запиши мысль"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1500)].concat());
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.channel.release(2_000);
    until("the phrase reaches Thinking without the silence", || rig.script.phrases().len() == 1).await;
}

const NOT_CAUGHT: &str = "Не получилось расслышать.";

#[tokio::test(start_paused = true)]
async fn a_piece_that_failed_is_asked_again_and_the_phrase_goes() {
    let rig = rig(Script::saying("Хорошо."), &[FAILS, "поставь таймер"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "поставь таймер");
    until("the answer is said", || spoken(&rig) == ["Хорошо."]).await;
}

#[tokio::test(start_paused = true)]
async fn a_phrase_not_recognized_twice_is_told_and_a_part_of_it_does_not_go() {
    let rig = rig(Script::saying("Хорошо."), &["не включай", FAILS, FAILS]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(900), silence(600), voice(900), silence(500)].concat());
    tokio::time::sleep(Duration::from_secs(1)).await;
    rig.channel.release(3_000);
    until_in(&rig, "the person is told", || spoken(&rig) == [NOT_CAUGHT]).await;
    until("quiet after it", || rig.channel.view().state == State::Quiet).await;
    assert!(rig.script.phrases().is_empty(), "«не включай» without its rest goes nowhere");
}

/// In a call the failure is told too, and the call listens on: it neither ends nor falls silent.
#[tokio::test(start_paused = true)]
async fn a_call_tells_of_a_phrase_it_lost_and_listens_on() {
    let rig = rig(Script::saying("Сейчас пять."), &[FAILS, FAILS, "который час"]);
    rig.channel.session("talk");
    until("the call listens", || rig.channel.view().state == State::Listening).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the person is told", || spoken(&rig) == [NOT_CAUGHT]).await;
    until_in(&rig, "the call listens again", || rig.channel.view().state == State::Window).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the phrase said again goes", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some("talk"));
}

#[tokio::test(start_paused = true)]
async fn the_last_syllable_after_the_key_is_let_go_is_heard() {
    let rig = rig(Script::saying("Хорошо."), &["включи свет на кухне"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1_000)].concat());
    tokio::time::sleep(Duration::from_millis(50)).await;
    let let_go = Instant::now();
    rig.channel.release(1_400);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(rig.channel.view().state, State::Listening, "a word may be going on");
    until("the phrase goes", || rig.script.phrases().len() == 1).await;
    assert!(let_go.elapsed() < Duration::from_millis(400), "{:?}", let_go.elapsed());
}

#[tokio::test(start_paused = true)]
async fn the_key_let_go_in_a_silence_waits_for_nothing() {
    let rig = rig(Script::saying("Хорошо."), &["включи свет"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1_000), silence(300)].concat());
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.release(1_700);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_ne!(rig.channel.view().state, State::Listening);
}

/// The key pressed again at once: before, the press did nothing and the second phrase was lost.
#[tokio::test(start_paused = true)]
async fn a_second_phrase_said_while_the_first_is_recognized_goes_with_it() {
    let rig = rig(Script::saying("Хорошо."), &["<slowly>поставь таймер на десять минут", "и включи свет"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1_000), silence(300)].concat());
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.release(1_700);
    until("the first is being recognized", || rig.channel.view().state == State::Recognizing).await;
    rig.channel.press_held();
    until("it listens at once", || rig.channel.view().state == State::Listening).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(rig.script.phrases().is_empty(), "the first waits while the key is down");
    rig.port.hear(&[voice(900), silence(300)].concat());
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.release(3_000);
    until_in(&rig, "both go", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "поставь таймер на десять минут и включи свет");
}

/// ScreenWave's key does the same with its own command; the talk's key does not add to a command for the screen.
#[tokio::test(start_paused = true)]
async fn a_second_command_for_the_screen_goes_with_the_first_and_not_with_a_phrase_to_the_talk() {
    let rig = rig(Script::saying("Готово."), &["<slowly>открой почту", "и напиши письмо", "<slowly>открой карты"]);
    let first = [silence(400), voice(1_000), silence(300)].concat();
    rig.channel.press_held_for("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&first);
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.release(1_700);
    until("the first is being recognized", || rig.channel.view().state == State::Recognizing).await;
    rig.channel.press_held_for("touch");
    until("it listens at once", || rig.channel.view().state == State::Listening).await;
    rig.port.hear(&[voice(900), silence(300)].concat());
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.release(1_200);
    until_in(&rig, "both go", || rig.script.phrases().len() == 1).await;
    let phrase = rig.script.phrases().remove(0);
    assert_eq!((phrase.text.as_str(), phrase.to.part.as_deref()), ("открой почту и напиши письмо", Some("touch")));
    until("quiet after the answer", || rig.channel.view().state == State::Quiet).await;

    rig.channel.press_held_for("touch");
    until("the microphone opens again", || rig.port.capturing().is_some()).await;
    rig.port.hear(&first);
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.release(1_700);
    until("it is being recognized", || rig.channel.view().state == State::Recognizing).await;
    rig.channel.press_held();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(rig.channel.view().state, State::Recognizing, "a phrase to the talk is not a part of the command");
}

/// A tap while the phrase before it is recognized begins no call and loses nothing, as before.
#[tokio::test(start_paused = true)]
async fn a_tap_while_a_phrase_is_recognized_lets_it_go() {
    let rig = rig(Script::saying("Хорошо."), &["<slowly>поставь таймер"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1_000), silence(300)].concat());
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.release(1_700);
    until("it is being recognized", || rig.channel.view().state == State::Recognizing).await;
    rig.channel.press_held();
    rig.channel.release(100);
    until_in(&rig, "the phrase goes", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "поставь таймер");
    until("quiet after the answer", || rig.channel.view().state == State::Quiet).await;
    assert!(rig.sessions().is_empty(), "no call began");
}

/// A call's phrase goes as soon after its pause as before: the tail is the held key's alone.
#[tokio::test(start_paused = true)]
async fn a_calls_phrase_goes_at_its_pause_with_nothing_added() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.channel.session("talk");
    until("the call listens", || rig.channel.view().state == State::Listening).await;
    rig.port.hear(&said(900));
    let heard = Instant::now();
    until_in(&rig, "the phrase goes", || rig.script.phrases().len() == 1).await;
    assert!(heard.elapsed() <= Duration::from_millis(20), "{:?}", heard.elapsed());
}

/// 27.11, the trial of main: with the key down, a pause of two seconds sent half the thought.
#[tokio::test(start_paused = true)]
async fn a_held_key_keeps_the_thought_through_a_pause_until_it_is_let_go() {
    let rig = rig(Script::saying("Делаю."), &["сделай виджет чтобы", "показывал курс доллара"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1200), silence(2500), voice(1000), silence(600)].concat());
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(rig.script.phrases().is_empty(), "nothing goes while the key is down");
    rig.channel.release(6_000);
    until_in(&rig, "the whole thought reaches Thinking", || rig.script.phrases().len() == 1).await;
    let text = rig.script.phrases()[0].text.clone();
    assert!(text.contains("чтобы") && text.contains("доллара"), "{text}");
}

/// The pill shows the words while the person still speaks (docs/plans/voice-pill.md).
#[tokio::test(start_paused = true)]
async fn the_words_heard_so_far_show_while_the_person_still_speaks() {
    let rig = rig(Script::saying("Делаю."), &["сделай виджет чтобы", "показывал курс доллара"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1200), silence(2500)].concat());
    until_in(&rig, "the first piece is shown", || rig.channel.view().heard.as_deref() == Some("сделай виджет чтобы"))
        .await;
    assert_eq!(rig.channel.view().state, State::Listening, "the key is still down");
    rig.port.hear(&[voice(1000), silence(600)].concat());
    // The rest of the thought reaches the ear before the key goes up.
    tokio::time::sleep(Duration::from_secs(2)).await;
    rig.channel.release(6_000);
    until_in(&rig, "the whole thought reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.channel.view().heard, None, "the words go with the thought");
}

/// «Слух» that hears while one speaks: the words are in the pill as they are said, and what is settled is the thought.
/// A piece its line loses is recognized whole.
#[tokio::test(start_paused = true)]
async fn the_words_show_as_they_are_said_and_a_piece_the_line_loses_is_heard_whole() {
    let rig = rig(Script::saying("Делаю."), &["показывал курс доллара"]);
    let shows = |text: &'static str| {
        let channel = rig.channel.clone();
        async move { until(text, || channel.view().heard.as_deref() == Some(text)).await }
    };
    let mut hearing = rig.hear.hears_as_said();
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1200)].concat());
    assert!(matches!(hearing.next().await, Some(line::Order::Sound(_))));
    hearing.say("сделай виджет".into());
    shows("сделай виджет").await;
    rig.port.hear(&[silence(600), voice(1000)].concat());
    settle(&mut hearing, "Сделай виджет, чтобы").await;
    shows("Сделай виджет, чтобы").await;
    hearing.say("показывал".into());
    shows("Сделай виджет, чтобы показывал").await;
    assert!(rig.script.phrases().is_empty(), "words not settled go nowhere");
    drop(hearing);
    rig.channel.release(6_000);
    until_in(&rig, "the whole thought reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "Сделай виджет, чтобы показывал курс доллара");
}

/// The pill underlines the answer's phrase that sounds now.
#[tokio::test(start_paused = true)]
async fn the_phrase_that_sounds_now_is_in_the_view() {
    let script = Script::answering(|_| vec![Does::say("Раз."), Does::say("Два."), Does::end(Outcome::Answered)]);
    let rig = rig(script, &["посчитай"]);
    *rig.port.speed.lock().unwrap() = 50.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(700));
    until_in(&rig, "the first phrase sounds", || rig.channel.view().saying.as_deref() == Some("Раз.")).await;
    until_in(&rig, "the second phrase sounds", || rig.channel.view().saying.as_deref() == Some("Два.")).await;
    until("the channel is quiet again", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(rig.channel.view().saying, None);
}

fn with_key(rig: &Rig, activation: KeyActivation, auto_end: bool) {
    let voice_settings = TalkVoice { activation, auto_end, ..TalkVoice::default() };
    rig.settings.set(&TALK_VOICE, &voice_settings, None).unwrap();
}

/// The owner, 22.12: a short press of the key is the call, the key again ends it, and no answer sounds after that.
#[tokio::test(start_paused = true)]
async fn a_tap_of_the_key_begins_the_talk_and_a_tap_again_ends_it() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час", "а в Лиссабоне"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.channel.release(120);
    until("the talk stands", || rig.channel.view().session.as_deref() == Some("talk")).await;
    rig.port.hear(&said(900));
    until("the first phrase goes by its pause", || rig.script.phrases().len() == 1).await;
    until_in(&rig, "it listens again by itself", || rig.channel.view().state == State::Window).await;
    rig.port.hear(&said(900));
    until("the second phrase goes", || rig.script.phrases().len() == 2).await;
    until_in(&rig, "it listens again", || rig.channel.view().state == State::Window).await;
    rig.channel.press_held();
    rig.channel.release(80);
    until("the talk is over", || {
        let view = rig.channel.view();
        view.session.is_none() && view.state == State::Quiet
    })
    .await;
    assert_eq!(rig.sessions(), [("began".to_string(), "button".to_string()), ("ended".to_string(), "key".to_string())]);
}

/// The key held is the walkie-talkie: one phrase and no talk after it; in a talk the phrase goes and the talk stands.
#[tokio::test(start_paused = true)]
async fn a_hold_of_the_key_is_one_phrase_and_leaves_a_talk_as_it_was() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час", "а в Праге"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    rig.channel.release(1_500);
    until("the phrase goes", || rig.script.phrases().len() == 1).await;
    until("quiet after the answer", || rig.channel.view().state == State::Quiet).await;
    assert!(rig.sessions().is_empty(), "a hold begins no talk");

    rig.channel.session("talk");
    until("the talk listens", || rig.channel.view().state == State::Listening).await;
    rig.port.hear(&silence(300));
    tokio::time::sleep(Duration::from_millis(400)).await;
    rig.channel.press_held();
    rig.port.hear(&said(900));
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    rig.channel.release(1_500);
    until("the phrase goes in the talk", || rig.script.phrases().len() == 2).await;
    until_in(&rig, "the talk listens on", || rig.channel.view().state == State::Window).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some("talk"));
}

/// The right ⌥ types letters too: held with another key, it opens nothing for good, and a talk that stood goes on.
#[tokio::test(start_paused = true)]
async fn a_held_key_that_typed_a_letter_sends_nothing() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    rig.channel.drop_held();
    until("the microphone closes", || rig.channel.view().state == State::Quiet).await;
    rig.channel.release(900);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(rig.script.phrases().is_empty(), "nothing was said to anyone");
    assert!(rig.sessions().is_empty(), "and no talk began");

    rig.channel.session("talk");
    until("the talk listens", || rig.channel.view().state == State::Listening).await;
    rig.channel.press_held();
    rig.channel.drop_held();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some("talk"), "the talk stands");
    rig.port.hear(&said(900));
    until("a phrase goes by its pause as before", || rig.script.phrases().len() == 1).await;
}

/// How many times `tone` was played.
fn sounded(rig: &Rig, tone: &tones::Sound) -> usize {
    rig.port.played().iter().filter(|(samples, rate)| *samples == tone.samples && *rate == tone.rate).count()
}

/// docs/plans/call-sounds.md (the owner, 26.12): a call has a start, an end and two marks of its own, and no marimba.
#[tokio::test(start_paused = true)]
async fn a_call_has_its_own_sounds() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(rig.port.played().is_empty(), "a tap or a hold is not known yet");
    rig.channel.release(120);
    until("the call's start sounds", || sounded(&rig, &tones::call_start(100)) == 1).await;
    rig.port.hear(&said(900));
    until_in(&rig, "it listens again by itself", || rig.channel.view().state == State::Window).await;
    assert_eq!(sounded(&rig, &tones::mark_heard(100)), 1, "the person has finished");
    assert_eq!(sounded(&rig, &tones::mark_yours(100)), 1, "the person may speak");
    rig.channel.press_held();
    rig.channel.release(80);
    until("the call's end sounds", || sounded(&rig, &tones::call_end(100)) == 1).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(sounded(&rig, &tones::call_start(100)), 1);
    assert_eq!(sounded(&rig, &tones::mark_yours(100)), 1, "the tap that ends the call makes no mark");
    assert_eq!(sounded(&rig, &tones::listen(100)) + sounded(&rig, &tones::heard(100)), 0, "no marimba in a call");
}

/// The key held keeps the marimba: «слушаю» once it is a hold, «услышала» when it is let go, and no call's sounds.
#[tokio::test(start_paused = true)]
async fn the_walkie_talkie_keeps_the_marimba() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&silence(300));
    tokio::time::sleep(Duration::from_millis(HOLD_MS - 50)).await;
    assert_eq!(sounded(&rig, &tones::listen(100)), 0, "not yet a hold");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(sounded(&rig, &tones::listen(100)), 1, "a hold");
    rig.port.hear(&said(1_200));
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    rig.channel.release(2_000);
    until("the phrase goes", || rig.script.phrases().len() == 1).await;
    until("quiet after the answer", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(sounded(&rig, &tones::heard(100)), 1);
    let call = [tones::call_start(100), tones::call_end(100), tones::mark_heard(100), tones::mark_yours(100)];
    assert!(call.iter().all(|tone| sounded(&rig, tone) == 0), "a phrase by itself is no call");
}

/// Who speaks at once with the key down is not spoken over by «слушаю», and every word of theirs goes.
#[tokio::test(start_paused = true)]
async fn a_person_who_speaks_at_once_gets_no_listening_sound() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(200), voice(900)].concat());
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    assert_eq!(sounded(&rig, &tones::listen(100)), 0);
    rig.channel.release(1_100);
    until("the phrase goes", || rig.script.phrases().len() == 1).await;
}

/// «Метки в звонке» off: the call's start and end stay, its turns are silent. The talk's sounds off: the marks stay.
#[tokio::test(start_paused = true)]
async fn the_marks_have_a_switch_of_their_own() {
    for (sounds, marks) in [(true, false), (false, true)] {
        let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
        rig.settings.set(&TALK_VOICE, &TalkVoice { sounds, marks, ..TalkVoice::default() }, None).unwrap();
        rig.channel.session("talk");
        until("the microphone opens", || rig.port.capturing().is_some()).await;
        rig.port.hear(&said(1_200));
        until_in(&rig, "it listens again by itself", || rig.channel.view().state == State::Window).await;
        rig.channel.stop();
        until("the call is over", || rig.channel.view().session.is_none()).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        let ends = [tones::call_start(100), tones::call_end(100)].map(|tone| sounded(&rig, &tone));
        let turns = [tones::mark_heard(100), tones::mark_yours(100)].map(|tone| sounded(&rig, &tone));
        assert_eq!((ends, turns), ([usize::from(sounds); 2], [usize::from(marks); 2]), "{sounds} {marks}");
    }
}

/// A setting changed while the key is down is not its release.
#[tokio::test(start_paused = true)]
async fn a_setting_changed_while_the_key_is_down_begins_nothing() {
    let rig = rig(Script::saying("Хорошо."), &["запиши мысль"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.channel.settings_changed();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(rig.channel.view().session, None);
    assert_eq!(rig.channel.view().state, State::Listening);
}

/// Handy's «push to talk»: every release ends the thought; a tap with nothing said closes the microphone.
#[tokio::test(start_paused = true)]
async fn push_to_talk_ends_at_every_release() {
    let rig = rig(Script::saying("Хорошо."), &[]);
    with_key(&rig, KeyActivation::PushToTalk, true);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&silence(300));
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.release(120);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(rig.channel.view().state, State::Quiet, "quiet at once");
    assert!(rig.script.phrases().is_empty());
}

/// Handy's «toggle»: letting the key go means nothing; the next press ends the thought.
#[tokio::test(start_paused = true)]
async fn toggle_ignores_the_release_and_ends_at_the_next_press() {
    let rig = rig(Script::saying("Хорошо."), &["запиши мысль"]);
    with_key(&rig, KeyActivation::Toggle, false);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1200), silence(3000)].concat());
    tokio::time::sleep(Duration::from_millis(200)).await;
    rig.channel.release(2_500);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(rig.script.phrases().is_empty(), "the release ends nothing");
    rig.channel.press_held();
    until_in(&rig, "the press ends it", || rig.script.phrases().len() == 1).await;
}

/// The default (the owner, 27.11): after a tap the thought ends when the person is done, as «Чутьё» judges it.
#[tokio::test(start_paused = true)]
async fn a_tap_ends_by_itself_when_the_person_is_done() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.channel.release(120);
    rig.port.hear(&said(900));
    until_in(&rig, "the phrase goes by itself", || rig.script.phrases().len() == 1).await;
}

/// The default: a tapped thought may be ended early by the next press, before its pause.
#[tokio::test(start_paused = true)]
async fn a_press_ends_a_tapped_thought_before_its_pause() {
    let rig = rig(Script::saying("Хорошо."), &["запиши мысль"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(1200)].concat());
    tokio::time::sleep(Duration::from_millis(200)).await;
    rig.channel.press();
    until_in(&rig, "the press sends it", || rig.script.phrases().len() == 1).await;
}

/// 27.11, the owner: macOS asks about the microphone, the hand leaves the key for «Разрешить» — the thought waits for
/// the sound, and once it comes the person just speaks.
#[tokio::test(start_paused = true)]
async fn a_key_let_go_before_any_sound_keeps_listening_for_it() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.channel.press_held();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.channel.release(1_500);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(rig.channel.view().state, State::Listening, "still listening: no sound came yet");
    rig.port.hear(&said(900));
    until_in(&rig, "the phrase goes once the sound came", || rig.script.phrases().len() == 1).await;
}

/// The sound came only after a wait (macOS's question answered): «слушаю» sounds again — now it hears.
#[tokio::test(start_paused = true)]
async fn the_first_sound_after_a_wait_brings_the_listening_tone_again() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    let listen = tones::listen(100).samples;
    let tones_played = |rig: &Rig| rig.port.played().iter().filter(|(samples, _)| *samples == listen).count();
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    assert_eq!(tones_played(&rig), 1, "«слушаю» at the press");
    tokio::time::sleep(Duration::from_secs(5)).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the phrase goes", || rig.script.phrases().len() == 1).await;
    assert_eq!(tones_played(&rig), 2, "«слушаю» again once the sound came");
}

/// 27.11, the trial of main: with macOS's question about the microphone open, no frames came and «Слушаю» stayed on.
#[tokio::test(start_paused = true)]
async fn a_microphone_that_gives_nothing_stops_the_listening() {
    let rig = rig(Script::saying("Хорошо."), &[]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    // Before its first sound the ear waits a minute (macOS's question is read, the hand goes to «Разрешить»).
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert_eq!(rig.channel.view().state, State::Listening, "half a minute without sound: still listening");
    tokio::time::sleep(Duration::from_secs(31)).await;
    assert_eq!(rig.channel.view().state, State::Quiet, "a minute without sound: it stops");
    assert!(rig.script.phrases().is_empty());
    assert_eq!(rig.channel.view().problem.as_deref(), Some("silent"), "the pill says why it stopped");
    rig.channel.press();
    until("it listens again", || rig.channel.view().state == State::Listening).await;
    assert_eq!(rig.channel.view().problem, None, "a new try forgets the old problem");
}

fn ready_notice() -> Outside {
    Outside::new(Unasked::Notice(Notice {
        notice: "work:w-1".into(),
        text: "Курс валют: готово. На стол или примерить?".into(),
        speaker: None,
        why: NoticeWhy::WorkQuestion,
        work: Some("w-1".into()),
        question: Some("ready".into()),
        urgency: Urgency::Now,
        to: None,
        until: None,
        expects: Expects::Free,
        waited: false,
    }))
}

#[tokio::test(start_paused = true)]
async fn the_computer_says_its_own_ready_and_listens_for_the_answer() {
    let rig = rig(Script::saying("На столе."), &["да"]);
    until("the channel listens to notices", || rig.channel.view().state == State::Quiet).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.script.notice(ready_notice());
    until("the line is said", || spoken(&rig).iter().any(|line| line.starts_with("Курс валют"))).await;
    until("the window opens for the answer", || rig.channel.view().state == State::Window).await;
    assert_eq!(rig.channel.view().why.as_deref(), Some("ready"));
    assert!(rig.script.news().iter().any(|news| matches!(
        &news.what,
        Told::Delivered { notice: Some(notice), outcome: Delivery::Said, .. } if notice == "work:w-1"
    )));
    rig.port.hear(&said(500));
    until("«да» reaches Thinking as the answer", || rig.script.phrases().len() == 1).await;
    let answer = rig.script.phrases().remove(0);
    assert_eq!((answer.context.answer_to.as_deref(), answer.context.after), (Some("ready"), Some(After::Notice)));
}

#[tokio::test(start_paused = true)]
async fn in_a_call_the_ready_is_a_notification_and_thinking_hears_it_was_shown() {
    let rig = rig(Script::saying("—"), &[]);
    rig.port.set_busy(true);
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.script.notice(ready_notice());
    until("a notification", || !rig.port.notified().is_empty()).await;
    assert!(spoken(&rig).is_empty(), "the call is not spoken over");
    assert!(rig
        .script
        .news()
        .iter()
        .any(|news| matches!(&news.what, Told::Delivered { outcome: Delivery::Shown, .. })));
}

/// docs/plans/voiced-results.md, rule 1: at night a result is a notification, but what the person asked for by voice and
/// waits for is said, and so is anything in a talk that stands: they are with it.
#[tokio::test(start_paused = true)]
async fn at_night_what_the_person_waits_for_is_said() {
    let night = |waited: bool, text: &str| {
        let mut notice = a_notice("work:w-1", NoticeWhy::WorkReady, text);
        if let Unasked::Notice(notice) = &mut notice.what {
            notice.waited = waited;
        }
        notice
    };
    let rig = rig(Script::saying("—"), &[]);
    let hours = QuietHours { from: MINUTE, to: MINUTE + 120 };
    rig.settings.set(&QUIET_HOURS, &hours, None).unwrap();
    until("the channel listens to notices", || rig.channel.view().state == State::Quiet).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.script.notice(night(false, "Отчёт готов."));
    until("a notification", || rig.port.notified().len() == 1).await;
    assert!(spoken(&rig).is_empty(), "nobody waits: silent at night");
    rig.script.notice(night(true, "Борщ варят полтора часа."));
    until("said at night", || spoken(&rig) == ["Борщ варят полтора часа."]).await;
    rig.channel.session(TALK);
    until("the talk stands", || rig.channel.view().session.is_some()).await;
    rig.script.notice(night(false, "Сводка готова."));
    until("said in the talk", || spoken(&rig).len() == 2).await;
    assert_eq!(rig.port.notified().len(), 1);
}

/// A phone that hangs up ends its talk for Thinking too, and a line not said to its end is told as not said, so that it
/// is not kept as said (docs/plans/voiced-results.md, rule 4).
#[tokio::test(start_paused = true)]
async fn a_channel_that_goes_ends_its_talk_and_tells_what_was_not_said() {
    let rig = rig(Script::saying("—"), &[]);
    rig.channel.session(TALK);
    until("the talk stands", || rig.channel.view().session.is_some()).await;
    // The line sounds for 10 s: the call ends inside it.
    *rig.port.speed.lock().unwrap() = 100.0;
    rig.script.notice(a_notice("work:w-1", NoticeWhy::WorkReady, "Борщ варят полтора часа."));
    until("the line begins", || rig.channel.view().state == State::Speaking).await;
    rig.script.notice(a_notice("work:w-2", NoticeWhy::WorkReady, "Отчёт готов."));
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.shutdown();
    until("the talk is over for Thinking", || {
        rig.script.news().iter().any(|news| matches!(&news.what, Told::Talk { on: false, .. }))
    })
    .await;
    let not_said = |id: &str| {
        rig.script.news().iter().any(|news| {
            matches!(&news.what, Told::Delivered { notice: Some(notice), outcome, .. }
                if notice == id && matches!(outcome, Delivery::Later | Delivery::Cut))
        })
    };
    until("both are told as not said", || not_said("work:w-1") && not_said("work:w-2")).await;
}

/// A work's news is for the ear only (docs/plans/continuous-talk-b9.md, step 5): in a call it is let go, never a
/// notification; said when the computer is free.
#[tokio::test(start_paused = true)]
async fn a_work_s_news_in_a_call_is_let_go_not_a_notification() {
    let news = |text: &str| {
        Outside::new(Unasked::Notice(Notice {
            notice: "news:computer".into(),
            text: text.into(),
            speaker: None,
            why: NoticeWhy::WorkStep,
            work: Some("w-1".into()),
            question: None,
            urgency: Urgency::Now,
            to: None,
            until: None,
            expects: Expects::Free,
            waited: false,
        }))
    };
    let rig = rig(Script::saying("—"), &[]);
    rig.port.set_busy(true);
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.script.notice(news("Сделано: составить список."));
    until("let go", || {
        rig.script.news().iter().any(|news| matches!(&news.what, Told::Delivered { outcome: Delivery::Dropped, .. }))
    })
    .await;
    assert!(rig.port.notified().is_empty(), "no notification");
    assert!(spoken(&rig).is_empty(), "the call is not spoken over");

    rig.port.set_busy(false);
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.script.notice(news("Учтено: купить хлеб."));
    until("said", || spoken(&rig).iter().any(|said| said.contains("купить хлеб"))).await;
}

#[tokio::test(start_paused = true)]
async fn speaking_over_the_answer_cuts_it() {
    let script = Script::answering(|phrase| {
        if phrase.context.over.is_some() {
            vec![Does::end(Outcome::Dropped)]
        } else {
            vec![
                Does::say("Солнечная система — это Солнце и всё, что вращается вокруг него."),
                Does::end(Outcome::Answered),
            ]
        }
    });
    let rig = rig(script, &["расскажи про солнечную систему", "хватит"]);
    let voice_settings = TalkVoice { echo: Some(EchoCheck { ok: true, at: 1 }), ..TalkVoice::default() };
    rig.settings.set(&TALK_VOICE, &voice_settings, None).unwrap();
    // The answer plays for 10 s.
    *rig.port.speed.lock().unwrap() = 100.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1200));
    until_in(&rig, "it speaks and listens over itself", || {
        rig.channel.view().state == State::Speaking && rig.port.capturing() == Some(true)
    })
    .await;
    rig.port.hear(&[silence(1_200), voice(800), silence(600)].concat());
    until("the phrase over the answer reaches Thinking", || rig.script.phrases().len() == 2).await;
    let over = rig.script.phrases().remove(1);
    assert_eq!(over.opened, Opened::Window);
    assert!(over.context.over.is_some(), "said over our speech");
    assert!(rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { why: StopWhy::Over, .. })));
    let cut = ("answer".to_string(), "cut".to_string(), Some("over".to_string()));
    assert_eq!(rig.lines().first(), Some(&cut), "the log says the person cut it");
    let _ = &rig.hear;
}

/// Fix 19 of docs/plans/continuous-talk-b9-fixes.md (recheck 100 of 21.12): lines go one after another — a work's
/// «Готово» that comes while its news is said waits for that line's end, never cuts it —, and each line's end is
/// written with what cut it (`talk.line`): the key here.
#[tokio::test(start_paused = true)]
async fn a_line_waits_for_the_one_said_and_each_end_is_written() {
    let notice = |notice: &str, why: NoticeWhy, text: &str| {
        Outside::new(Unasked::Notice(Notice {
            notice: notice.into(),
            text: text.into(),
            speaker: None,
            why,
            work: Some("w-1".into()),
            question: None,
            urgency: Urgency::Now,
            to: None,
            until: None,
            expects: Expects::Free,
            waited: false,
        }))
    };
    let rig = rig(Script::saying("—"), &[]);
    // Each line sounds for 2.5 s: within the mouth's wait for a line's end (its length and 3 s).
    *rig.port.speed.lock().unwrap() = 25.0;
    until("the channel listens to notices", || rig.channel.view().state == State::Quiet).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.script.notice(notice("news:computer", NoticeWhy::WorkStep, "Сделано: проверить цены."));
    until("the news is said", || spoken(&rig).len() == 1).await;
    rig.script.notice(notice("work:w-1", NoticeWhy::WorkReady, "Три дня в Порту: готово."));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(spoken(&rig).len(), 1, "«Готово» waits for the news' end");
    assert!(rig.lines().is_empty(), "the news still sounds");
    until("«Готово» is said after it", || spoken(&rig).len() == 2).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    rig.channel.press();
    until("its end is written", || rig.lines().len() == 2).await;
    assert_eq!(
        rig.lines(),
        [
            ("work_step".to_string(), "said".to_string(), None),
            ("work_ready".to_string(), "cut".to_string(), Some("key".to_string()))
        ]
    );
    let course = rig.course.lock().unwrap();
    let news = course.iter().find(|event| event.kind == crate::course::kinds::TALK_LINE).unwrap();
    assert_eq!((news.text.as_deref(), news.work.as_deref()), (Some("Сделано: проверить цены."), Some("w-1")));
}

/// The phone session's note of 18.12: «Что ты говорил?» over the answer was answered as «Что».
#[tokio::test(start_paused = true)]
async fn the_phrase_over_the_answer_is_heard_to_its_end() {
    let script = Script::answering(|phrase| {
        if phrase.context.over.is_some() {
            vec![Does::end(Outcome::Dropped)]
        } else {
            vec![
                Does::say("Солнечная система — это Солнце и всё, что вращается вокруг него."),
                Does::end(Outcome::Answered),
            ]
        }
    });
    let rig = rig(script, &["расскажи про солнечную систему", "а сколько", "там планет"]);
    let voice_settings = TalkVoice { echo: Some(EchoCheck { ok: true, at: 1 }), ..TalkVoice::default() };
    rig.settings.set(&TALK_VOICE, &voice_settings, None).unwrap();
    *rig.port.speed.lock().unwrap() = 100.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1200));
    until_in(&rig, "it speaks and listens over itself", || {
        rig.channel.view().state == State::Speaking && rig.port.capturing() == Some(true)
    })
    .await;
    // «А сколько» — cut off to be heard at half a second —, a short breath, «там планет», the pause that ends it.
    for frame in [silence(1_200), voice(800), silence(200), voice(700), silence(2_500)].concat().chunks(1_600) {
        rig.port.hear(frame);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    until("the phrase over the answer reaches Thinking", || rig.script.phrases().len() == 2).await;
    let over = rig.script.phrases().remove(1);
    assert_eq!(over.text, "а сколько там планет");
    assert!(over.context.over.is_some(), "said over our speech");
}

#[tokio::test(start_paused = true)]
async fn its_own_echo_does_not_cut_the_answer() {
    let rig = rig(Script::saying("Солнце — звезда."), &["что такое солнце", "солнце звезда"]);
    let voice_settings = TalkVoice { echo: Some(EchoCheck { ok: true, at: 1 }), ..TalkVoice::default() };
    rig.settings.set(&TALK_VOICE, &voice_settings, None).unwrap();
    *rig.port.speed.lock().unwrap() = 100.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "it speaks", || rig.channel.view().state == State::Speaking && rig.port.capturing() == Some(true))
        .await;
    rig.port.hear(&[silence(1_200), voice(800), silence(600)].concat());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { .. })), "the echo is ours");
    assert_eq!(rig.script.phrases().len(), 1);
    rig.hear.more("");
}

/// A voice, by this model, is any sound louder than a quarter: what an echo leaves is quieter.
struct LoudIsVoice;

impl VadEngine for LoudIsVoice {
    fn name(&self) -> &'static str {
        "loud"
    }

    fn window_samples(&self) -> usize {
        512
    }

    fn create_stream(&self) -> Box<dyn VadStream> {
        struct Stream;
        impl VadStream for Stream {
            fn probability(&mut self, window: &[f32]) -> anyhow::Result<f64> {
                Ok(if window.iter().any(|sample| sample.abs() > 0.25) { 0.9 } else { 0.1 })
            }
        }
        Box::new(Stream)
    }
}

/// Where the app cancels the echo itself (docs/plans/echo-canceller.md): what is left of our own speech is loud enough
/// for a pause by loudness, and the answer goes on until a voice is there. A computer with no model to tell one pauses
/// for nothing: the words stop it. Where the system cancels, loudness decides as before.
#[tokio::test(start_paused = true)]
async fn after_the_app_s_canceller_only_a_voice_pauses_the_answer() {
    let (software, system) = (Echo::Software, Echo::System);
    for (echo, model, level, pauses) in [
        (software, true, -26.0, false),
        (software, true, -6.0, true),
        (software, false, -6.0, false),
        (system, true, -26.0, true),
    ] {
        // What is said over it is heard slowly: the pause is still there when it is looked at.
        let rig = rig(Script::saying("Солнце — звезда."), &["что такое солнце", "<slowly>а луна"]);
        rig.port.set_echo(echo);
        if model {
            rig.hear.tells_voices_by(LoudIsVoice);
        }
        *rig.port.speed.lock().unwrap() = 100.0;
        rig.channel.press();
        until("the microphone opens", || rig.port.capturing().is_some()).await;
        rig.port.hear(&said(900));
        until_in(&rig, "it speaks", || {
            rig.channel.view().state == State::Speaking && rig.port.capturing() == Some(true)
        })
        .await;
        rig.say_in_time([silence(1_200), test_audio::voice(900.0, level)].concat()).await;
        assert_eq!(rig.port.paused(), pauses, "{echo:?}, a model {model}, {level} dB");
    }
}

/// An answer sounding and listened over where the app cancels the echo; `heard` is what is recognized after the
/// question. Nobody's voice is told from another's here, only a voice from no voice (`model`).
async fn over_the_app_s_canceller(heard: &[&str], model: bool) -> Rig {
    let heard: Vec<&str> = ["что такое солнце"].iter().chain(heard).copied().collect();
    let rig = rig(Script::saying("Солнце — звезда."), &heard);
    rig.port.set_echo(Echo::Software);
    if model {
        rig.hear.tells_voices_by(LoudIsVoice);
    }
    *rig.port.speed.lock().unwrap() = 100.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "it speaks", || rig.channel.view().state == State::Speaking && rig.port.capturing() == Some(true))
        .await;
    rig
}

/// What the app's canceller leaves of our own speech is heard as a word now and then: with no voice in it that stops
/// nothing and is written nowhere. A stop does stop, as one said quietly under a loud answer has as little left of it.
/// With no model to tell a voice the words decide alone.
#[tokio::test(start_paused = true)]
async fn after_the_app_s_canceller_a_scrap_with_no_voice_stops_the_answer_only_as_a_stop() {
    let (scrap, loud) = (-26.0, -6.0);
    for (model, level, heard, stops) in [
        (true, scrap, "привет", false),
        (true, scrap, "а луна", false),
        (true, scrap, "хватит", true),
        (true, loud, "а луна", true),
        (false, scrap, "а луна", true),
    ] {
        let rig = over_the_app_s_canceller(&[heard], model).await;
        rig.say_in_time([silence(1_200), test_audio::voice(600.0, level), silence(900)].concat()).await;
        let stopped = rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { .. }));
        assert_eq!(stopped, stops, "«{heard}», a model {model}, {level} dB");
        assert_eq!(overs(&rig).is_empty(), !stops, "«{heard}», a model {model}, {level} dB");
    }
}

/// While a scrap is still looked at, the person speaks: their phrase is whole, and the answer does not stay paused.
#[tokio::test(start_paused = true)]
async fn a_scrap_loses_nothing_of_what_the_person_says_after_it() {
    let rig = over_the_app_s_canceller(&["<slowly>привет", "а сколько", "там планет"], true).await;
    let (scrap, person) = (test_audio::voice(300.0, -26.0), |ms| test_audio::voice(ms, -6.0));
    rig.say_in_time(
        [silence(1_200), scrap, silence(500), person(800.0), silence(200), person(700.0), silence(2_500)].concat(),
    )
    .await;
    until("the phrase over the answer reaches Thinking", || rig.script.phrases().len() == 2).await;
    assert_eq!(rig.script.phrases().remove(1).text, "а сколько там планет");
}

/// The app's canceller is told what the person chose, else what this system has it do; the words over the answer are
/// written with who took the echo out.
#[tokio::test(start_paused = true)]
async fn the_app_s_canceller_follows_the_switch_and_is_written_with_the_words_over_the_answer() {
    assert!(Canceller::Working.on(None) && !Canceller::Working.on(Some(false)));
    assert!(!Canceller::Trial.on(None) && Canceller::Trial.on(Some(true)));

    let rig = answering_at_length(&["хватит"]).await;
    rig.port.set_echo(Echo::Software);
    rig.say_in_time([silence(1_200), voice(800), silence(600)].concat()).await;
    until("the words are written", || !overs(&rig).is_empty()).await;
    let course = rig.course.lock().unwrap();
    let over = course.iter().find(|event| event.kind == crate::course::kinds::TALK_OVER).unwrap();
    let data = over.data.as_ref().unwrap();
    assert_eq!((&data["canceller"], &data["taken"]), (&json!("software"), &json!(20)));
}

/// A listener's nod over the answer — «ага, понятно» — lets it go on, said to its end (the owner's check 69 of 19.12).
#[tokio::test(start_paused = true)]
async fn a_listener_s_nod_over_the_answer_lets_it_go_on() {
    let rig = rig(Script::saying("Солнце — звезда."), &["что такое солнце", "ага понятно"]);
    let voice_settings = TalkVoice { echo: Some(EchoCheck { ok: true, at: 1 }), ..TalkVoice::default() };
    rig.settings.set(&TALK_VOICE, &voice_settings, None).unwrap();
    *rig.port.speed.lock().unwrap() = 100.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "it speaks", || rig.channel.view().state == State::Speaking && rig.port.capturing() == Some(true))
        .await;
    rig.port.hear(&[silence(1_200), voice(800), silence(600)].concat());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { .. })), "a nod stops nothing");
    assert_eq!(rig.script.phrases().len(), 1, "and goes nowhere");
    rig.hear.more("");
}

/// The echo check (К7) as the panel asks for it: the computer says its phrase, the microphone gives `sound` meanwhile.
async fn echo_check(rig: &Rig, sound: Vec<i16>) -> Result<Checked, String> {
    let channel = rig.channel.clone();
    let checking = tokio::spawn(async move { channel.check().await });
    until_in(rig, "the check listens while it speaks", || rig.port.capturing() == Some(true)).await;
    rig.port.hear(&sound);
    checking.await.unwrap()
}

#[tokio::test(start_paused = true)]
async fn the_echo_check_passes_when_nothing_of_the_computer_is_heard() {
    // 27.11: a microphone that cancels the echo fully gives «Слух» nothing to hear — that failed the check.
    let rig = rig(Script::saying("—"), &[""]);
    // The check's phrase plays for 2 s.
    *rig.port.speed.lock().unwrap() = 20.0;
    let checked = echo_check(&rig, silence(1_500)).await.expect("checked");
    assert!(checked.ok, "nothing heard is the echo cancelled");
    assert!(rig.settings.get(&TALK_VOICE, None).unwrap().echo.is_some_and(|echo| echo.ok));
}

#[tokio::test(start_paused = true)]
async fn the_echo_check_fails_when_the_computer_hears_its_own_phrase() {
    let rig = rig(Script::saying("—"), &["проверяю слышу ли я себя раз два три"]);
    *rig.port.speed.lock().unwrap() = 20.0;
    let checked = echo_check(&rig, voice(1_500)).await.expect("checked");
    assert!(!checked.ok, "its own words came back");
    assert!(rig.settings.get(&TALK_VOICE, None).unwrap().echo.is_some_and(|echo| !echo.ok));
}

#[tokio::test(start_paused = true)]
async fn an_echo_check_the_microphone_gave_no_sound_to_is_no_check() {
    let rig = rig(Script::saying("—"), &[""]);
    let checked = rig.channel.check().await;
    assert!(checked.is_err(), "no sound is no check: {checked:?}");
    assert!(rig.settings.get(&TALK_VOICE, None).unwrap_or_default().echo.is_none(), "nothing kept");
}

#[test]
fn what_the_computer_says_never_holds_a_station_s_word() {
    let others = vec!["Алиса".to_string()];
    assert_eq!(speakable("Скажите «Алиса, стоп».", &others), "Скажите «колонка, стоп».");
    assert_eq!(speakable("Готово.", &others), "Готово.");
}

#[test]
fn the_word_is_cut_off_the_thought_it_woke() {
    let woken = Woken {
        word: "Компьютер".into(),
        heard: vec!["компутер".into()],
        agent: None,
        before: Vec::new(),
        at_ms: None,
        check: None,
    };
    assert_eq!(strip_word("Компьютер, который час", Some(&woken)), "который час");
    assert_eq!(strip_word("компутер включи свет", Some(&woken)), "включи свет");
    assert_eq!(strip_word("который час", Some(&woken)), "который час");
}

// ── the trip (owner 27.11: the orbit follows any ear, not only a station) ────────────────────────────────────────

/// The phases of a trip's steps, in their order.
fn phases(trip: &RequestView) -> Vec<RequestPhase> {
    trip.steps.iter().map(|step| step.phase).collect()
}

#[tokio::test(start_paused = true)]
async fn a_question_on_the_computer_s_ear_is_one_trip_from_the_press_to_the_last_word() {
    let rig = rig(Script::saying("Солнце — звезда."), &["что такое солнце"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    let going = rig.trips.all();
    assert_eq!(going.len(), 1, "the press begins the trip");
    assert_eq!(going[0].phase, Some(RequestPhase::Listen));
    rig.port.hear(&said(900));
    until_in(&rig, "the answer is said and the trip ends", || {
        rig.trips.all().first().is_some_and(|trip| trip.status != RequestStatus::Active)
    })
    .await;
    let trip = rig.trips.all().remove(0);
    assert_eq!((trip.device.as_str(), trip.kind), (DEVICE, RequestKind::Voice));
    assert_eq!(trip.status, RequestStatus::Answered);
    assert_eq!(trip.text.as_deref(), Some("что такое солнце"));
    assert_eq!(trip.answer.as_deref(), Some("Солнце — звезда."));
    assert_eq!(phases(&trip), vec![RequestPhase::Listen, RequestPhase::Recognize, RequestPhase::Speak]);
    assert_eq!(*rig.trips.offered.lock().unwrap(), vec![trip.id.clone()], "Thinking here goes on in it");
}

#[tokio::test(start_paused = true)]
async fn a_press_nobody_speaks_after_ends_its_trip_silent_and_an_unanswered_window_makes_none() {
    let rig = rig(Script::saying("Сколько?"), &[]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&silence(9_000));
    until_in(&rig, "the trip ends", || {
        rig.trips.all().first().is_some_and(|trip| trip.status != RequestStatus::Active)
    })
    .await;
    assert_eq!(rig.trips.all()[0].status, RequestStatus::Silent);
    assert!(rig.trips.offered.lock().unwrap().is_empty(), "nothing went to Thinking");
}

#[tokio::test(start_paused = true)]
async fn thinking_on_another_gateway_is_named_by_the_ear_s_trip() {
    // The hub of a Турбо thinks in a request of its own: the ear keeps the trip and names that one.
    let script = Script::answering(|_| {
        vec![
            Does::Event(What::Begun { request: "hub-7".into(), by: "cloud".into() }),
            Does::say("Сейчас восемь."),
            Does::end(Outcome::Answered),
        ]
    });
    let rig = rig(script, &["который час"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the trip ends", || {
        rig.trips.all().first().is_some_and(|trip| trip.status != RequestStatus::Active)
    })
    .await;
    let trip = rig.trips.all().remove(0);
    assert_eq!(trip.thought_in.as_deref(), Some("hub-7"));
    assert_eq!(
        phases(&trip),
        vec![RequestPhase::Listen, RequestPhase::Recognize, RequestPhase::Think, RequestPhase::Speak]
    );
    let think = trip.steps.iter().find(|step| step.phase == RequestPhase::Think).unwrap();
    assert_eq!(think.by, Some(journal::Place::Cloud));
    assert_eq!(trip.status, RequestStatus::Answered);
}

/// The computer's own player, as the program hands it in (`Deps::player`): quieter while the computer listens and
/// speaks, its keys among the computer's hands while it holds something, and a hand Thinking sends is done there.
#[tokio::test(start_paused = true)]
async fn the_computer_s_player_goes_quieter_in_a_talk_and_takes_the_hands_sent_to_it() {
    let (script, pause) = pauses_the_player();
    let rig = rig(script, &["поставь на паузу"]);
    rig.player.holds.store(true, std::sync::atomic::Ordering::Relaxed);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    assert_eq!(rig.player.ducked.lock().unwrap().last(), Some(&true), "quieter while it listens");
    rig.port.hear(&said(900));
    until("the answer is said", || spoken(&rig) == ["Поставила на паузу."]).await;
    until("the channel is quiet again", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(rig.player.ducked.lock().unwrap().last(), Some(&false), "and back after");
    assert_eq!(rig.script.phrases()[0].hands, ["timers", "playback", "volume"]);
    assert_eq!(*rig.player.hands.lock().unwrap(), [pause]);
    let done = Told::HandsDone { call: "h-1".into(), ok: true, note: None, error: None };
    assert!(rig.script.news().iter().any(|news| news.what == done), "Thinking hears it is done");
}

/// A timer the gateway keeps on this computer, as the skill's scheduler shows it to the channel.
fn timer(ringing: bool) -> TimerView {
    TimerView {
        id: "t-1".into(),
        name: None,
        seconds: 180,
        left: if ringing { 0 } else { 120 },
        paused: false,
        ends_at: 1_000_000,
        source: "computer",
        ringing,
    }
}

/// Stage 6 of docs/plans/agent-first-decisions.md: the pill is shown the timers; one that came due rings through the
/// app's own sound — its ring, then its line in the computer's voice, then the ring again — until it stops.
#[tokio::test(start_paused = true)]
async fn a_timer_that_came_due_rings_says_its_line_and_rings_again_until_it_stops() {
    let rig = rig(Script::saying("—"), &[]);
    let length = tones::ring(100).samples.len();
    let rings = |rig: &Rig| rig.port.played().iter().filter(|(samples, _)| samples.len() == length).count();
    rig.channel.timers(DEVICE, vec![timer(false)]);
    until("the pill counts it down", || rig.channel.view().timers == [timer(false)]).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(rings(&rig), 0, "a timer going rings nothing");

    rig.channel.timers(DEVICE, vec![timer(true)]);
    rig.channel.rang(DEVICE, &timer(true), "Таймер на 3 минуты: время вышло.");
    until_in(&rig, "its line is said after a ring", || spoken(&rig) == ["Таймер на 3 минуты: время вышло."]).await;
    assert!(rings(&rig) >= 1, "the ring first");
    assert!(rig.channel.view().timers[0].ringing, "the pill shows it ringing");
    let loud = rig.port.played().into_iter().find(|(samples, _)| samples.len() == length).unwrap().0;
    let peak = |samples: &[i16]| samples.iter().map(|sample| sample.unsigned_abs()).max().unwrap_or(0);
    assert!(peak(&loud) >= peak(&tones::ring(RING_LEAST).samples), "never quieter than half");
    let before = rings(&rig);
    until_in(&rig, "it rings again", || rings(&rig) >= before + 2).await;
    assert_eq!(spoken(&rig).len(), 1, "its line is said once");

    // Stopped (by voice, the pill or «Сейчас»): the skill shows it no more and the ring ends.
    rig.channel.timers(DEVICE, Vec::new());
    until("the pill shows no timer", || rig.channel.view().timers.is_empty()).await;
    let stopped = rings(&rig);
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert_eq!(rings(&rig), stopped, "no ring after its stop");
    assert_eq!(rig.channel.view().state, State::Quiet);
}

/// In a call the ring still sounds, and its line is a notification: the call is not spoken over.
#[tokio::test(start_paused = true)]
async fn in_a_call_a_timer_s_line_is_a_notification() {
    let rig = rig(Script::saying("—"), &[]);
    rig.port.set_busy(true);
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.channel.timers(DEVICE, vec![timer(true)]);
    rig.channel.rang(DEVICE, &timer(true), "Таймер «чай»: время вышло.");
    until("a notification", || !rig.port.notified().is_empty()).await;
    assert_eq!(rig.port.notified()[0].1, "Таймер «чай»: время вышло.");
    assert!(spoken(&rig).is_empty(), "the call is not spoken over");
    let length = tones::ring(100).samples.len();
    assert!(rig.port.played().iter().any(|(samples, _)| samples.len() == length), "the ring sounds");
}

/// «Управлять голосом» (docs/plans/touch-voice.md): a part's session sends each phrase to the part and listens again
/// after each answer by itself; «хватит» said in it goes to the part, and then the session is over.
#[tokio::test(start_paused = true)]
async fn a_session_sends_each_phrase_to_its_part_and_listens_again_until_enough() {
    let rig = rig(Script::saying("Делаю."), &["открой заметки", "создай заметку", "хватит"]);
    rig.channel.session("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some("touch"));
    rig.port.hear(&said(900));
    until("the first phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    until_in(&rig, "it listens again by itself", || rig.channel.view().state == State::Window).await;
    assert_eq!(rig.channel.view().why.as_deref(), Some("session"));
    rig.port.hear(&said(900));
    until("the second phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    until_in(&rig, "it listens again", || rig.channel.view().state == State::Window).await;
    rig.port.hear(&said(600));
    until("«хватит» reaches the part", || rig.script.phrases().len() == 3).await;
    until_in(&rig, "the session is over", || {
        let view = rig.channel.view();
        view.session.is_none() && view.state == State::Quiet
    })
    .await;
    let phrases = rig.script.phrases();
    assert!(phrases.iter().all(|phrase| phrase.to.part.as_deref() == Some("touch")), "every phrase is the part's");
    assert_eq!((phrases[0].opened, phrases[1].opened), (Opened::Button, Opened::Window));
    assert_eq!(rig.port.capturing(), None, "the microphone is closed");
    assert_eq!(rig.trips.all().len(), 3, "a trip for each phrase said, none for the quiet listening");
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "button".to_string()), ("ended".to_string(), "closing".to_string())],
        "the log says why it ended"
    );
}

/// A minute without a word ends the session: the microphone closes and nothing went to Thinking.
#[tokio::test(start_paused = true)]
async fn a_session_ends_after_a_minute_of_quiet() {
    let rig = rig(Script::saying("Делаю."), &[]);
    rig.channel.session("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    for _ in 0..70 {
        if rig.channel.view().session.is_none() {
            break;
        }
        rig.port.hear(&silence(1_000));
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    until_in(&rig, "the session is over", || rig.channel.view().session.is_none()).await;
    until("quiet", || rig.channel.view().state == State::Quiet).await;
    assert!(rig.script.phrases().is_empty());
    assert_eq!(rig.channel.view().problem, None, "the quiet is no problem");
    let tones = rig.port.played().len();
    assert_eq!(tones, 1, "one «слушаю» at the start, the listening on after a silence makes no sound");
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "button".to_string()), ("ended".to_string(), "quiet".to_string())]
    );
}

/// «Отвечать голосом» off in a session (А5): the answer stands on the island with its soft sound, and the window that
/// opens after it makes no «слушаю» — not two sounds in a row (17.12, the owner's check 51).
#[tokio::test(start_paused = true)]
async fn a_shown_answer_opens_the_window_after_it_without_a_second_sound() {
    let rig = rig(Script::saying("Хорошо."), &["открой заметки"]);
    let voice_settings = TalkVoice { aloud: false, ..TalkVoice::default() };
    rig.settings.set(&TALK_VOICE, &voice_settings, None).unwrap();
    let (listen, shown) = (tones::listen(100).samples, tones::shown(100).samples);
    let count = |rig: &Rig, tone: &Vec<i16>| rig.port.played().iter().filter(|(samples, _)| samples == tone).count();
    rig.channel.session("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    until_in(&rig, "it listens again under the answer", || {
        let view = rig.channel.view();
        view.state == State::Window && view.shown.is_some()
    })
    .await;
    assert_eq!(count(&rig, &shown), 1, "the answer's soft sound");
    assert_eq!(count(&rig, &listen), 1, "«слушаю» only at the session's start");
}

/// An answer that reads somebody's message aloud: words that are only said (core/private.rs).
fn reads_a_message() -> Script {
    Script::answering(|_| {
        vec![
            Does::Event(What::Private { instead: "Личное.".into(), home: true, shown: false }),
            Does::say("Анна: пароль семь."),
            Does::say("Больше ничего."),
            Does::end(Outcome::Answered),
        ]
    })
}

/// Words only said: the voice of that answer says them, and the pill, the journal of requests and the event log have
/// their line, whatever cut them.
#[tokio::test(start_paused = true)]
async fn private_words_are_said_and_everything_written_has_their_line() {
    let rig = rig(reads_a_message(), &["прочитай сообщения"]);
    // Each phrase sounds for 2.5 s: there is time to look at the pill and to cut the second.
    *rig.port.speed.lock().unwrap() = 25.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the pill has the line", || rig.channel.view().saying.as_deref() == Some("Личное.")).await;
    until_in(&rig, "the first ends, the second sounds", || rig.lines().len() == 1).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    rig.channel.press();
    until_in(&rig, "it is cut", || rig.lines().len() == 2).await;

    let by_home = |text: &str| (text.to_string(), true);
    assert_eq!(*rig.speak.1.lock().unwrap(), [by_home("Анна: пароль семь."), by_home("Больше ничего.")]);
    assert!(spoken(&rig).is_empty(), "the usual voice, a cloud's perhaps, was given none of them");
    let written: Vec<Option<String>> = {
        let course = rig.course.lock().unwrap();
        let lines = course.iter().filter(|event| event.kind == crate::course::kinds::TALK_LINE);
        lines.map(|event| event.text.clone()).collect()
    };
    assert_eq!(written, [Some("Личное.".to_string()), Some("Личное.".to_string())]);
    let trips = format!("{:?}", rig.trips.all());
    assert!(trips.contains("Личное.") && !trips.contains("пароль") && !trips.contains("ничего"), "{trips}");
}

/// With «Отвечать голосом» off an answer is shown on the island: private words are not, a line tells they are to be
/// heard.
#[tokio::test(start_paused = true)]
async fn private_words_are_never_shown_in_place_of_being_said() {
    let rig = rig(reads_a_message(), &["прочитай сообщения"]);
    rig.settings.set(&TALK_VOICE, &TalkVoice { aloud: false, ..TalkVoice::default() }, None).unwrap();
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the island says why", || rig.channel.view().shown.is_some()).await;
    assert_eq!(rig.channel.view().shown, Some(crate::tr!(services::private_not_aloud)));
    until_in(&rig, "the trip ends", || rig.trips.all().iter().all(|trip| trip.ms.is_some())).await;
    assert!(spoken(&rig).is_empty() && rig.speak.1.lock().unwrap().is_empty());
    let trips = format!("{:?}", rig.trips.all());
    assert!(!trips.contains("пароль") && !trips.contains("ничего"), "{trips}");
}

/// ScreenWave's key tapped (docs/plans/screenwave-look.md, decision 7): its mode, every phrase a command to the part,
/// until the key again ends it.
#[tokio::test(start_paused = true)]
async fn a_tap_of_the_parts_key_begins_its_session_and_the_key_again_ends_it() {
    let rig = rig(Script::saying("Делаю."), &["открой заметки", "создай заметку"]);
    rig.channel.press_held_for("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.channel.release(120);
    until("the session stands", || rig.channel.view().session.as_deref() == Some("touch")).await;
    rig.port.hear(&said(900));
    until("the first phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    until_in(&rig, "it listens again by itself", || rig.channel.view().state == State::Window).await;
    rig.port.hear(&said(900));
    until("the second phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    until_in(&rig, "it listens again", || rig.channel.view().state == State::Window).await;
    rig.channel.press_held_for("touch");
    rig.channel.release(80);
    until_in(&rig, "the session is over", || {
        let view = rig.channel.view();
        view.session.is_none() && view.state == State::Quiet
    })
    .await;
    let phrases = rig.script.phrases();
    assert!(phrases.iter().all(|phrase| phrase.to.part.as_deref() == Some("touch")), "every phrase is the part's");
    // The first one too is the session's: the tap opened a mode (the owner's choice А2 of 21.12).
    assert!(phrases.iter().all(|phrase| phrase.context.session), "every phrase is said in the session");
    assert_eq!(rig.sessions(), [("began".to_string(), "button".to_string()), ("ended".to_string(), "key".to_string())]);
}

/// ScreenWave's key held while speaking: one command to the part, and no session after it.
#[tokio::test(start_paused = true)]
async fn the_parts_key_held_says_one_command_and_begins_no_session() {
    let rig = rig(Script::saying("Делаю."), &["открой заметки"]);
    rig.channel.press_held_for("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    rig.channel.release(1_500);
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].to.part.as_deref(), Some("touch"));
    assert_eq!(rig.channel.view().part.as_deref(), Some("touch"), "the view says whom it is said to");
    assert!(!rig.script.phrases()[0].context.session, "a hold is not said in a session");
    assert_eq!(rig.channel.view().session, None, "a hold is one command");
    assert!(rig.sessions().is_empty());
}

/// The usual key in a session: the talk as usual from now on, and its phrase goes home.
#[tokio::test(start_paused = true)]
async fn the_usual_key_ends_the_session_and_its_phrase_goes_home() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.channel.session("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.channel.press();
    until("the session is over", || rig.channel.view().session.is_none()).await;
    until("it listens", || rig.channel.view().state == State::Listening).await;
    rig.port.hear(&said(900));
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].to.part, None);
    assert_eq!(rig.sessions(), [("began".to_string(), "button".to_string()), ("ended".to_string(), "key".to_string())]);
}

/// A notice while the session listens and nobody speaks: it is said, and the session listens again after it. The
/// answer to its question goes home, not to the part.
#[tokio::test(start_paused = true)]
async fn a_notice_is_said_in_a_session_and_its_answer_goes_home() {
    let rig = rig(Script::saying("На столе."), &["да"]);
    rig.channel.session("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.script.notice(ready_notice());
    until("the line is said", || spoken(&rig).iter().any(|line| line.starts_with("Курс валют"))).await;
    until("the window opens for the answer", || rig.channel.view().state == State::Window).await;
    assert_eq!(rig.channel.view().why.as_deref(), Some("ready"));
    rig.port.hear(&said(500));
    until("«да» reaches Thinking", || rig.script.phrases().len() == 1).await;
    let answer = rig.script.phrases().remove(0);
    assert_eq!((answer.context.answer_to.as_deref(), answer.to.part), (Some("ready"), None));
    until_in(&rig, "the session listens again", || rig.channel.view().why.as_deref() == Some("session")).await;
    rig.channel.end_session();
    until("quiet", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(rig.channel.view().session, None);
    assert_eq!(rig.port.capturing(), None, "«Хватит» closes the microphone nobody spoke into");
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "button".to_string()), ("ended".to_string(), "button".to_string())]
    );
}

/// A screen work's turn: it began a work, says its line and ends; every other phrase is answered «Хорошо.».
fn a_work_begins(phrase: &Phrase) -> Vec<Does> {
    let mut steps = Vec::new();
    if phrase.text == "создай заметку" {
        steps.push(Does::Event(What::Work {
            work: "w-1".into(),
            title: Some("создать заметку".into()),
            state: Some("working".into()),
        }));
        steps.push(Does::Pause(Duration::from_millis(300)));
        steps.push(Does::say("Начато: создать заметку."));
    } else {
        steps.push(Does::say("Хорошо."));
    }
    steps.push(Does::end(Outcome::Answered));
    steps
}

/// «Спасибо» or a noise like it over the screen's question does not close its session: the question is asked again and
/// the answer is heard (finding 42 of docs/plans/continuous-talk-b9-fixes.md). Once answered, the closing words end it.
#[tokio::test(start_paused = true)]
async fn thanks_over_the_part_s_question_leaves_its_session_open() {
    let rig = rig(Script::saying("Хорошо."), &["спасибо", "да", "спасибо"]);
    rig.channel.session("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    let Unasked::Notice(notice) = ready_notice().what else { unreachable!() };
    let asked = Notice { notice: "ask:w-1".into(), question: None, ..notice };
    rig.script.notice(Outside::new(Unasked::Notice(asked)));
    until("the question is said", || spoken(&rig).iter().any(|line| line.starts_with("Курс валют"))).await;
    for at in 1..=3 {
        if at == 3 {
            // «Да» answered it: the hub takes the question back.
            rig.script.notice(Outside::new(Unasked::Withdraw { notice: "ask:w-1".into() }));
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        until_in(&rig, "the session listens", || rig.channel.view().why.as_deref() == Some("session")).await;
        rig.port.hear(&said(700));
        until_in(&rig, "the phrase reaches the part", || rig.script.phrases().len() == at).await;
        until_in(&rig, "it is answered", || spoken(&rig).iter().filter(|line| *line == "Хорошо.").count() == at).await;
    }
    until_in(&rig, "the thanks after the answer end the session", || rig.channel.view().session.is_none()).await;
}

/// A work's line stopped by the person's button is over (finding 43): it is told as stopped, not as cut.
#[tokio::test(start_paused = true)]
async fn a_notice_stopped_by_hand_is_told_as_stopped() {
    let rig = rig(Script::saying("Хорошо."), &[]);
    *rig.port.speed.lock().unwrap() = 100.0;
    until("the channel listens to notices", || rig.channel.view().state == State::Quiet).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.script.notice(ready_notice());
    until("the line sounds", || rig.channel.view().state == State::Speaking).await;
    rig.channel.hush();
    until("it is told", || {
        rig.script.news().iter().any(|news| matches!(&news.what, Told::Delivered { outcome: Delivery::Stopped, .. }))
    })
    .await;
    assert!(!rig.script.news().iter().any(|news| matches!(&news.what, Told::Delivered { outcome: Delivery::Cut, .. })));
}

/// A command said to the screen by voice listens on (docs/plans/continuous-talk.md, А2): the part's session begins
/// while the command's own turn goes on, the turn is not stopped, and the session listens once its line is said.
#[tokio::test(start_paused = true)]
async fn a_command_said_to_the_part_listens_on_without_stopping_its_turn() {
    let rig = rig(Script::answering(a_work_begins), &["создай заметку"]);
    rig.channel.press();
    until("it listens", || rig.channel.view().state == State::Listening).await;
    rig.port.hear(&said(900));
    until("the command reaches Thinking", || rig.script.phrases().len() == 1).await;
    // The part asks it while it answers the command (`TouchSocket::listen_on`).
    rig.channel.listen_on("touch");
    until_in(&rig, "the session listens after the line", || rig.channel.view().why.as_deref() == Some("session")).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some("touch"));
    assert_eq!(spoken(&rig), ["Начато: создать заметку."], "the line is said to its end");
    assert!(!rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { .. })), "the turn is not stopped");
    // Said again in the session that stands, it begins nothing new.
    rig.channel.listen_on("touch");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(rig.sessions(), [("began".to_string(), "command".to_string())]);
    rig.channel.end_session();
    until("quiet", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "command".to_string()), ("ended".to_string(), "button".to_string())]
    );
}

/// Layer 5 of docs/plans/continuous-talk-b9-fixes.md (the owner's check 97 of 20.12: a screen command said in
/// «Разговор» ended the talk as by a key, and «Учтено» was never said): a command said in a talk begins its part's
/// session inside the talk — Thinking hears no end of the talk, which ends with the session by the same why. The
/// part's own button, pressed in a talk, ends the talk by the key.
#[tokio::test(start_paused = true)]
async fn a_command_said_in_a_talk_runs_its_session_inside_the_talk() {
    let rig = rig(Script::answering(a_work_begins), &["создай заметку"]);
    let talks = |rig: &Rig| -> Vec<bool> {
        rig.script
            .news()
            .iter()
            .filter_map(|news| match &news.what {
                Told::Talk { device, on } if device == "computer" => Some(*on),
                _ => None,
            })
            .collect()
    };
    let sessions = |rig: &Rig| -> Vec<String> {
        let course = rig.course.lock().unwrap();
        course
            .iter()
            .filter(|event| event.kind == crate::course::kinds::TALK_SESSION)
            .map(|event| {
                let field = |name: &str| event.field(name).unwrap_or_default().to_string();
                format!("{} {} {}", field("part"), field("phase"), field("why"))
            })
            .collect()
    };
    rig.channel.session(TALK);
    until("the talk stands", || talks(&rig) == [true]).await;
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("the command reaches Thinking", || rig.script.phrases().len() == 1).await;
    rig.channel.listen_on("touch");
    until_in(&rig, "the session listens after the line", || rig.channel.view().why.as_deref() == Some("session")).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some("touch"));
    assert_eq!(talks(&rig), [true], "the talk stands on");
    rig.channel.end_session();
    until("quiet", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(talks(&rig), [true, false], "the talk ends with the session");
    assert_eq!(sessions(&rig), ["talk began button", "touch began command", "touch ended button", "talk ended button"]);
    // The part's own button in a talk: the talk ends by the key.
    rig.channel.session(TALK);
    until("the talk stands again", || talks(&rig) == [true, false, true]).await;
    rig.channel.session("touch");
    until("the talk is over", || talks(&rig) == [true, false, true, false]).await;
    assert_eq!(sessions(&rig)[4..], ["talk began button", "talk ended key", "touch began button"]);
    // The talk's button pressed while a command's session runs inside a talk: both end by the key, and the talk
    // begins anew.
    rig.channel.session(TALK);
    until("a talk again", || talks(&rig) == [true, false, true, false, true]).await;
    rig.channel.listen_on("touch");
    until("the command's session", || rig.channel.view().session.as_deref() == Some("touch")).await;
    rig.channel.session(TALK);
    until("the talk anew", || talks(&rig) == [true, false, true, false, true, false, true]).await;
    assert_eq!(
        sessions(&rig)[7..],
        [
            "touch ended key",
            "talk began button",
            "touch began command",
            "touch ended key",
            "talk ended key",
            "talk began button"
        ]
    );
}

/// While a work of the session acts, «спасибо» goes into it and the session listens on (docs/plans/continuous-talk.md,
/// А3: the window's closing words are not a stop). «Стоп» holds the work, and the session listens on for «продолжай» or
/// «отмени» (docs/plans/continuous-talk-b9.md, rule 2); «отмени» ends it once the part answered.
#[tokio::test(start_paused = true)]
async fn while_its_work_acts_a_stop_holds_it_and_the_session_listens_on() {
    let rig = rig(Script::answering(a_work_begins), &["создай заметку", "спасибо", "стоп", "отмени"]);
    rig.channel.session("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("the command reaches Thinking", || rig.script.phrases().len() == 1).await;
    until_in(&rig, "it listens again", || rig.channel.view().why.as_deref() == Some("session")).await;
    rig.port.hear(&said(600));
    until("«спасибо» reaches the part", || rig.script.phrases().len() == 2).await;
    until_in(&rig, "the session listens on", || rig.channel.view().why.as_deref() == Some("session")).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some("touch"));
    rig.port.hear(&said(500));
    until("«стоп» reaches the part", || rig.script.phrases().len() == 3).await;
    until_in(&rig, "the session listens after the stop", || rig.channel.view().why.as_deref() == Some("session")).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some("touch"), "the work is held: the session stands");
    rig.port.hear(&said(500));
    until("«отмени» reaches the part", || rig.script.phrases().len() == 4).await;
    until_in(&rig, "the session is over", || {
        let view = rig.channel.view();
        view.session.is_none() && view.state == State::Quiet
    })
    .await;
    assert!(rig.script.phrases().iter().all(|phrase| phrase.to.part.as_deref() == Some("touch")));
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "button".to_string()), ("ended".to_string(), "closing".to_string())]
    );
}

/// Another program takes the microphone (a call): the session ends, and the log says it was busy.
#[tokio::test(start_paused = true)]
async fn a_session_ends_when_another_program_takes_the_microphone() {
    let rig = rig(Script::saying("Делаю."), &["открой заметки"]);
    rig.channel.session("touch");
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.set_busy(true);
    rig.port.hear(&said(900));
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    until_in(&rig, "the session is over", || rig.channel.view().session.is_none()).await;
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "button".to_string()), ("ended".to_string(), "busy".to_string())]
    );
}

/// The computer's phrase carries the language «Слух» reported (docs/plans/continuous-talk.md, А1), decided once where
/// the phrase comes in (layer 6 of docs/plans/continuous-talk-b9-fixes.md), with where it came from. A recognizer
/// that tells none leaves it to the text, decided here too (a detector sure of it among the languages of its script):
/// Thinking takes it as it is.
#[tokio::test(start_paused = true)]
async fn a_phrase_carries_the_language_the_ear_reported() {
    let rig = rig(Script::saying("Five o'clock."), &[]);
    rig.hear.more_in("what time is it", "en");
    rig.hear.more("который час");
    for _ in 0..2 {
        rig.channel.press();
        until("it listens", || rig.channel.view().state == State::Listening).await;
        rig.port.hear(&said(900));
        let before = rig.script.phrases().len();
        until("the phrase reaches Thinking", || rig.script.phrases().len() > before).await;
        until("quiet", || rig.channel.view().state == State::Quiet).await;
    }
    let phrases = rig.script.phrases();
    assert_eq!((phrases[0].lang.as_deref(), phrases[0].lang_from.as_deref()), (Some("en"), Some("detected")));
    assert_eq!((phrases[1].lang.as_deref(), phrases[1].lang_from.as_deref()), (Some("ru"), Some("detector")));
}

/// The call in the panel on this computer (docs/plans/simpler-hub.md, stage 1): the talk's own session. «Выключить
/// микрофон» closes its ear and the quiet does not count; turned on again, it listens, and its phrase goes home.
/// «Закончить разговор» ends it, and the event log says so both ways.
#[tokio::test(start_paused = true)]
async fn the_call_s_microphone_goes_off_and_on_and_the_session_stands() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some(TALK));
    rig.channel.mute_session(true);
    until_in(&rig, "the ear closes", || {
        let view = rig.channel.view();
        view.muted && view.state == State::Quiet && rig.port.capturing().is_none()
    })
    .await;
    // Two minutes with the microphone off: the session's quiet does not count.
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!(rig.channel.view().session.as_deref(), Some(TALK), "the session stands");
    assert_eq!(rig.port.capturing(), None, "nothing is heard while it is off");
    rig.channel.mute_session(false);
    until_in(&rig, "it listens again", || {
        let view = rig.channel.view();
        !view.muted && view.state == State::Window && rig.port.capturing().is_some()
    })
    .await;
    assert_eq!(rig.channel.view().why.as_deref(), Some("session"));
    rig.port.hear(&said(900));
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].to.part, None, "the talk's own session: the phrase goes home");
    until_in(&rig, "it listens again after the answer", || rig.channel.view().state == State::Window).await;
    rig.channel.end_session();
    until("quiet", || rig.channel.view().state == State::Quiet).await;
    let view = rig.channel.view();
    assert_eq!((view.session, view.muted, view.over.as_deref()), (None, false, Some("button")));
    assert_eq!(rig.port.capturing(), None);
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "button".to_string()), ("ended".to_string(), "button".to_string())]
    );
}

/// Off is off for every way the microphone opens by itself (the owner's talk of 29.12: a work's question and its last
/// line opened it though it was turned off): the window under a notice's question, the one under our own question, a
/// session's listening on. The question stands, and once the microphone is on again what is said reaches the home.
#[tokio::test(start_paused = true)]
async fn nothing_opens_a_microphone_the_person_turned_off() {
    let script = Script::answering(|_| {
        vec![Does::Pause(Duration::from_secs(3)), Does::say("В какой папке?"), Does::end(Outcome::Asked)]
    });
    let rig = rig(script, &["спроси меня", "в первой"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("it thinks", || rig.script.phrases().len() == 1).await;
    rig.channel.mute_session(true);
    let off = |what: &str| {
        let view = rig.channel.view();
        assert!(view.muted && rig.port.capturing().is_none(), "{what}: {:?}, {:?}", view.state, rig.port.capturing());
    };
    until("our own question is said", || spoken(&rig).iter().any(|line| line.contains("папке"))).await;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        off("after our own question");
    }
    rig.script.notice(ready_notice());
    until("a work's question is said", || spoken(&rig).iter().any(|line| line.starts_with("Курс валют"))).await;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        off("after a work's question");
    }
    assert_eq!(rig.channel.view().state, State::Quiet);
    assert!(rig.script.news().iter().any(|news| news.what == Told::NoAnswer { question: "ready".into() }));

    rig.channel.mute_session(false);
    until_in(&rig, "it listens again", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("the answer reaches Thinking", || rig.script.phrases().len() == 2).await;
}

/// The window under a question is open when the person turns the microphone off: it closes at once, as a session's ear.
#[tokio::test(start_paused = true)]
async fn turning_the_microphone_off_closes_a_question_s_window() {
    let rig = rig(Script::saying("Хорошо."), &["да"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.script.notice(ready_notice());
    until_in(&rig, "the window opens for the answer", || rig.channel.view().why.as_deref() == Some("ready")).await;
    rig.channel.mute_session(true);
    until_in(&rig, "it closes", || rig.port.capturing().is_none()).await;
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert_eq!((rig.channel.view().state, rig.port.capturing()), (State::Quiet, None));
    assert!(rig.script.phrases().is_empty());
}

/// «Слушать слово» keeps the microphone open all the time, but not over the person's own «off»: it hears again once the
/// microphone is on or the call is over. The person's press is heard, for one thought.
#[tokio::test(start_paused = true)]
async fn a_microphone_turned_off_hears_no_word_and_only_the_person_s_press() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час"]);
    rig.settings.set(&TALK_VOICE, &TalkVoice { word: true, ..TalkVoice::default() }, None).unwrap();
    until("the word is listened for", || rig.port.capturing() == Some(false)).await;
    rig.channel.session(TALK);
    until("the call listens", || rig.port.capturing() == Some(true)).await;
    rig.channel.mute_session(true);
    until_in(&rig, "the microphone is off", || rig.port.capturing().is_none()).await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(rig.port.capturing(), None, "for the word neither");

    rig.channel.press();
    until("the press opens it", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    until_in(&rig, "it is answered", || spoken(&rig).iter().any(|line| line.contains("пять"))).await;
    until_in(&rig, "off again", || rig.port.capturing().is_none()).await;
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert!(rig.channel.view().muted && rig.port.capturing().is_none());

    rig.channel.end_session();
    until_in(&rig, "the word is listened for again", || rig.port.capturing() == Some(false)).await;
}

/// A call left with its microphone off ends by itself after half an hour, and the log says why.
#[tokio::test(start_paused = true)]
async fn a_call_left_with_its_microphone_off_ends_after_half_an_hour() {
    let rig = rig(Script::saying("Хорошо."), &[]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.channel.mute_session(true);
    until("the ear closes", || rig.channel.view().muted).await;
    tokio::time::sleep(Duration::from_secs(31 * 60)).await;
    until_in(&rig, "the session is over", || rig.channel.view().session.is_none()).await;
    assert_eq!(rig.channel.view().over.as_deref(), Some("muted"));
    // Without a session the switch does nothing.
    rig.channel.mute_session(false);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let view = rig.channel.view();
    assert_eq!((view.state, view.session, view.muted), (State::Quiet, None, false), "no session, nothing opens");
    assert_eq!(rig.port.capturing(), None);
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "button".to_string()), ("ended".to_string(), "muted".to_string())]
    );
}

// ── stage Б of continuous talk (docs/plans/continuous-talk-b.md, Б1): the hub hears while it thinks ──────────────────

/// A thought that takes long: nothing for a while, then its answer. A phrase over a stopped turn is answered at once.
fn thinking_long(answer: &'static str) -> Script {
    Script::answering(move |phrase| {
        if phrase.context.over.is_some() {
            vec![Does::say("Нашла в Пхукет."), Does::end(Outcome::Answered)]
        } else {
            vec![Does::Pause(Duration::from_secs(8)), Does::say(answer), Does::end(Outcome::Answered)]
        }
    })
}

/// In a session a phrase said while the hub thinks stops the turn and goes as one with the stopped turn's phrase,
/// which nothing has answered yet: «найди билеты в Бангкок… нет, в Пхукет» is one question.
#[tokio::test(start_paused = true)]
async fn in_a_session_a_phrase_said_while_it_thinks_goes_as_one_with_the_one_it_stops() {
    let rig = rig(thinking_long("Нашла в Бангкок."), &["найди билеты в бангкок", "нет в пхукет"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1200));
    until_in(&rig, "it thinks and hears on", || {
        rig.channel.view().state == State::Thinking && rig.port.capturing() == Some(true)
    })
    .await;
    // After the «heard» tone (the ear is deaf while it sounds), «нет, в Пхукет».
    rig.say_in_time([silence(1_200), voice(900), silence(2_500)].concat()).await;
    until_in(&rig, "the joined phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    let phrases = rig.script.phrases();
    assert_eq!(phrases[1].text, "найди билеты в бангкок нет в пхукет");
    assert_eq!(phrases[1].context.over.as_deref(), Some(phrases[0].turn.as_str()), "over the stopped turn");
    assert_eq!(phrases[1].opened, phrases[0].opened, "a phrase of the talk, not a window's to be read as noise");
    assert!(rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { why: StopWhy::Over, .. })));
    assert_eq!(rig.joined(), ["joined"]);
    until("the answer is said", || spoken(&rig).iter().any(|line| line.contains("Пхукет"))).await;
    assert!(!spoken(&rig).iter().any(|line| line.contains("Бангкок")), "the stopped turn says nothing");
}

/// The turn began a work before the phrase came: the phrase goes alone, over it — the face sees the work in «Сейчас».
#[tokio::test(start_paused = true)]
async fn a_phrase_said_after_the_turn_began_a_work_goes_alone() {
    let script = Script::answering(|phrase| {
        if phrase.context.over.is_some() {
            vec![Does::say("Добавила."), Does::end(Outcome::Answered)]
        } else {
            vec![
                Does::Event(What::Work { work: "w-1".into(), title: Some("Билеты".into()), state: None }),
                Does::Pause(Duration::from_secs(8)),
                Does::say("Ищу билеты."),
                Does::end(Outcome::Answered),
            ]
        }
    });
    let rig = rig(script, &["найди билеты в бангкок", "только прямые"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1200));
    until_in(&rig, "it thinks and hears on", || {
        rig.channel.view().state == State::Thinking && rig.port.capturing() == Some(true)
    })
    .await;
    rig.say_in_time([silence(1_200), voice(900), silence(2_500)].concat()).await;
    until_in(&rig, "the phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    let phrases = rig.script.phrases();
    assert_eq!(phrases[1].text, "только прямые", "alone");
    assert_eq!(phrases[1].opened, phrases[0].opened);
    assert_eq!(phrases[1].context.over.as_deref(), Some(phrases[0].turn.as_str()));
    assert_eq!(rig.joined(), ["alone"]);
}

/// A cough or «э-э, ну» while it thinks changes nothing: the turn goes on and is answered.
#[tokio::test(start_paused = true)]
async fn a_sound_or_fillers_while_it_thinks_change_nothing() {
    let rig = rig(thinking_long("Сейчас пять."), &["который час", "", "э-э ну"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "it thinks and hears on", || {
        rig.channel.view().state == State::Thinking && rig.port.capturing() == Some(true)
    })
    .await;
    // After the «heard» tone a cough the ear takes for no words, then «э-э, ну».
    rig.say_in_time([silence(1_200), voice(700), silence(800)].concat()).await;
    rig.say_in_time([silence(300), voice(700), silence(800)].concat()).await;
    until_in(&rig, "the answer is said", || spoken(&rig).iter().any(|line| line == "Сейчас пять.")).await;
    assert!(rig.hear.texts.lock().unwrap().is_empty(), "both were heard");
    assert_eq!(rig.script.phrases().len(), 1, "nothing more went");
    assert!(!rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { .. })), "the turn went on");
    assert!(rig.joined().is_empty());
}

/// «Ээ, стоп» while it thinks: the turn stops, nothing goes, and the session closes as after «стоп» over an answer.
#[tokio::test(start_paused = true)]
async fn a_stop_said_while_it_thinks_stops_the_turn_and_sends_nothing() {
    let rig = rig(thinking_long("Нашла."), &["найди билеты в бангкок", "ээ стоп"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1200));
    until_in(&rig, "it thinks and hears on", || {
        rig.channel.view().state == State::Thinking && rig.port.capturing() == Some(true)
    })
    .await;
    rig.say_in_time([silence(1_200), voice(800), silence(2_500)].concat()).await;
    until_in(&rig, "the turn is stopped", || {
        rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { why: StopWhy::Over, .. }))
    })
    .await;
    until_in(&rig, "the session is over", || rig.channel.view().session.is_none()).await;
    assert_eq!(rig.script.phrases().len(), 1, "nothing goes");
    assert_eq!(rig.joined(), ["stopped"]);
    assert_eq!(rig.channel.view().over.as_deref(), Some("closing"));
    assert!(spoken(&rig).is_empty(), "the stopped turn says nothing");
}

/// A stop to a work takes a second look before it acts (docs/plans/continuous-talk-b9.md, «Along the way»): «стоп» said
/// into it is not a stop of the turn but more of the same words — «стоп… стоп» goes as one phrase.
#[tokio::test(start_paused = true)]
async fn a_stop_said_into_a_second_look_goes_as_one_with_it() {
    let script = Script::answering(|phrase| {
        if phrase.context.over.is_some() {
            vec![Does::say("Остановила."), Does::end(Outcome::Answered)]
        } else {
            vec![
                Does::Event(What::Wait { why: door::WaitWhy::Look, expect_ms: Some(800), name: None }),
                Does::Pause(Duration::from_secs(8)),
                Does::end(Outcome::Answered),
            ]
        }
    });
    let rig = rig(script, &["стоп", "стоп"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(700));
    until_in(&rig, "it looks again and hears on", || {
        rig.channel.view().state == State::Thinking && rig.port.capturing() == Some(true)
    })
    .await;
    rig.say_in_time([silence(1_200), voice(600), silence(2_500)].concat()).await;
    until_in(&rig, "the joined phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    let phrases = rig.script.phrases();
    assert_eq!(phrases[1].text, "стоп стоп");
    assert_eq!(phrases[1].context.over.as_deref(), Some(phrases[0].turn.as_str()), "over the stopped look");
    assert_eq!(rig.joined(), ["joined"]);
    assert!(rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { why: StopWhy::Over, .. })));
}

/// Smart Turn (docs/plans/continuous-talk-b9.md, «Along the way»): the model reads each pause of a thought from the
/// sound so far, and once the thought is over one `talk.endpoint` holds its chances beside «Чутьё»'s verdicts. Where
/// the words do not leave a piece hanging it decides nothing: the phrase goes as it would without it.
#[tokio::test(start_paused = true)]
async fn a_thought_s_pauses_are_read_in_shadow_and_written_once() {
    let model: TurnModel = Arc::new(|audio: &[f32]| Ok(if audio.len() > 16_000 * 5 / 2 { 0.9 } else { 0.2 }));
    let rig = rig_with(Script::saying("Нашла."), &["найди билеты", "в пхукет"], Some(model));
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing() == Some(true)).await;
    rig.say_in_time([silence(400), voice(900), silence(500), voice(900), silence(1_600)].concat()).await;
    until_in(&rig, "the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "найди билеты в пхукет", "the shadow changes nothing");
    until_in(&rig, "the shadow is written", || !rig.endpoints().is_empty()).await;
    let endpoints = rig.endpoints();
    assert_eq!(endpoints.len(), 1, "once: {endpoints:?}");
    let pieces = endpoints[0]["pieces"].as_array().unwrap();
    assert_eq!(pieces.len(), 2, "{endpoints:?}");
    assert_eq!((&pieces[0]["n"], &pieces[0]["chance"]), (&json!(1), &json!(0.2)), "read at its own pause");
    assert_eq!((&pieces[1]["n"], &pieces[1]["chance"]), (&json!(2), &json!(0.9)));
    assert!(pieces.iter().all(|piece| piece["end"].is_string()), "«Чутьё» judged each piece: {endpoints:?}");
    assert_eq!(endpoints[0]["ending"], "silence");
    assert!(endpoints[0]["request"].is_string(), "the thought's request: {endpoints:?}");
}

/// Smart Turn where the words are unsure (layer 7 of docs/plans/continuous-talk-b9-fixes.md): a piece the words leave
/// hanging («…чтобы») whose sound says the turn is whole goes after the plain wait, with no «Жду» and nothing parked;
/// the record says the sound ended it.
#[tokio::test(start_paused = true)]
async fn a_hanging_piece_whose_sound_says_the_turn_is_whole_goes_after_the_plain_wait() {
    let model: TurnModel = Arc::new(|_: &[f32]| Ok(0.95));
    let rig = rig_with(Script::saying("Делаю."), &["сделай виджет чтобы"], Some(model));
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing() == Some(true)).await;
    rig.say_in_time([silence(400), voice(900), silence(1_600)].concat()).await;
    until_in(&rig, "the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "сделай виджет чтобы");
    assert!(!spoken(&rig).iter().any(|line| line == "Жду."), "not parked: {:?}", spoken(&rig));
    assert_eq!(rig.channel.view().parked, None);
    until_in(&rig, "the shadow is written", || !rig.endpoints().is_empty()).await;
    let piece = &rig.endpoints()[0]["pieces"][0];
    assert_eq!((&piece["end"], &piece["sound"]), (&json!("hanging"), &json!(true)), "{piece}");
    // The same piece with a chance under the bar waits for more, as before.
    let unsure: TurnModel = Arc::new(|_: &[f32]| Ok(0.4));
    let rig = rig_with(Script::saying("Делаю."), &["сделай виджет чтобы"], Some(unsure));
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing() == Some(true)).await;
    rig.say_in_time([silence(400), voice(900), silence(4_200)].concat()).await;
    until_in(&rig, "«Жду.»", || spoken(&rig).iter().any(|line| line == "Жду.")).await;
    assert!(rig.script.phrases().is_empty(), "parked, nothing sent");
}

/// In a talk a hanging thought whose wait ran out is answered (layer 7; the hand check 70 of 20.12: «Ты чё, как» waited
/// with «Жду» until the next phrase): only a press's thought waits for the next press.
#[tokio::test(start_paused = true)]
async fn a_hanging_thought_in_a_talk_is_answered_when_its_wait_runs_out() {
    let rig = rig(Script::saying("Нормально."), &["ты чё как"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&[silence(400), voice(900), silence(4_200)].concat());
    until("the thought reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "ты чё как");
    assert!(!spoken(&rig).iter().any(|line| line == "Жду."), "{:?}", spoken(&rig));
    assert_eq!(rig.channel.view().parked, None);
}

/// Without the model nothing is written.
#[tokio::test(start_paused = true)]
async fn without_the_model_no_shadow_is_written() {
    let rig = rig(Script::saying("Сейчас пять часов."), &["который час"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing() == Some(true)).await;
    assert!(rig.port.hear(&said(900)));
    until("the answer is said", || spoken(&rig) == ["Сейчас пять часов."]).await;
    assert!(rig.endpoints().is_empty());
}

/// A stand-in for the voices' model: it tells the person (as loud as `voice`) from a louder TV (`tv`).
fn by_loudness() -> VoiceModel {
    Arc::new(|speech: &[f32], secs: f32| {
        let loud = (speech.iter().map(|sample| sample * sample).sum::<f32>() / speech.len() as f32).sqrt();
        let of = if loud > 0.15 { vec![0.0, 1.0] } else { vec![1.0, 0.0] };
        Print::new(of, secs).ok_or_else(|| anyhow::anyhow!("no voice"))
    })
}

/// A TV in the room.
fn tv(ms: u64) -> Vec<i16> {
    test_audio::voice(ms as f64, -8.0)
}

/// The `talk.voice` events so far: what each thought's voice was told to be.
fn voices_of(rig: &Rig) -> Vec<String> {
    let course = rig.course.lock().unwrap();
    let voices = course.iter().filter(|event| event.kind == crate::course::kinds::TALK_VOICE);
    voices.map(|event| event.field("as").unwrap_or_default().to_string()).collect()
}

/// «Различать голоса» (docs/plans/voices-apart.md): the phrase that begins the talk is the person's own, and each one
/// after it goes with whose voice it is; the numbers alone are written.
#[tokio::test(start_paused = true)]
async fn each_phrase_of_a_talk_goes_with_whose_voice_it_is() {
    let heard = ["найди отели", "и ты ушёл", "с бассейном", "да"];
    let rig = rig_of(Script::saying("Хорошо."), &heard, None, Some(by_loudness()));
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    for (i, sound) in [voice(1_500), tv(1_500), voice(1_500), voice(500)].into_iter().enumerate() {
        rig.port.hear(&[silence(400), sound, silence(1_600)].concat());
        until_in(&rig, "the phrase reaches Thinking", || rig.script.phrases().len() == i + 1).await;
        until_in(&rig, "it listens on", || {
            rig.channel.view().state == State::Window || rig.channel.view().state == State::Listening
        })
        .await;
    }
    let of: Vec<_> = rig.script.phrases().iter().map(|phrase| phrase.who.voice).collect();
    let (same, other, unsure) = (door::Voice::Same, door::Voice::Other, door::Voice::Unsure);
    assert_eq!(of, [None, Some(other), Some(same), Some(unsure)], "too short a word is nobody's for sure");
    assert_eq!(voices_of(&rig), ["own", "other", "same", "unsure"]);
    let course = rig.course.lock().unwrap();
    let event = course.iter().find(|event| event.kind == crate::course::kinds::TALK_VOICE).unwrap();
    assert_eq!(event.text, None, "no words");
}

/// A TV heard while the hub thinks stops the turn, as any words do; what goes again is the person's phrase alone.
#[tokio::test(start_paused = true)]
async fn a_tv_while_it_thinks_adds_nothing_to_the_person_s_phrase() {
    let heard = ["найди билеты в бангкок", "и ты ушёл"];
    let rig = rig_of(thinking_long("Нашла в Бангкок."), &heard, None, Some(by_loudness()));
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1_500));
    until_in(&rig, "it thinks and hears on", || {
        rig.channel.view().state == State::Thinking && rig.port.capturing() == Some(true)
    })
    .await;
    rig.say_in_time([silence(1_200), tv(2_200), silence(2_500)].concat()).await;
    until_in(&rig, "the phrase goes again", || rig.script.phrases().len() == 2).await;
    let again = &rig.script.phrases()[1];
    assert_eq!((again.text.as_str(), again.who.voice), ("найди билеты в бангкок", None));
    assert_eq!(rig.joined(), ["another"]);
}

/// Only the person keeps a talk standing: a TV heard all along lets it end by its quiet.
#[tokio::test(start_paused = true)]
async fn a_tv_does_not_keep_a_talk_standing() {
    let script = Script::answering(|phrase| match phrase.who.voice {
        Some(door::Voice::Other) => vec![Does::end(Outcome::Dropped)],
        _ => vec![Does::say("Хорошо."), Does::end(Outcome::Answered)],
    });
    let heard = ["найди отели"].into_iter().chain(std::iter::repeat_n("и ты ушёл", 40)).collect::<Vec<_>>();
    let rig = rig_of(script, &heard, None, Some(by_loudness()));
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1_500));
    until_in(&rig, "the answer", || spoken(&rig) == ["Хорошо."]).await;
    for _ in 0..30 {
        rig.say_in_time([tv(1_500), silence(2_000)].concat()).await;
    }
    assert_eq!(rig.sessions().last().unwrap(), &("ended".to_string(), "quiet".to_string()), "{:?}", voices_of(&rig));
}

/// The `talk.over` events so far: whether the words cut the speech, and why.
fn overs(rig: &Rig) -> Vec<(String, String)> {
    let course = rig.course.lock().unwrap();
    let overs = course.iter().filter(|event| event.kind == crate::course::kinds::TALK_OVER);
    let field = |event: &crate::course::Event, name: &str| event.field(name).unwrap_or_default().to_string();
    overs.map(|event| (field(event, "as"), field(event, "why"))).collect()
}

/// A talk begun in the person's voice, its long answer sounding and listened over; `heard` — what is recognized after.
async fn answering_at_length(heard: &[&str]) -> Rig {
    answering_with("Солнце — звезда.", heard).await
}

/// The same with a line of its own, said twelve times.
async fn answering_with(line: &'static str, heard: &[&str]) -> Rig {
    let script = Script::answering(move |phrase| {
        if phrase.context.over.is_some() {
            vec![Does::end(Outcome::Dropped)]
        } else {
            let mut lines: Vec<Does> = (0..12).map(|_| Does::say(line)).collect();
            lines.push(Does::end(Outcome::Answered));
            lines
        }
    });
    let heard: Vec<&str> = ["расскажи про планеты"].iter().chain(heard).copied().collect();
    let rig = rig_of(script, &heard, None, Some(by_loudness()));
    // Twelve lines of 2.5 s each. No echo check was made.
    *rig.port.speed.lock().unwrap() = 25.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(1_500));
    until_in(&rig, "it speaks and listens over itself", || {
        rig.channel.view().state == State::Speaking && rig.port.capturing() == Some(true)
    })
    .await;
    rig
}

fn pair(what: &str, why: &str) -> (String, String) {
    (what.to_string(), why.to_string())
}

/// A TV over the answer (docs/plans/voices-apart.md, «Over the answer»): the answer waits, goes on, and is not paused
/// by it again; the person's own voice cuts it then.
#[tokio::test(start_paused = true)]
async fn a_tv_does_not_cut_the_answer_and_the_person_does() {
    let rig = answering_at_length(&["и ты ушёл"]).await;
    rig.say_in_time([silence(1_200), tv(1_000)].concat()).await;
    assert!(rig.port.paused(), "it waits to know the voice");
    rig.say_in_time([tv(1_500), silence(900)].concat()).await;
    assert_eq!(overs(&rig), [pair("on", "other")]);
    assert!(!rig.port.paused(), "the answer goes on");
    rig.hear.more("опять к другой");
    rig.say_in_time(tv(1_400)).await;
    assert!(!rig.port.paused(), "the same TV pauses it no more");
    rig.say_in_time(silence(1_200)).await;
    assert!(!rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { .. })), "nothing stopped it");
    assert_eq!(rig.script.phrases().len(), 1, "a TV asked nothing");
    assert_eq!(overs(&rig), [pair("on", "other"), pair("on", "other")]);
    rig.hear.more("а сколько лет земле");
    rig.say_in_time([voice(1_500), silence(2_500)].concat()).await;
    until("the person's phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    assert_eq!(overs(&rig).last(), Some(&pair("cut", "same")));
}

/// «Хватит» stops it in any voice, at the first words and beside a TV that was set aside.
#[tokio::test(start_paused = true)]
async fn a_stop_in_any_voice_cuts_the_answer() {
    let rig = answering_at_length(&["хватит"]).await;
    rig.say_in_time([silence(1_200), tv(800), silence(900)].concat()).await;
    assert_eq!(overs(&rig), [pair("cut", "stop")]);

    let rig = answering_at_length(&["и ты ушёл"]).await;
    rig.say_in_time([silence(1_200), tv(2_500), silence(900)].concat()).await;
    assert_eq!(overs(&rig), [pair("on", "other")]);
    rig.hear.more("хватит");
    rig.say_in_time([tv(700), silence(900)].concat()).await;
    assert_eq!(overs(&rig).last(), Some(&pair("cut", "stop")));
}

/// A stop is looked for before our own echo: one the answer has in it cuts it too (Spanish «para» is «for»).
#[tokio::test(start_paused = true)]
async fn a_stop_that_the_answer_has_in_it_cuts_it_too() {
    let rig = answering_with("Молока хватит на два дня.", &["хватит"]).await;
    rig.say_in_time([silence(1_200), tv(800), silence(900)].concat()).await;
    assert_eq!(overs(&rig), [pair("cut", "stop")]);

    let rig = answering_with("Молока хватит на два дня.", &["молока хватит на два"]).await;
    rig.say_in_time([silence(1_200), tv(800), silence(900)].concat()).await;
    assert_eq!(overs(&rig), [pair("on", "echo")], "more of the answer than the stop is its echo");
}

/// The assistant's name and a thanks beside a stop: it cuts, and Thinking gets the stop alone.
#[tokio::test(start_paused = true)]
async fn a_stop_with_the_name_and_a_thanks_is_a_stop() {
    let rig = answering_at_length(&["Ди Ви, хватит, спасибо"]).await;
    rig.say_in_time([silence(1_200), voice(1_000), silence(2_500)].concat()).await;
    assert_eq!(overs(&rig), [pair("cut", "stop")]);
    until("the stop reaches Thinking", || rig.script.phrases().len() == 2).await;
    assert_eq!(rig.script.phrases()[1].text, "хватит");
}

/// «Подожди» over the answer: the voice stops, nothing goes to Thinking, and the ear waits for more, as after any
/// «подожди». What is said next is the phrase. «Всё» is no stop: it goes by the voice.
#[tokio::test(start_paused = true)]
async fn wait_over_the_answer_only_quiets_it() {
    let quiet = |rig: &Rig| rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { .. }));
    let rig = answering_at_length(&["ДиВи, подожди"]).await;
    rig.say_in_time([silence(1_200), tv(900), silence(4_000)].concat()).await;
    assert_eq!(overs(&rig), [pair("cut", "wait")]);
    assert!(quiet(&rig), "the turn is stopped");
    assert_eq!(rig.channel.view().state, State::Listening, "it waits for more");
    rig.say_in_time(silence(20_000)).await;
    until_in(&rig, "it is quiet", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(rig.script.phrases().len(), 1, "nothing goes");

    let rig = answering_at_length(&["подожди", "а сколько лет луне"]).await;
    rig.say_in_time([silence(1_200), voice(700), silence(600), voice(1_500), silence(2_500)].concat()).await;
    until_in(&rig, "the phrase goes whole", || rig.script.phrases().len() == 2).await;
    assert_eq!(rig.script.phrases()[1].text, "а сколько лет луне");

    let rig = answering_at_length(&["всё"]).await;
    rig.say_in_time([silence(1_200), tv(2_500), silence(900)].concat()).await;
    assert_eq!(overs(&rig), [pair("on", "other")]);
}

/// The talk's own voice cuts it as soon as it is known, with the whole of the phrase; words too short to tell by cut
/// it once they are over.
#[tokio::test(start_paused = true)]
async fn the_person_s_voice_cuts_the_answer_and_so_do_words_too_short_to_tell() {
    let rig = answering_at_length(&["а сколько", "лет земле"]).await;
    rig.say_in_time([silence(1_200), voice(1_400)].concat()).await;
    assert_eq!(overs(&rig), [pair("cut", "same")], "the phrase is not over yet");
    rig.say_in_time(silence(2_500)).await;
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    assert_eq!(rig.script.phrases()[1].text, "а сколько лет земле");

    let rig = answering_at_length(&["а луна"]).await;
    rig.say_in_time([silence(1_200), voice(700), silence(2_500)].concat()).await;
    until("the phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    assert_eq!((rig.script.phrases()[1].text.as_str(), overs(&rig)), ("а луна", vec![pair("cut", "short")]));
}

/// Voices not told apart, words cut the answer as they did.
#[tokio::test(start_paused = true)]
async fn with_voices_not_told_apart_any_words_cut_the_answer() {
    let rig = answering_at_length(&["и ты ушёл"]).await;
    rig.settings.set(&TALK_VOICE, &TalkVoice { voices: false, ..TalkVoice::default() }, None).unwrap();
    rig.say_in_time([silence(1_200), tv(2_000), silence(900)].concat()).await;
    assert_eq!(overs(&rig), [pair("cut", "unknown")]);
}

/// Listened over from the first answer, with no echo check made. A computer that hears its own words back twice stops
/// listening over itself, and says so in its view; a check that failed keeps it from the start.
#[tokio::test(start_paused = true)]
async fn a_computer_that_hears_itself_stops_listening_over_its_speech() {
    let rig = answering_at_length(&["солнце звезда солнце", "солнце звезда солнце"]).await;
    rig.say_in_time([silence(1_200), voice(800), silence(600)].concat()).await;
    assert_eq!((overs(&rig), rig.channel.view().hears_itself), (vec![pair("on", "echo")], false));
    assert_eq!(rig.port.capturing(), Some(true));
    rig.say_in_time([silence(1_200), voice(800), silence(600)].concat()).await;
    assert!(rig.channel.view().hears_itself, "{:?}", overs(&rig));
    assert!(!rig.port.paused() && rig.port.capturing().is_none(), "the answer goes on, unheard");
    assert_eq!(rig.channel.view().state, State::Speaking);

    let rig = self::rig(Script::saying("Солнце — звезда."), &["что такое солнце"]);
    let failed = TalkVoice { echo: Some(EchoCheck { ok: false, at: 1 }), ..TalkVoice::default() };
    rig.settings.set(&TALK_VOICE, &failed, None).unwrap();
    *rig.port.speed.lock().unwrap() = 100.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "it speaks", || rig.channel.view().state == State::Speaking).await;
    assert_eq!(rig.port.capturing(), None);
}

/// With the switch off no voice is read, and phrases go as before.
#[tokio::test(start_paused = true)]
async fn with_the_switch_off_no_voice_is_told_apart() {
    let rig = rig_of(Script::saying("Хорошо."), &["найди отели"], None, Some(by_loudness()));
    rig.settings.set(&TALK_VOICE, &TalkVoice { voices: false, ..TalkVoice::default() }, None).unwrap();
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing() == Some(true)).await;
    rig.port.hear(&said(1_500));
    until_in(&rig, "the phrase reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].who.voice, None);
    assert!(voices_of(&rig).is_empty());
}

/// A command by the key is one turn, as before: without a session nothing is heard while it thinks.
#[tokio::test(start_paused = true)]
async fn without_a_session_nothing_is_heard_while_it_thinks() {
    let rig = rig(thinking_long("Сейчас пять."), &["который час", "нет в пхукет"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "it thinks", || rig.channel.view().state == State::Thinking).await;
    assert_ne!(rig.port.capturing(), Some(true), "no ear while it thinks");
    rig.say_in_time([silence(600), voice(900), silence(1_500)].concat()).await;
    until_in(&rig, "the answer is said", || spoken(&rig).iter().any(|line| line == "Сейчас пять.")).await;
    assert_eq!(rig.script.phrases().len(), 1);
    assert!(!rig.script.news().iter().any(|news| matches!(news.what, Told::Stop { .. })));
}

/// A notice is listened over as an answer is: spoken over, it is cut and the phrase is heard.
#[tokio::test(start_paused = true)]
async fn speaking_over_a_notice_cuts_it_and_the_phrase_is_heard() {
    let rig = rig(Script::saying("Завтра солнечно."), &["какая погода завтра"]);
    let voice_settings = TalkVoice { echo: Some(EchoCheck { ok: true, at: 1 }), ..TalkVoice::default() };
    rig.settings.set(&TALK_VOICE, &voice_settings, None).unwrap();
    // The notice plays for 10 s.
    *rig.port.speed.lock().unwrap() = 100.0;
    until("the channel listens to notices", || rig.channel.view().state == State::Quiet).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.script.notice(ready_notice());
    until_in(&rig, "the notice is said and listened over", || {
        rig.channel.view().state == State::Speaking && rig.port.capturing() == Some(true)
    })
    .await;
    rig.say_in_time([silence(1_200), voice(900), silence(2_500)].concat()).await;
    until_in(&rig, "the phrase over the notice reaches Thinking", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "какая погода завтра");
    assert!(rig.script.news().iter().any(|news| matches!(
        &news.what,
        Told::Delivered { notice: Some(notice), outcome: Delivery::Cut, .. } if notice == "work:w-1"
    )));
}

/// Finding 23 of the hand checks of 26.12: with «Слушать слово» on, the work's question and its «Готово» were cut at
/// 254 ms — the plain capture went over to voice processing at the line's first syllable, and the engine's stop took
/// the line with it. The microphone goes over before the line, and the line is said whole.
#[tokio::test(start_paused = true)]
async fn a_line_begun_by_itself_is_said_whole_while_the_word_is_listened_for() {
    let rig = rig(Script::saying("Хорошо."), &[]);
    let echo = Some(EchoCheck { ok: true, at: 1 });
    rig.settings.set(&TALK_VOICE, &TalkVoice { word: true, echo, ..TalkVoice::default() }, None).unwrap();
    until("the word is listened for", || rig.port.capturing() == Some(false)).await;
    rig.script.notice(ready_notice());
    until_in(&rig, "the notice is told", || {
        rig.script.news().iter().any(|news| matches!(&news.what, Told::Delivered { notice: Some(_), .. }))
    })
    .await;
    assert!(rig.script.news().iter().any(|news| matches!(
        &news.what,
        Told::Delivered { notice: Some(notice), outcome: Delivery::Said, .. } if notice == "work:w-1"
    )));
}

/// The rest of an answer after its voice went idle is listened over too: the barge is armed again at its next line.
#[tokio::test(start_paused = true)]
async fn the_rest_of_an_answer_after_a_pause_is_listened_over_too() {
    let script = Script::answering(|phrase| {
        if phrase.context.over.is_some() {
            vec![Does::end(Outcome::Dropped)]
        } else {
            vec![
                Does::say("Ищу."),
                Does::Pause(Duration::from_secs(4)),
                Does::say("Нашла три рейса, первый в восемь утра."),
                Does::end(Outcome::Answered),
            ]
        }
    });
    let rig = rig(script, &["найди рейсы", "а подешевле"]);
    let voice_settings = TalkVoice { echo: Some(EchoCheck { ok: true, at: 1 }), ..TalkVoice::default() };
    rig.settings.set(&TALK_VOICE, &voice_settings, None).unwrap();
    // Each line plays for 10 s.
    *rig.port.speed.lock().unwrap() = 100.0;
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the second line sounds", || {
        rig.channel.view().saying.as_deref().is_some_and(|saying| saying.starts_with("Нашла"))
    })
    .await;
    until_in(&rig, "it listens over the second line", || rig.port.capturing() == Some(true)).await;
    rig.say_in_time([silence(1_200), voice(900), silence(2_500)].concat()).await;
    until_in(&rig, "the phrase over the second line reaches Thinking", || rig.script.phrases().len() == 2).await;
    assert_eq!(rig.script.phrases()[1].text, "а подешевле");
    assert!(rig.script.phrases()[1].context.over.is_some());
}

// ── stage Б of continuous talk (docs/plans/continuous-talk-b.md, Б2): «Разговор» asked for in words ───────────────────

/// «Давай поговорим» by the key: Thinking says «Слушаю.» and asks for the talk; the session begins once the answer is
/// over, listens, and the log says it began by a phrase.
#[tokio::test(start_paused = true)]
async fn the_talk_asked_for_in_words_begins_after_the_answer_and_listens() {
    let script = Script::answering(|phrase| {
        if phrase.text == "давай поговорим" {
            vec![Does::say("Слушаю."), Does::Event(What::Talk { on: true }), Does::end(Outcome::Answered)]
        } else {
            vec![Does::say("Сейчас пять."), Does::end(Outcome::Answered)]
        }
    });
    let rig = rig(script, &["давай поговорим", "который час"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the session listens after «Слушаю.»", || {
        let view = rig.channel.view();
        view.session.as_deref() == Some(TALK) && view.state == State::Window
    })
    .await;
    assert_eq!(spoken(&rig), ["Слушаю."]);
    assert_eq!(rig.sessions(), [("began".to_string(), "phrase".to_string())]);
    // The next phrase with no key.
    rig.port.hear(&said(900));
    until("the next phrase reaches Thinking", || rig.script.phrases().len() == 2).await;
    assert_eq!(rig.script.phrases()[1].text, "который час");
}

/// «Всё, можешь не слушать» in a session: the answer is said, and the session ends by the phrase.
#[tokio::test(start_paused = true)]
async fn the_talk_ended_in_words_ends_the_session_and_the_answer_is_said() {
    let script = Script::answering(|_| {
        vec![
            Does::say("Хорошо, больше не слушаю."),
            Does::Event(What::Talk { on: false }),
            Does::end(Outcome::Answered),
        ]
    });
    let rig = rig(script, &["всё можешь не слушать"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the session is over and it is quiet", || {
        let view = rig.channel.view();
        view.session.is_none() && view.state == State::Quiet
    })
    .await;
    assert_eq!(spoken(&rig), ["Хорошо, больше не слушаю."]);
    assert_eq!(rig.channel.view().over.as_deref(), Some("phrase"));
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "button".to_string()), ("ended".to_string(), "phrase".to_string())]
    );
}

/// A goodbye in a talk is answered, and the session ends with it, as it does with «спасибо».
#[tokio::test(start_paused = true)]
async fn a_goodbye_ends_the_talk_once_it_is_answered() {
    let rig = rig(Script::saying("Пока!"), &["ну всё спасибо до связи"]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the session is over", || rig.channel.view().session.is_none()).await;
    assert_eq!((spoken(&rig), rig.channel.view().over.as_deref()), (vec!["Пока!".to_string()], Some("closing")));
}

/// «Разговор после ответа» on: an answer to the key begins the talk, which listens with no key; off (the default),
/// the channel goes quiet as before.
#[tokio::test(start_paused = true)]
async fn after_an_answer_the_talk_begins_only_with_the_setting_on() {
    let rig = rig(Script::saying("Сейчас пять."), &["который час", "а завтра"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "quiet after the answer", || {
        rig.script.phrases().len() == 1 && rig.channel.view().state == State::Quiet && !spoken(&rig).is_empty()
    })
    .await;
    assert_eq!(rig.channel.view().session, None, "off by default");
    rig.settings.set(&TALK_VOICE, &TalkVoice { after_answer: true, ..TalkVoice::default() }, None).unwrap();
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the talk listens after the answer", || {
        let view = rig.channel.view();
        rig.script.phrases().len() == 2 && view.session.as_deref() == Some(TALK) && view.state == State::Window
    })
    .await;
    assert_eq!(rig.sessions(), [("began".to_string(), "answer".to_string())]);
}

/// «Разговор после ответа» on, and the talk ended while its last answer is said: that answer does not begin the talk
/// again (owner, 22.12: a call had to be ended several times).
#[tokio::test(start_paused = true)]
async fn an_ended_talk_is_not_begun_again_by_its_last_answer() {
    let script = Script::answering(|_| {
        vec![
            Does::say("Хорошо, больше не слушаю."),
            Does::Event(What::Talk { on: false }),
            Does::end(Outcome::Answered),
        ]
    });
    let rig = rig(script, &["всё можешь не слушать"]);
    rig.settings.set(&TALK_VOICE, &TalkVoice { after_answer: true, ..TalkVoice::default() }, None).unwrap();
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "the answer is said and it is quiet", || {
        rig.channel.view().state == State::Quiet && !spoken(&rig).is_empty()
    })
    .await;
    assert_eq!(rig.channel.view().session, None);
    assert_eq!(
        rig.sessions(),
        [("began".to_string(), "button".to_string()), ("ended".to_string(), "phrase".to_string())]
    );
}

// ── stage Б of continuous talk (docs/plans/continuous-talk-b.md, Б3): the voice's order ──────────────────────────────

fn a_notice(id: &str, why: NoticeWhy, text: &str) -> Outside {
    Outside::new(Unasked::Notice(Notice {
        notice: id.into(),
        text: text.into(),
        speaker: None,
        why,
        work: None,
        question: None,
        urgency: Urgency::Now,
        to: None,
        until: None,
        expects: Expects::Free,
        waited: false,
    }))
}

/// The waiting notices go in classes: what waits for the person's answer first, a work's end next, the rest last;
/// first in, first out within a class. What is said now is not cut.
#[tokio::test(start_paused = true)]
async fn the_waiting_notices_go_by_class_a_work_s_question_first() {
    let rig = rig(Script::saying("—"), &[]);
    until("the channel listens to notices", || rig.channel.view().state == State::Quiet).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    *rig.port.speed.lock().unwrap() = 100.0;
    rig.script.notice(a_notice("app:1", NoticeWhy::App, "Напоминание: полить цветы."));
    until("the first is said", || rig.channel.view().state == State::Speaking).await;
    rig.script.notice(a_notice("app:2", NoticeWhy::App, "Напоминание: позвонить маме."));
    rig.script.notice(a_notice("work:r", NoticeWhy::WorkReady, "Отчёт готов."));
    rig.script.notice(a_notice("ask:w", NoticeWhy::WorkQuestion, "Отели спрашивают: брать с завтраком?"));
    rig.script.notice(a_notice("work:s", NoticeWhy::WorkReady, "Сводка готова."));
    until("all five are said", || spoken(&rig).len() == 5).await;
    assert_eq!(
        spoken(&rig),
        [
            "Напоминание: полить цветы.",
            "Отели спрашивают: брать с завтраком?",
            "Отчёт готов.",
            "Сводка готова.",
            "Напоминание: позвонить маме.",
        ]
    );
}

/// Thinking hears when a talk stands on the computer and when it is over: a work's question is said there when it
/// comes.
#[tokio::test(start_paused = true)]
async fn thinking_hears_the_talk_begin_and_end() {
    let rig = rig(Script::saying("—"), &[]);
    let talks = |rig: &Rig| -> Vec<bool> {
        rig.script
            .news()
            .iter()
            .filter_map(|news| match &news.what {
                Told::Talk { device, on } if device == "computer" => Some(*on),
                _ => None,
            })
            .collect()
    };
    rig.channel.session(TALK);
    until("the talk stands", || talks(&rig) == [true]).await;
    rig.channel.end_session();
    until("the talk is over", || talks(&rig) == [true, false]).await;
}

/// A work's question waits as a notice while a turn on that work asks of it itself: once the turn is over, the
/// question is the turn's own and is not said again.
#[tokio::test(start_paused = true)]
async fn a_work_s_question_the_turn_asked_itself_is_not_said_again() {
    let script = Script::answering(|_| {
        vec![
            Does::Event(What::Work {
                work: "w".into(), title: Some("Отели".into()), state: Some("working".into())
            }),
            Does::say("Нашла три отеля. Брать с завтраком?"),
            Does::Event(What::Ask { question: "question".into(), text: None, expects: Expects::Free }),
            Does::end(Outcome::Asked),
        ]
    });
    let rig = rig(script, &["как там отели"]);
    rig.channel.press();
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until("the turn speaks", || !spoken(&rig).is_empty()).await;
    rig.script.notice(a_notice("ask:w", NoticeWhy::WorkQuestion, "Отели спрашивают: брать с завтраком?"));
    until_in(&rig, "the window opens for the turn's question", || rig.channel.view().state == State::Window).await;
    assert!(rig.script.news().iter().any(|news| matches!(
        &news.what,
        Told::Delivered { notice: Some(notice), outcome: Delivery::Dropped, .. } if notice == "ask:w"
    )));
    assert_eq!(spoken(&rig), ["Нашла три отеля. Брать с завтраком?"]);
}

// ── the second check of an app's word (channel/word.rs) ──────────────────────────────────────────────────────────

/// «Эй ДиВи» heard by its app, whose package asks for the second check.
fn divi(rig: &Rig) {
    rig.channel.woken(Woken {
        word: "Эй ДиВи".into(),
        heard: vec!["эй диви".into(), "диви".into()],
        agent: None,
        before: Vec::new(),
        at_ms: None,
        check: Some(voice(2_000)),
    });
}

/// The `talk.word` events written so far: (as, closed).
fn words(rig: &Rig) -> Vec<(String, bool)> {
    let course = rig.course.lock().unwrap();
    let words = course.iter().filter(|event| event.kind == crate::course::kinds::TALK_WORD);
    words
        .filter_map(|event| event.data.clone())
        .map(|data| (data["as"].as_str().unwrap_or_default().to_string(), data["closed"] == true))
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_word_that_was_none_closes_the_listening_and_nothing_goes() {
    let rig = rig(Script::saying("Хорошо."), &["Левин пошёл.", "Левин.", "какие изменения"]);
    divi(&rig);
    until("the microphone opens at once", || rig.channel.view().state == State::Listening).await;
    rig.say_in_time(voice(400)).await;
    until_in(&rig, "it closes", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(words(&rig), [("other".to_string(), true)]);
    rig.say_in_time([voice(900), silence(1_500)].concat()).await;
    assert!(rig.script.phrases().is_empty(), "the room's talk goes nowhere");
    assert!(spoken(&rig).is_empty(), "and nothing is said of it");
    assert_eq!(rig.trips.all()[0].status, RequestStatus::Silent);
}

#[tokio::test(start_paused = true)]
async fn a_word_known_by_either_look_goes_on() {
    for heard in [&["Эй, Диви, который", "Эй, ди.", "Эй, Диви, который час"], &["ADV, который", "", ""]]
    {
        let rig = rig(Script::saying("Пять."), heard);
        divi(&rig);
        until("the microphone opens", || rig.channel.view().state == State::Listening).await;
        rig.say_in_time(voice(400)).await;
        until_in(&rig, "the word is judged", || !words(&rig).is_empty()).await;
        assert_eq!(words(&rig), [("word".to_string(), false)]);
        assert_eq!(rig.channel.view().state, State::Listening);
    }
}

#[tokio::test(start_paused = true)]
async fn a_check_that_cannot_tell_leaves_the_word_as_it_was_heard() {
    let rig = rig(Script::saying("Пять."), &[FAILS, "который час"]);
    divi(&rig);
    until("the microphone opens", || rig.channel.view().state == State::Listening).await;
    rig.say_in_time([silence(400), voice(900), silence(1_500)].concat()).await;
    until_in(&rig, "the phrase goes", || rig.script.phrases().len() == 1).await;
    assert_eq!(rig.script.phrases()[0].text, "который час");
    assert_eq!(words(&rig), [("unsure".to_string(), false)]);
}

#[tokio::test(start_paused = true)]
async fn the_key_pressed_over_a_word_makes_the_listening_the_person_s_own() {
    let rig = rig(Script::saying("Пять."), &["который час"]);
    divi(&rig);
    until("the microphone opens", || rig.channel.view().state == State::Listening).await;
    rig.channel.press();
    rig.say_in_time([silence(400), voice(900), silence(1_500)].concat()).await;
    until_in(&rig, "the phrase goes", || rig.script.phrases().len() == 1).await;
    assert!(words(&rig).is_empty(), "no check is made any more");
}

// ── an app's word over an answer ─────────────────────────────────────────────────────────────────────────────────

fn stops(rig: &Rig) -> Vec<StopWhy> {
    let stops = rig.script.news().into_iter();
    stops
        .filter_map(|news| match news.what {
            Told::Stop { why, .. } => Some(why),
            _ => None,
        })
        .collect()
}

fn other() -> Vec<(String, bool)> {
    vec![("other".to_string(), true)]
}

/// The owner's weak spot of 28.12: a word heard falsely in the middle of a long story cut it for good.
#[tokio::test(start_paused = true)]
async fn a_word_that_was_none_only_pauses_the_answer() {
    let rig = answering_at_length(&["Левин пошёл.", "Левин."]).await;
    divi(&rig);
    until("the answer waits", || rig.port.paused()).await;
    assert_eq!(rig.channel.view().state, State::Speaking, "nothing opened yet");
    rig.say_in_time(silence(400)).await;
    until_in(&rig, "the word is judged", || !words(&rig).is_empty()).await;
    assert_eq!(words(&rig), other());
    assert!(!rig.port.paused(), "the answer goes on");
    until_in(&rig, "it is said to its end", || rig.channel.view().state == State::Quiet).await;
    assert_eq!(spoken(&rig).len(), 12);
    assert!(stops(&rig).is_empty(), "Thinking heard of no stop");
    assert!(rig.lines().iter().all(|(_, end, _)| end == "said"), "{:?}", rig.lines());
    assert!(rig.script.news().iter().any(|news| matches!(news.what, Told::Said { .. })));
    assert_eq!(rig.script.phrases().len(), 1, "and nothing went to it");
}

#[tokio::test(start_paused = true)]
async fn the_word_itself_stops_the_answer_and_the_command_goes() {
    let rig = answering_at_length(&["Эй, Диви, который", "который час"]).await;
    divi(&rig);
    rig.say_in_time([silence(200), voice(200)].concat()).await;
    until_in(&rig, "it listens", || rig.channel.view().state == State::Listening).await;
    assert!(!rig.port.paused(), "the listening is not held by the pause");
    assert_eq!(stops(&rig), [StopWhy::New]);
    assert_eq!(words(&rig), [("word".to_string(), false)]);
    rig.say_in_time([voice(700), silence(1_500)].concat()).await;
    until_in(&rig, "the command goes", || rig.script.phrases().len() == 2).await;
    assert_eq!(rig.script.phrases()[1].text, "который час");
    assert_eq!(rig.script.phrases()[1].opened, Opened::Word);
}

/// The whole command is said before a slow check is back: none of it is lost, whoever kept the sound — the channel
/// itself («Микрофон всегда включён») or the word that waits.
#[tokio::test(start_paused = true)]
async fn a_command_said_while_the_word_is_checked_is_not_lost() {
    for always in [true, false] {
        // Heard over the answer meanwhile it falls with it, so the same text stands twice.
        let rig = answering_at_length(&["<slowly>Эй, Диви", "который час", "который час"]).await;
        let settings = TalkVoice { word: always, ..rig.settings.get(&TALK_VOICE, None).unwrap_or_default() };
        rig.settings.set(&TALK_VOICE, &settings, None).unwrap();
        rig.channel.settings_changed();
        rig.say_in_time(silence(200)).await;
        rig.channel.woken(Woken {
            word: "Эй ДиВи".into(),
            heard: vec!["диви".into()],
            agent: None,
            before: Vec::new(),
            at_ms: Some(now_ms() as i64),
            check: Some(voice(2_000)),
        });
        rig.say_in_time([silence(100), voice(900), silence(200)].concat()).await;
        assert_eq!(rig.script.phrases().len(), 1, "{always}: it is not over yet");
        rig.say_in_time(silence(1_500)).await;
        until_in(&rig, "the command goes", || rig.script.phrases().len() == 2).await;
        assert_eq!(rig.script.phrases()[1].text, "который час", "{always}");
        assert_eq!(stops(&rig), [StopWhy::New], "{always}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_check_that_takes_too_long_leaves_the_word_as_it_was_heard() {
    let rig = answering_at_length(&["<slowly>Левин.", "<slowly>Левин."]).await;
    divi(&rig);
    rig.say_in_time(silence(1_000)).await;
    assert!(rig.port.paused() && stops(&rig).is_empty(), "it still waits");
    rig.say_in_time(silence(700)).await;
    until_in(&rig, "it listens", || rig.channel.view().state == State::Listening).await;
    assert_eq!(words(&rig), [("unsure".to_string(), false)]);
    assert_eq!(stops(&rig), [StopWhy::New]);
}

/// No sound comes for the check (a microphone taken away): the answer does not stand paused for good.
#[tokio::test(start_paused = true)]
async fn an_answer_does_not_wait_for_a_check_that_gets_no_sound() {
    let rig = answering_at_length(&[]).await;
    divi(&rig);
    until("the answer waits", || rig.port.paused()).await;
    until_in(&rig, "it is over", || !rig.port.paused()).await;
    assert_eq!(words(&rig), [("unsure".to_string(), false)]);
}

#[tokio::test(start_paused = true)]
async fn the_key_or_a_stop_ends_the_waiting_word() {
    for key in [true, false] {
        let rig = answering_at_length(&["Левин.", "Левин."]).await;
        divi(&rig);
        until("the answer waits", || rig.port.paused()).await;
        if key {
            rig.channel.press();
        } else {
            rig.channel.hush();
        }
        let ends = if key { State::Listening } else { State::Quiet };
        until_in(&rig, "it ends", || rig.channel.view().state == ends).await;
        rig.say_in_time(silence(2_000)).await;
        assert!(words(&rig).is_empty(), "{key}: no verdict comes after it");
        assert!(!rig.port.paused(), "{key}");
        assert_eq!(rig.channel.view().state, ends, "{key}: and it opens nothing");
        assert_eq!(stops(&rig), [StopWhy::Word], "{key}");
    }
}

/// A TV holds the answer already when the word is heard falsely in it: each lifts its own pause only.
#[tokio::test(start_paused = true)]
async fn a_false_word_does_not_lift_the_pause_of_a_voice_over_the_answer() {
    let rig = answering_at_length(&["и ты ушёл", "Левин.", "Левин."]).await;
    rig.say_in_time([silence(1_200), tv(1_000)].concat()).await;
    assert!(rig.port.paused(), "it waits to know the voice");
    divi(&rig);
    rig.say_in_time(tv(400)).await;
    until_in(&rig, "the word is judged", || !words(&rig).is_empty()).await;
    assert_eq!(words(&rig), other());
    assert!(rig.port.paused(), "the voice is not known yet");
    rig.say_in_time([tv(1_100), silence(900)].concat()).await;
    assert_eq!(overs(&rig), [pair("on", "other")]);
    assert!(!rig.port.paused(), "the answer goes on");
    assert!(stops(&rig).is_empty());
}

/// A false word while the answer is still thought: the turn goes on, and its answer is said once the word is judged.
#[tokio::test(start_paused = true)]
async fn a_false_word_while_it_thinks_does_not_drop_the_answer() {
    let rig = rig(thinking_long("Сейчас пять."), &["который час", "<slowly>Левин.", "Левин."]);
    rig.channel.session(TALK);
    until("the microphone opens", || rig.port.capturing().is_some()).await;
    rig.port.hear(&said(900));
    until_in(&rig, "it thinks and hears on", || {
        rig.channel.view().state == State::Thinking && rig.port.capturing() == Some(true)
    })
    .await;
    // The answer comes at the eighth second, while the check is not back.
    rig.say_in_time(silence(7_200)).await;
    divi(&rig);
    rig.say_in_time(silence(1_200)).await;
    assert!(rig.lines().is_empty() && rig.port.paused(), "the answer does not begin over the check");
    until_in(&rig, "the answer is said to its end", || rig.lines().iter().any(|(_, end, _)| end == "said")).await;
    assert_eq!(spoken(&rig), ["Сейчас пять."]);
    assert_eq!(words(&rig), other());
    assert!(stops(&rig).is_empty(), "the turn went on");
    assert!(!rig.port.paused());
}

/// The last phrase ends as the word comes: the mouth is not left paused for the listening after it.
#[tokio::test(start_paused = true)]
async fn an_answer_that_ends_while_the_word_is_checked_leaves_nothing_paused() {
    for (heard, ends) in [("<slowly>Левин.", State::Quiet), ("<slowly>Эй, Диви", State::Listening)] {
        let rig = answering_at_length(&[heard, "Левин."]).await;
        until("the last line sounds", || spoken(&rig).len() == 12 && rig.lines().len() == 11).await;
        // A sound of the port played already goes to its end whatever the pause.
        tokio::time::sleep(Duration::from_millis(2_000)).await;
        divi(&rig);
        rig.say_in_time(silence(400)).await;
        until_in(&rig, "the word is judged", || !words(&rig).is_empty()).await;
        until_in(&rig, "it is over", || rig.channel.view().state == ends).await;
        assert!(!rig.port.paused(), "{heard}");
    }
}

/// The talk's microphone turned off while a word is checked: no sound comes to check it by, and it opens nothing.
#[tokio::test(start_paused = true)]
async fn a_microphone_turned_off_lets_the_waiting_word_go() {
    let rig = answering_at_length(&["Левин."]).await;
    rig.channel.session(TALK);
    until("the talk stands", || rig.channel.view().session.is_some()).await;
    until_in(&rig, "it listens", || rig.channel.view().state == State::Listening).await;
    rig.hear.texts.lock().unwrap().clear();
    rig.hear.more("расскажи ещё");
    rig.port.hear(&said(900));
    until_in(&rig, "it speaks and listens over itself", || {
        rig.channel.view().state == State::Speaking && rig.port.capturing() == Some(true)
    })
    .await;
    let before = stops(&rig).len();
    divi(&rig);
    until("the answer waits", || rig.port.paused()).await;
    rig.channel.mute_session(true);
    until("the answer goes on", || !rig.port.paused()).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(words(&rig).is_empty(), "no verdict without sound");
    assert_eq!(rig.channel.view().state, State::Speaking);
    assert_eq!(stops(&rig).len(), before, "and nothing stopped the answer");
}
