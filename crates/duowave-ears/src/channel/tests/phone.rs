//! A phone's talk (phone.rs; docs/plans/phone-ear.md, stage 2): the phone's sound streamed in, the channel's view and
//! sounds out as events, the sound fetched and told played, ✕, and the talk moving between the computer and the phone.

use axum::body::{Body, Bytes};
use serde_json::{json, Value};
use tokio_stream::wrappers::UnboundedReceiverStream;

use super::*;
use crate::channel::listen_live::Format;
use crate::channel::phone::{seen, Open, PhoneAt, PhonePort, PhoneTalks};

/// A hub whose phone talks stand on the test's fakes: this «Слух», this Thinking, a voice of 100 ms a phrase.
pub(super) struct Hub {
    pub(super) talks: Arc<PhoneTalks>,
    pub(super) script: Arc<Script>,
    pub(super) hear: Arc<FakeHear>,
    pub(super) course: Arc<Mutex<Vec<crate::course::Event>>>,
    /// The hub computer's own player.
    player: Arc<TestPlayer>,
}

fn hub(script: Script, heard: &[&str]) -> Hub {
    hub_live(script, heard, None)
}

/// A hub of a home that may have a live model (phone_live.rs).
pub(super) fn hub_live(script: Script, heard: &[&str], live: Option<Arc<dyn LiveTalks>>) -> Hub {
    let talks = PhoneTalks::new();
    let script = Arc::new(script);
    let hear = FakeHear::of(heard);
    let course = Arc::new(Mutex::new(Vec::new()));
    let settings = Arc::new(SettingsService::new(Arc::new(Db::memory()), EventBus::new()));
    settings.set(&QUIET_HOURS, &QuietHours { from: 0, to: 0 }, None).unwrap();
    let trips = Arc::new(TestTrips::default());
    let player = Arc::new(TestPlayer::default());
    let (thinking, written, hears, music) = (script.clone(), course.clone(), hear.clone(), player.clone());
    talks.set_build(Arc::new(move |at: PhoneAt| {
        let written = written.clone();
        Ok(Deps {
            port: at.port,
            thinking: thinking.clone(),
            hear: hears.clone(),
            speak: Arc::new(FakeSpeak::default()),
            settings: settings.clone(),
            events: EventBus::new(),
            others: Arc::new(Vec::new),
            names: Arc::new(Vec::new),
            trips: trips.clone(),
            course: Arc::new(move |event| written.lock().unwrap().push(event)),
            says_work: Arc::new(|_: &str| true),
            place: Place { device: at.device, room: None, kind: Kind::Phone, screen: true, speaker: true },
            player: music.clone(),
            home_minute: Arc::new(|| MINUTE),
            own: Some(at.own),
            took: Arc::new(|_| {}),
            turn_model: None,
            voice_model: None,
            live: live.clone(),
        })
    }));
    let written = course.clone();
    talks.set_course(Arc::new(move |event| written.lock().unwrap().push(event)));
    Hub { talks, script, hear, course, player }
}

impl Hub {
    /// The `talk.moved` events: (from, to).
    fn moves(&self) -> Vec<(String, String)> {
        let course = self.course.lock().unwrap();
        course
            .iter()
            .filter(|event| event.kind == crate::course::kinds::TALK_MOVED)
            .map(|event| {
                (event.field("from").unwrap_or_default().to_string(), event.field("to").unwrap_or_default().to_string())
            })
            .collect()
    }
}

/// A phone's talk as the phone sees it: its microphone up, its events down.
pub(super) struct Phone {
    pub(super) ear: String,
    pub(super) mic: mpsc::UnboundedSender<Result<Bytes, std::io::Error>>,
    events: axum::body::BodyDataStream,
    buffer: String,
    /// Every event so far.
    pub(super) seen: Vec<Value>,
    ended: bool,
}

impl Phone {
    async fn open(hub: &Hub, person: &str, device: &str) -> Phone {
        Phone::open_own(hub, person, device, Own { aloud: true, echo: false }).await
    }

    async fn open_own(hub: &Hub, person: &str, device: &str, own: Own) -> Phone {
        Phone::call(hub, person, device, own, None).await.unwrap()
    }

    /// The same from an app that plays a voice piece by piece, in this format. Err: the hub refused.
    pub(super) async fn call(
        hub: &Hub,
        person: &str,
        device: &str,
        own: Own,
        voice: Option<Format>,
    ) -> Result<Phone, String> {
        let (mic, sound) = mpsc::unbounded_channel();
        let open = Open {
            device: device.to_string(),
            person: (person.to_string(), "Аня".to_string()),
            own,
            part: None,
            format: Format::Pcm,
            voice,
        };
        let response = hub.talks.open(open, Body::from_stream(UnboundedReceiverStream::new(sound)))?;
        let mut phone = Phone {
            ear: String::new(),
            mic,
            events: response.into_body().into_data_stream(),
            buffer: String::new(),
            seen: Vec::new(),
            ended: false,
        };
        let first = phone.next().await.expect("the ear's id");
        phone.ear = first["ear"].as_str().expect("the ear's id first").to_string();
        Ok(phone)
    }

    /// The next event; None — the answer ended.
    pub(super) async fn next(&mut self) -> Option<Value> {
        loop {
            if let Some(at) = self.buffer.find('\n') {
                let line: String = self.buffer.drain(..=at).collect();
                let event: Value = serde_json::from_str(line.trim()).expect("one JSON a line");
                self.seen.push(event.clone());
                return Some(event);
            }
            match tokio::time::timeout(Duration::from_secs(120), self.events.next()).await {
                Ok(Some(Ok(bytes))) => self.buffer.push_str(std::str::from_utf8(&bytes).unwrap()),
                Ok(_) => {
                    self.ended = true;
                    return None;
                }
                Err(_) => panic!("no event for two minutes; seen {:?}", self.seen),
            }
        }
    }

    /// Events until one matches.
    pub(super) async fn until(&mut self, what: &str, matches: impl Fn(&Value) -> bool) -> Value {
        while let Some(event) = self.next().await {
            if matches(&event) {
                return event;
            }
        }
        panic!("never: {what}; seen {:?}", self.seen);
    }

    /// As a microphone gives it: 100 ms at a time, in time.
    async fn say_in_time(&self, samples: &[i16]) {
        for frame in samples.chunks(1_600) {
            self.say(frame);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    pub(super) fn say(&self, samples: &[i16]) {
        let bytes: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        // Pieces of odd sizes: a sample may be cut between two.
        for piece in bytes.chunks(3_331) {
            self.mic.send(Ok(Bytes::copy_from_slice(piece))).unwrap();
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_phone_talk_hears_the_phrase_and_the_answer_sounds_on_the_phone() {
    let hub = hub(Script::saying("Сейчас пять часов."), &["который час"]);
    let mut phone = Phone::open(&hub, "u-1", "phone:p1").await;
    assert!(phone.ear.starts_with("e-"));
    phone.until("it listens", |event| event["state"] == "listening").await;
    assert_eq!(hub.talks.talking_on("u-1").as_deref(), Some("phone:p1"));
    phone.say(&said(900));
    phone.until("the phrase", |event| event["phrase"] == "который час").await;
    let phrase = hub.script.phrases().remove(0);
    assert_eq!((phrase.place.kind, phrase.place.device.as_str()), (Kind::Phone, "phone:p1"));
    assert_eq!(phrase.who.person.as_deref(), Some("u-1"), "the phone's person speaks");
    assert!(phrase.hands.is_empty(), "a phone has none of the computer's hands");
    // The answer's sound: 100 ms of the test's voice, fetched as WAV and told played.
    let play = phone.until("the answer's sound", |event| event["play"]["ms"] == 100).await;
    let id = play["play"]["id"].as_str().unwrap().to_string();
    let wav = hub.talks.sound(&phone.ear, "u-1", &id).expect("the sound waits to be fetched");
    assert_eq!(&wav[..4], b"RIFF");
    assert!(hub.talks.sound(&phone.ear, "u-2", &id).is_none(), "another person's ear is not theirs");
    phone.until("the answer's line", |event| event["line"] == "Сейчас пять часов." && event["aloud"] == true).await;
    assert!(hub.talks.played(&phone.ear, "u-1", &id, true));
    // The talk goes on: it listens again by itself.
    phone.until("it listens again", |event| event["state"] == "window" && event["why"] == "session").await;
    assert!(hub.talks.cancel(&phone.ear, "u-1"));
    phone.until("the talk ends", |event| event["end"] == "stopped").await;
    assert_eq!(phone.next().await, None, "the answer ends after `end`");
    until("the talk is gone", || hub.talks.open_talks() == 0).await;
}

/// Said into a phone, «поставь на паузу» reaches the hub computer's player; the phone's own talk makes it no quieter.
#[tokio::test(start_paused = true)]
async fn a_phone_talk_passes_a_hand_to_the_computer_s_player_and_leaves_its_music_as_loud() {
    let (script, pause) = pauses_the_player();
    let hub = hub(script, &["поставь на паузу"]);
    let mut phone = Phone::open(&hub, "u-1", "phone:p1").await;
    phone.until("it listens", |event| event["state"] == "listening").await;
    phone.say(&said(900));
    phone.until("the answer's sound", |event| event["play"]["ms"] == 100).await;
    assert_eq!(*hub.player.hands.lock().unwrap(), [pause]);
    assert!(hub.player.ducked.lock().unwrap().is_empty());
}

/// Ended in words («сбрось звонок»), it is over as by the phone's own «Хватит», not as one that the hub turned off.
#[tokio::test(start_paused = true)]
async fn a_phone_talk_ended_in_words_is_a_stopped_one() {
    let script = Script::answering(|_| {
        let talk = Does::Event(What::Talk { on: false });
        vec![Does::say("Хорошо, больше не слушаю."), talk, Does::end(Outcome::Answered)]
    });
    let hub = hub(script, &["сбрось звонок"]);
    let mut phone = Phone::open(&hub, "u-1", "phone:p1").await;
    phone.until("it listens", |event| event["state"] == "listening").await;
    phone.say(&said(900));
    let end = phone.until("the talk ends", |event| event.get("end").is_some()).await;
    assert_eq!(end["end"], "stopped");
}

/// The phone session's note of 18.12: on a loudspeaker the echo passes for speech, and each time the answer was paused
/// for two seconds. On a phone the sound alone pauses nothing: only words that are not the answer's own stop it.
#[tokio::test(start_paused = true)]
async fn on_a_phone_only_words_stop_the_answer_and_the_phrase_over_it_is_heard_to_its_end() {
    let script = Script::answering(|phrase| {
        if phrase.context.over.is_some() {
            vec![Does::end(Outcome::Dropped)]
        } else {
            vec![Does::say("Жили-были дед и баба."), Does::end(Outcome::Answered)]
        }
    });
    let hub = hub(script, &["расскажи сказку", "жили были дед", "а кто", "такая баба"]);
    let mut phone = Phone::open_own(&hub, "u-1", "phone:p1", Own { aloud: true, echo: true }).await;
    phone.until("it listens", |event| event["state"] == "listening").await;
    phone.say(&said(900));
    // The answer plays: its sound is not told played.
    phone.until("the answer's sound", |event| event.get("play").is_some()).await;
    // The loudspeaker's echo: heard, the answer's own words.
    phone.say_in_time(&[silence(1_200), voice(800), silence(600)].concat()).await;
    // The person: «а кто», a breath, «такая баба».
    phone.say_in_time(&[silence(1_200), voice(800), silence(200), voice(700), silence(2_500)].concat()).await;
    phone.until("the phrase over the answer", |event| event["partial"] == "а кто такая баба").await;
    until("it reaches Thinking", || hub.script.phrases().len() == 2).await;
    assert_eq!(hub.script.phrases()[1].text, "а кто такая баба");
    assert!(!phone.seen.iter().any(|event| event.get("pause").is_some()), "nothing paused: {:?}", phone.seen);
    assert!(phone.seen.iter().any(|event| event.get("hush").is_some()), "the words stopped it: {:?}", phone.seen);
}

/// Stage Б (docs/plans/continuous-talk-b.md, Б1): a phone's talk is a session, so it hears while the hub thinks too;
/// «нет, в Пхукет» stops the turn and goes as one with the phrase it stopped.
#[tokio::test(start_paused = true)]
async fn a_phone_talk_hears_while_the_hub_thinks_and_the_phrase_joins_the_one_it_stops() {
    let script = Script::answering(|phrase| {
        if phrase.context.over.is_some() {
            vec![Does::say("Нашла в Пхукет."), Does::end(Outcome::Answered)]
        } else {
            vec![Does::Pause(Duration::from_secs(8)), Does::say("Нашла в Бангкок."), Does::end(Outcome::Answered)]
        }
    });
    let hub = hub(script, &["найди билеты в бангкок", "нет в пхукет"]);
    let mut phone = Phone::open(&hub, "u-1", "phone:p1").await;
    phone.until("it listens", |event| event["state"] == "listening").await;
    phone.say(&said(1_200));
    phone.until("it thinks", |event| event["state"] == "thinking").await;
    phone.say_in_time(&[silence(1_200), voice(900), silence(2_500)].concat()).await;
    until("the joined phrase reaches Thinking", || hub.script.phrases().len() == 2).await;
    let phrases = hub.script.phrases();
    assert_eq!(phrases[1].text, "найди билеты в бангкок нет в пхукет");
    assert_eq!(phrases[1].context.over.as_deref(), Some(phrases[0].turn.as_str()));
    phone.until("the answer's line", |event| event["line"] == "Нашла в Пхукет.").await;
    assert!(!phone.seen.iter().any(|event| event["line"] == "Нашла в Бангкок."), "the stopped turn says nothing");
}

#[tokio::test(start_paused = true)]
async fn the_phone_ending_its_sound_ends_the_talk_with_nothing_said() {
    let hub = hub(Script::saying("Да."), &[]);
    let mut phone = Phone::open(&hub, "u-1", "phone:p1").await;
    phone.until("it listens", |event| event["state"] == "listening").await;
    // The phone's microphone ends: the body's end.
    phone.mic = mpsc::unbounded_channel().0;
    while phone.next().await.is_some() {}
    assert!(!phone.seen.iter().any(|event| event.get("end").is_some()), "the phone ended it: {:?}", phone.seen);
    until("the talk is gone", || hub.talks.open_talks() == 0).await;
}

/// A line gone without a word (the phone session's note of 18.12): the body neither ends nor breaks, no sound comes.
#[tokio::test(start_paused = true)]
async fn a_phone_that_sends_nothing_for_ten_seconds_is_gone() {
    let hub = hub(Script::saying("Да."), &[]);
    let mut phone = Phone::open(&hub, "u-1", "phone:p1").await;
    phone.until("it listens", |event| event["state"] == "listening").await;
    let silent = tokio::time::Instant::now();
    while phone.next().await.is_some() {}
    assert!(silent.elapsed() >= Duration::from_secs(10), "not before ten seconds: {:?}", silent.elapsed());
    assert!(!phone.seen.iter().any(|event| event.get("end").is_some()), "nobody to tell: {:?}", phone.seen);
    until("the talk is gone", || hub.talks.open_talks() == 0).await;
    drop(phone.mic);
}

#[tokio::test(start_paused = true)]
async fn a_phone_talk_silences_the_persons_computer_and_its_key_takes_the_talk_back() {
    let hub = hub(Script::saying("Да."), &["открой почту"]);
    let computer = rig(Script::saying("Да."), &[]);
    computer.channel.set_person("u-1", "Аня");
    let channel = computer.channel.clone();
    hub.talks.set_computer(Arc::new(move || Some(channel.clone())));
    computer.channel.session("touch");
    until("the computer listens", || computer.port.capturing().is_some()).await;
    let mut phone = Phone::open(&hub, "u-1", "phone:p1").await;
    until("the computer's session ends", || computer.channel.view().session.is_none()).await;
    assert!(computer.sessions().contains(&("ended".to_string(), "moved".to_string())), "{:?}", computer.sessions());
    assert_eq!(hub.moves(), [("computer".to_string(), "phone:p1".to_string())]);
    assert_eq!(hub.talks.computer_notices_to().as_deref(), Some("phone:p1"), "the computer's «Готово» goes there");
    // The talk moved whole (the owner's check 58 of 18.12): the screen's session goes on on the phone.
    phone.until("the phone listens", |event| event["state"] == "listening").await;
    phone.say(&said(900));
    phone.until("the phrase", |event| event["phrase"] == "открой почту").await;
    assert_eq!(hub.script.phrases()[0].to.part.as_deref(), Some("touch"), "the phrase goes to the screen");
    // The computer's key: the phone's talk ends.
    hub.talks.took_on_computer(Some("u-1"));
    phone.until("the phone's talk ends", |event| event["end"] == "moved").await;
    until("the talk is gone", || hub.talks.open_talks() == 0).await;
    assert_eq!(hub.talks.computer_notices_to(), None);
    assert_eq!(hub.moves()[1], ("phone:p1".to_string(), "computer".to_string()));
}

#[tokio::test(start_paused = true)]
async fn another_persons_phone_leaves_the_computer_and_a_second_phone_takes_the_talk() {
    let hub = hub(Script::saying("Да."), &[]);
    let computer = rig(Script::saying("Да."), &[]);
    computer.channel.set_person("u-1", "Аня");
    let channel = computer.channel.clone();
    hub.talks.set_computer(Arc::new(move || Some(channel.clone())));
    computer.channel.session("touch");
    until("the computer listens", || computer.port.capturing().is_some()).await;
    let mut other = Phone::open(&hub, "u-2", "phone:p2").await;
    other.until("it listens", |event| event["state"] == "listening").await;
    assert!(computer.channel.view().session.is_some(), "another person's phone leaves the computer as it is");
    // The same person's second phone: the first one's talk moves to it.
    let mut first = Phone::open(&hub, "u-2", "phone:p3").await;
    other.until("the first phone's talk ends", |event| event["end"] == "moved").await;
    first.until("the second listens", |event| event["state"] == "listening").await;
    assert_eq!(hub.talks.talking_on("u-2").as_deref(), Some("phone:p3"));
    assert_eq!(hub.moves(), [("phone:p2".to_string(), "phone:p3".to_string())]);
}

#[test]
fn the_view_goes_to_the_phone_as_events() {
    let last = View::default();
    let listening = View { state: State::Listening, heard: Some("который".into()), ..View::default() };
    assert_eq!(seen(&last, &listening), [json!({ "state": "listening" }), json!({ "partial": "который" })]);
    let window = View { state: State::Window, why: Some("question".into()), ..View::default() };
    assert_eq!(seen(&listening, &window), [json!({ "state": "window", "why": "question" })]);
    let thinking = View { state: State::Thinking, phrase: Some("который час".into()), ..View::default() };
    assert_eq!(seen(&window, &thinking)[1], json!({ "phrase": "который час" }));
    // Lines shown and not said grow: only the new one goes.
    let shown = View { shown: Some("Открываю почту.".into()), ..thinking.clone() };
    let more = View { shown: Some("Открываю почту. Готово.".into()), ..thinking.clone() };
    assert_eq!(seen(&thinking, &shown), [json!({ "line": "Открываю почту.", "aloud": false })]);
    assert_eq!(seen(&shown, &more), [json!({ "line": "Готово.", "aloud": false })]);
    let saying = View {
        state: State::Speaking,
        saying: Some("Сейчас пять.".into()),
        went: Some("added".into()),
        ..more.clone()
    };
    assert_eq!(
        seen(&more, &saying),
        [json!({ "state": "speaking" }), json!({ "went": "added" }), json!({ "line": "Сейчас пять.", "aloud": true })]
    );
    assert!(seen(&saying, &saying).is_empty(), "nothing changed, nothing goes");
}

#[tokio::test(start_paused = true)]
async fn the_phones_port_cuts_its_sound_into_frames_and_plays_by_the_phones_word() {
    let (out, mut events) = mpsc::unbounded_channel();
    let port = PhonePort::new(out, true, None);
    assert_eq!(port.echo(), crate::ear::port::Echo::System);
    // The phone fetches its sound over the network first: the channel waits longer than for the computer's.
    assert_eq!(port.play_grace(), Duration::from_secs(10));
    port.heard(&[1; 500]);
    let mut frames = port.start_capture(true).unwrap();
    port.heard(&[2; 500]);
    port.heard(&[3; 500]);
    let first = frames.recv().await.unwrap();
    assert_eq!((first.len(), first[0]), (320, 2), "what came before the capture is not heard");
    assert_eq!(frames.recv().await.unwrap().len(), 320);
    port.stop_capture();
    // A sound is told played, cut, or counts as played once its length and ten seconds are over.
    let played = tokio::spawn(port.play(vec![1; 1600], 16_000));
    let id = events.recv().await.unwrap()["play"]["id"].as_str().unwrap().to_string();
    assert!(port.fetch(&id).is_some());
    port.stop_playing();
    assert!(!played.await.unwrap(), "a hush cuts it");
    assert_eq!(events.recv().await.unwrap(), json!({ "hush": true }));
    assert!(!port.fetch(&id).is_some(), "a cut sound is gone");
    let never_told = port.play(vec![1; 1600], 16_000);
    assert!(never_told.await, "the phone that never tells: played after its length and ten seconds");
}

/// 31.12.2026: in the owner's Bluetooth headphones the end of «слушаю» never came to the app's player, and the answer
/// behind it was not heard.
#[tokio::test(start_paused = true)]
async fn a_short_sound_stuck_on_the_phone_is_dropped_and_the_answer_behind_it_goes_down_again() {
    let (out, mut events) = mpsc::unbounded_channel();
    let port = PhonePort::new(out, true, None);
    let id_of = |event: Value| event["play"]["id"].as_str().expect("a sound to play").to_string();
    let began = tokio::time::Instant::now();
    let tone = tokio::spawn(port.tone(vec![1; 1600], 16_000));
    let answer = tokio::spawn(port.play(vec![2; 16_000], 16_000));
    let (stuck, behind) = (id_of(events.recv().await.unwrap()), id_of(events.recv().await.unwrap()));
    assert!(port.fetch(&stuck).is_some() && port.fetch(&behind).is_some());
    // The tone's length and three seconds: the phone is told to drop what it has, and the answer comes by a new id.
    assert_eq!(events.recv().await.unwrap(), json!({ "hush": true }));
    assert_eq!(began.elapsed().as_millis(), 3_100);
    let again = events.recv().await.unwrap();
    assert_eq!(again["play"]["ms"], 1_000);
    let again = id_of(again);
    assert!(again != behind && port.fetch(&again).is_some());
    assert!(!tone.await.unwrap(), "the tone was not played to its end");
    // What the phone says of the sounds it dropped is of nothing, and the answer goes on waiting for its own end.
    assert!(!port.played(&behind, false) && !port.played(&stuck, false));
    assert!(!answer.is_finished());
    assert!(port.played(&again, true));
    assert!(answer.await.unwrap(), "the answer was heard");
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert!(events.try_recv().is_err(), "nothing more goes down");
}

#[tokio::test(start_paused = true)]
async fn a_short_sound_that_waits_its_turn_or_was_not_fetched_yet_is_not_stuck() {
    let (out, mut events) = mpsc::unbounded_channel();
    let port = PhonePort::new(out, true, None);
    let id_of = |event: Value| event["play"]["id"].as_str().expect("a sound to play").to_string();
    // Eight seconds of an answer stand before the tone.
    let answer = tokio::spawn(port.play(vec![1; 128_000], 16_000));
    let tone = tokio::spawn(port.tone(vec![2; 1600], 16_000));
    let (first, second) = (id_of(events.recv().await.unwrap()), id_of(events.recv().await.unwrap()));
    assert!(port.fetch(&first).is_some() && port.fetch(&second).is_some());
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(events.try_recv().is_err(), "the answer still sounds");
    assert!(port.played(&first, true) && answer.await.unwrap());
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(port.played(&second, true) && tone.await.unwrap(), "the tone came to its end");
    // Over a slow network the phone may still be fetching it.
    let tone = tokio::spawn(port.tone(vec![3; 1600], 16_000));
    let slow = id_of(events.recv().await.unwrap());
    tokio::time::sleep(Duration::from_secs(9)).await;
    assert!(events.try_recv().is_err() && port.fetch(&slow).is_some());
    assert!(port.played(&slow, true) && tone.await.unwrap());
}
