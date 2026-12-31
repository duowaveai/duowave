//! A live talk on a phone (docs/plans/phone-live-voice.md): the model's voice goes down piece by piece, and the hub goes
//! by the phone's word of where that voice is.

use axum::body::Bytes;
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;

use super::live::{FakeLive, Model, NO_MONEY};
use super::phone::{hub_live, Hub, Phone};
use super::*;
use crate::channel::listen_live::Format;
use crate::channel::phone::PhonePort;
use crate::speech::audio::opus::Decoder;
use crate::speech::audio::opus_frames::LengthPrefixed;
use crate::speech::services::live::{Event as Line, Exchange, Request, VOICE_RATE};

pub(super) const ALOUD: Own = Own { aloud: true, echo: true };

/// A phone's call with the home's live model, in a room that is never without a sound.
pub(super) struct Call {
    pub(super) hub: Hub,
    live: Arc<FakeLive>,
    pub(super) phone: Phone,
    format: Format,
    pub(super) room: tokio::task::JoinHandle<()>,
}

impl Drop for Call {
    fn drop(&mut self) {
        self.room.abort();
    }
}

impl Call {
    async fn begins(script: Script, heard: &[&str], own: Own) -> Call {
        let live = Arc::<FakeLive>::default();
        let hub = hub_live(script, heard, Some(live.clone()));
        Call::on(hub, live, own, Format::Pcm).await
    }

    /// The call opens, and the model hears.
    pub(super) async fn on(hub: Hub, live: Arc<FakeLive>, own: Own, format: Format) -> Call {
        let mut phone = Phone::call(&hub, "u-1", "phone:p1", own, Some(format)).await.unwrap();
        let mic = phone.mic.clone();
        let room = tokio::spawn(async move {
            while mic.send(Ok(Bytes::from(vec![0; 3_200]))).is_ok() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
        let gemini = json!({ "live": { "service": "gemini", "title": "Gemini" } });
        phone.until("a live model has the call", |event| *event == gemini).await;
        let call = Call { hub, live, phone, format, room };
        call.model().tell(Line::Ready);
        // The call's start sounds.
        tokio::time::sleep(Duration::from_secs(1)).await;
        call
    }

    pub(super) fn model(&self) -> Arc<Model> {
        self.live.talks.lock().unwrap().last().expect("a talk with the model").clone()
    }

    pub(super) fn tells(&self, at: u64, sounds: bool) {
        assert!(self.hub.talks.voice_at(&self.phone.ear, "u-1", Duration::from_millis(at), sounds));
    }

    /// The model asks this and gets DuoWave's answer.
    async fn asks(&self, words: &str) {
        let model = self.model();
        model.asks("a1", words);
        until("the answer goes to the model", || model.answered("a1")).await;
    }

    /// The live voice as it came, up to this much of it in ms: where each piece stands and how long it is.
    pub(super) async fn voice(&mut self, ms: u64) -> Vec<(u64, u64)> {
        let mut pieces = Vec::new();
        while pieces.last().is_none_or(|(at, long)| at + long < ms) {
            let event = self.phone.until("the live voice", |event| event.get("voice").is_some()).await;
            pieces.push((event["voice"]["at"].as_u64().unwrap(), self.long(&event)));
        }
        pieces
    }

    /// How long a piece of the live voice is, in ms.
    pub(super) fn long(&self, event: &Value) -> u64 {
        let sound = sound(event);
        match self.format {
            Format::Pcm => sound.len() as u64 / 48,
            Format::Opus => 20 * LengthPrefixed::new().push(&sound).unwrap().len() as u64,
        }
    }

    pub(super) async fn state(&mut self, state: &str) {
        self.phone.until(state, |event| event["state"] == state).await;
    }

    /// The model says this by itself in answer to `words`, as the line tells it.
    pub(super) fn answers(&self, says: &str, words: &str) {
        self.model().tell(Line::Says(says.to_string()));
        self.model().tell(Line::SoFar(exchange(words, says)));
    }

    /// What the phone was told for its screen, in order.
    fn words(&self) -> Vec<Value> {
        let shown = |event: &&Value| ["partial", "said", "phrase", "line"].iter().any(|key| event.get(key).is_some());
        self.phone.seen.iter().filter(shown).cloned().collect()
    }
}

pub(super) fn exchange(person: &str, answer: &str) -> Exchange {
    Exchange { person: person.into(), answer: answer.into() }
}

pub(super) fn sound(event: &Value) -> Vec<u8> {
    STANDARD.decode(event["voice"]["sound"].as_str().unwrap()).unwrap()
}

fn lines(seen: &[Value]) -> Vec<&str> {
    seen.iter().filter_map(|event| event["line"].as_str()).collect()
}

#[tokio::test(start_paused = true)]
async fn a_phones_call_is_the_home_s_live_models_and_its_voice_comes_piece_by_piece() {
    let mut call = Call::begins(Script::saying("Свет включён."), &[], ALOUD).await;
    let model = call.model();
    call.phone.say(&voice(600));
    call.asks("Включи свет").await;
    call.phone.until("the phrase", |event| event["phrase"] == "Включи свет").await;
    let phrase = call.hub.script.phrases().remove(0);
    assert_eq!((phrase.place.kind, phrase.place.device.as_str()), (Kind::Phone, "phone:p1"));
    assert_eq!(phrase.context.from, Some("nobody"), "a model stands between: never a yes to anything dangerous");
    assert!(model.heard_ms() >= 500, "the microphone goes to the model");
    let whole: Vec<(u64, u64)> = (0..8).map(|at| (at * 200, if at < 7 { 200 } else { 100 })).collect();
    model.says("Включил свет.", 1_500);
    assert_eq!(call.voice(1_500).await, whole, "0.2 s at most, one right after another");
    // Away from home it begins to sound later. The answer is over when the phone has said it, not by the hub's clock.
    tokio::time::sleep(Duration::from_secs(2)).await;
    call.tells(0, true);
    let began = Instant::now();
    call.state("listening").await;
    let took = began.elapsed();
    assert!(took >= Duration::from_millis(1_400) && took < Duration::from_secs(3), "said to its end: {took:?}");
    assert_eq!(lines(&call.phone.seen), ["Включил свет."], "in the words the model says");
    assert!(!call.phone.seen.iter().any(|event| event["line"] == "Свет включён."));
    // The next reply goes on from there, whatever was silent between them.
    model.says("Что-нибудь ещё?", 400);
    assert_eq!(call.voice(1_900).await, [(1_500, 200), (1_700, 200)]);
}

/// What the model answers by itself: the person's words are a line of theirs, and every sentence of the model's is one
/// after it. Its last words are often without a full stop.
#[tokio::test(start_paused = true)]
async fn a_word_the_model_answers_by_itself_is_a_line_before_its_answer() {
    let mut call = Call::begins(Script::saying("—"), &[], ALOUD).await;
    call.phone.seen.clear();
    let model = call.model();
    model.hears("Как");
    model.hears(" дела?");
    tokio::time::sleep(Duration::from_millis(400)).await;
    model.sounds(2_000);
    for words in ["Хорошо, спасибо.", " А у вас?", " Рассказывайте"] {
        call.answers(words, "Как дела?");
    }
    call.voice(2_000).await;
    call.tells(0, true);
    call.phone.until("the last line", |event| event["line"] == "Рассказывайте").await;
    let talk = [
        json!({ "partial": "Как" }),
        json!({ "partial": "Как дела?" }),
        json!({ "said": "Как дела?" }),
        json!({ "line": "Хорошо, спасибо.", "aloud": true }),
        json!({ "line": "А у вас?", "aloud": true }),
        json!({ "line": "Рассказывайте", "aloud": true }),
    ];
    assert_eq!(call.words(), talk);
    // It is over: the home remembers it, and nothing of it comes twice.
    model.tell(Line::Aside(exchange("Как дела?", "Хорошо, спасибо. А у вас? Рассказывайте")));
    call.state("listening").await;
    model.hears("Да");
    call.phone.until("the next phrase", |event| event["partial"] == "Да").await;
    assert_eq!(call.words()[6..], [json!({ "partial": "Да" })]);
}

/// The service writes the person's words down after the model has begun to answer them. The hub waits for them, a second
/// at most; the voice waits for nothing.
#[tokio::test(start_paused = true)]
async fn words_written_down_late_are_still_before_their_answer() {
    let mut call = Call::begins(Script::saying("—"), &[], ALOUD).await;
    call.phone.seen.clear();
    let model = call.model();
    model.says("Хорошо.", 1_500);
    call.voice(1_500).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    model.hears("Как");
    tokio::time::sleep(Duration::from_millis(200)).await;
    model.hears(" дела?");
    model.tell(Line::SoFar(exchange("Как дела?", "Хорошо.")));
    call.phone.until("the answer", |event| event["line"] == "Хорошо.").await;
    let words = call.words();
    assert_eq!(words[words.len() - 2..], [json!({ "said": "Как дела?" }), json!({ "line": "Хорошо.", "aloud": true })]);

    // None at all: the model speaks first, and its words are held back no longer than that.
    let mut call = Call::begins(Script::saying("—"), &[], ALOUD).await;
    let began = Instant::now();
    call.model().says("Я тут.", 3_000);
    call.phone.until("its words", |event| event["line"] == "Я тут.").await;
    assert_eq!(began.elapsed().as_millis() / 100, 10);
}

/// «One moment», and then it asks DuoWave: the line is on the screen already. What the person added since is a line.
#[tokio::test(start_paused = true)]
async fn the_same_words_are_never_a_line_twice() {
    for (added, phrases) in [("", vec![]), (" в Москве", vec!["в Москве"])] {
        let mut call = Call::begins(Script::saying("Будет солнечно."), &[], ALOUD).await;
        call.phone.seen.clear();
        let model = call.model();
        model.hears("Какая завтра погода");
        tokio::time::sleep(Duration::from_millis(400)).await;
        model.sounds(800);
        call.answers("Секунду.", "Какая завтра погода");
        call.phone.until("its own word", |event| event["line"] == "Секунду.").await;
        model.hears(added);
        let words = format!("Какая завтра погода{added}");
        model.tell(Line::Asks(Request { id: "a1".into(), words: words.clone(), reading: None }));
        until("the answer goes to the model", || model.answered("a1")).await;
        model.says(" Завтра солнечно.", 900);
        call.phone.until("the answer", |event| event["line"] == "Завтра солнечно.").await;
        assert_eq!(call.hub.script.phrases()[0].text, words, "DuoWave has all of it");
        let line = |key: &str| -> Vec<String> {
            let of = |event: &Value| event[key].as_str().map(str::to_string);
            call.phone.seen.iter().filter_map(of).collect()
        };
        assert_eq!(line("said"), ["Какая завтра погода"]);
        assert_eq!(line("phrase"), phrases);
        assert_eq!(line("line"), ["Секунду.", "Завтра солнечно."]);
        assert!(!line("partial").contains(&String::new()), "nothing of it came to nothing");
    }
}

/// A television, or people among themselves: nobody answers, and the words leave the screen.
#[tokio::test(start_paused = true)]
async fn words_that_came_to_nothing_leave_the_phones_screen() {
    let mut call = Call::begins(Script::saying("—"), &[], ALOUD).await;
    call.phone.seen.clear();
    call.model().hears("И о погоде");
    call.phone.until("they go", |event| event["partial"] == "").await;
    assert_eq!(call.words(), [json!({ "partial": "И о погоде" }), json!({ "partial": "" })]);
}

/// The app has fallen silent by itself and drops what comes until the hub's word: the word comes whatever the hub thinks.
#[tokio::test(start_paused = true)]
async fn a_press_is_always_answered_with_a_hush() {
    let hush = json!({ "hush": true });
    let mut call = Call::begins(Script::saying("—"), &[], ALOUD).await;
    call.phone.seen.clear();
    assert!(call.hub.talks.press(&call.phone.ear, "u-1"));
    call.phone.until("a hush while it listens", |event| *event == hush).await;
    // Over an answer: what comes after the last hush is to be heard.
    let model = call.model();
    model.says("Жил да был на свете кот.", 5_000);
    call.voice(5_000).await;
    call.state("speaking").await;
    call.tells(0, true);
    call.phone.seen.clear();
    assert!(call.hub.talks.press(&call.phone.ear, "u-1"));
    call.state("listening").await;
    assert_eq!(call.phone.seen[0], hush, "first of all");
    assert!(model.hushed());
    tokio::time::sleep(Duration::from_secs(1)).await;
    model.says("Слушаю.", 400);
    assert_eq!(call.voice(5_400).await[0].0, 5_000);
    let last = call.phone.seen.iter().rposition(|event| *event == hush).unwrap();
    let next = call.phone.seen.iter().position(|event| event.get("voice").is_some()).unwrap();
    assert!(last < next, "{:?}", call.phone.seen);

    // The usual ear of the same app: its «слушаю» is not cut by the stop of the answer the press was over.
    let hub = hub_live(Script::saying("Жил да был на свете кот, и звали его Мурзик."), &["расскажи сказку"], None);
    let mut phone = Phone::call(&hub, "u-1", "phone:p1", ALOUD, Some(Format::Pcm)).await.unwrap();
    phone.until("it listens", |event| event["state"] == "listening").await;
    phone.say(&said(900));
    phone.until("the answer", |event| event.get("line").is_some()).await;
    phone.seen.clear();
    assert!(hub.talks.press(&phone.ear, "u-1"));
    phone.until("it listens again", |event| event["state"] == "listening").await;
    assert_eq!(phone.seen[0], hush);
    let last = |is: &dyn Fn(&Value) -> bool| phone.seen.iter().rposition(is);
    let (cut, tone) = (last(&|event| *event == hush), last(&|event| event.get("play").is_some()));
    assert!(tone.is_some() && cut < tone, "{:?}", phone.seen);

    // An app that plays no running voice waits for no such word.
    let hub = hub_live(Script::saying("—"), &["да"], None);
    let mut phone = Phone::call(&hub, "u-1", "phone:p1", ALOUD, None).await.unwrap();
    phone.until("it listens", |event| event["state"] == "listening").await;
    assert!(hub.talks.press(&phone.ear, "u-1"));
    phone.say(&said(900));
    phone.until("the phrase", |event| event["phrase"] == "да").await;
    assert!(!phone.seen.contains(&hush));
}

/// The model's words come beside its sound, some of them ahead of it. Those of an answer that was cut are nobody's, and
/// the next answer is on the screen from its first word.
#[tokio::test(start_paused = true)]
async fn the_answer_after_a_cut_one_is_shown_from_its_first_word() {
    for pressed in [true, false] {
        let mut call = Call::begins(Script::saying("—"), &[], ALOUD).await;
        let model = call.model();
        model.says("Жил да был на свете кот.", 8_000);
        call.voice(8_000).await;
        call.tells(0, true);
        tokio::time::sleep(Duration::from_secs(2)).await;
        if pressed {
            assert!(call.hub.talks.press(&call.phone.ear, "u-1"));
        } else {
            model.hears("А про собаку");
        }
        call.state("listening").await;
        call.phone.seen.clear();
        model.says("И звали его Мурзик.", 200);
        tokio::time::sleep(Duration::from_millis(500)).await;
        model.tell(Line::Says("Жила ".into()));
        tokio::time::sleep(Duration::from_millis(500)).await;
        model.says("да была собака.", 600);
        call.phone.until("the next answer", |event| event.get("line").is_some()).await;
        assert_eq!(lines(&call.phone.seen), ["Жила да была собака."], "pressed: {pressed}");
    }
}

/// It tells nothing of an answer: ten seconds after that could have ended the hub goes on, and the phone is told to play
/// none of it later. Nor does a silence in the middle end it sooner.
#[tokio::test(start_paused = true)]
async fn a_phone_that_tells_nothing_of_the_voice_is_waited_for_ten_seconds_more() {
    let mut call = Call::begins(Script::saying("Свет включён."), &[], ALOUD).await;
    call.asks("Включи свет").await;
    let began = Instant::now();
    call.model().says("Включил свет.", 1_500);
    call.state("speaking").await;
    call.phone.seen.clear();
    call.state("listening").await;
    let took = began.elapsed();
    assert!(took >= Duration::from_secs(11) && took < Duration::from_secs(13), "{took:?}");
    assert_eq!(call.phone.seen.iter().filter(|event| event["hush"] == true).count(), 1);

    let mut call = Call::begins(Script::saying("—"), &[], ALOUD).await;
    call.model().says("Жил да был на свете кот.", 20_000);
    call.voice(20_000).await;
    call.phone.seen.clear();
    call.tells(0, true);
    tokio::time::sleep(Duration::from_secs(5)).await;
    // Another call rings on the phone, and it goes on from there afterwards.
    call.tells(5_000, false);
    tokio::time::sleep(Duration::from_secs(20)).await;
    call.tells(5_000, true);
    let went_on = Instant::now();
    call.state("listening").await;
    assert_eq!(went_on.elapsed().as_secs(), 15, "to its end");
    assert!(!call.phone.seen.iter().any(|event| event["hush"] == true));
}

/// How much of an answer was heard is the phone's to say: it began to sound four seconds after the hub sent it.
#[tokio::test(start_paused = true)]
async fn an_answer_spoken_over_on_a_phone_was_heard_as_far_as_it_sounded_there() {
    const LINES: [&str; 2] = ["Завтра с утра дождь.", "Днём обещают солнце."];
    for (sounded, heard) in [(3, 0), (7, 20)] {
        let script = Script::answering(|_| {
            let mut does: Vec<Does> = LINES.iter().map(|line| Does::say(line)).collect();
            does.push(Does::end(Outcome::Answered));
            does
        });
        let mut call = Call::begins(script, &[], ALOUD).await;
        let model = call.model();
        call.asks("Какая завтра погода").await;
        model.says(&LINES.join(" "), 10_000);
        call.voice(10_000).await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        call.tells(0, true);
        tokio::time::sleep(Duration::from_secs(sounded)).await;
        model.hears("А в субботу что");
        call.phone.until("the voice is dropped", |event| event["hush"] == true).await;
        call.state("listening").await;
        let turn = call.hub.script.phrases()[0].turn.clone();
        let stopped = |told: &Told| match told {
            Told::Stop { turn: of, heard: Some(heard), .. } if *of == turn => heard.chars,
            _ => None,
        };
        let stopped: Vec<u64> = call.hub.script.news().iter().filter_map(|news| stopped(&news.what)).collect();
        assert_eq!(stopped, [heard], "after {sounded} s of it on the phone");
        // What the phone told before it heard of the hush is of the voice that was dropped.
        call.tells(6_000, true);
        call.tells(6_500, false);
        tokio::time::sleep(Duration::from_secs(1)).await;
        model.says("В субботу тепло.", 600);
        assert_eq!(call.voice(10_600).await[0].0, 10_000, "it goes on after what was dropped");
        call.state("speaking").await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        call.tells(10_000, true);
        let began = Instant::now();
        call.state("listening").await;
        assert!(began.elapsed() >= Duration::from_millis(500), "it was waited for: {:?}", began.elapsed());
    }
}

/// A phone whose loudspeaker is heard by its own microphone: the model hears silence while it speaks.
#[tokio::test(start_paused = true)]
async fn a_phone_without_echo_cancelling_gives_the_model_silence_while_it_speaks() {
    let mut call = Call::begins(Script::saying("—"), &[], Own { aloud: true, echo: false }).await;
    let model = call.model();
    model.says("Жил да был на свете кот.", 3_000);
    call.voice(3_000).await;
    call.tells(0, true);
    call.phone.say(&voice(1_000));
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(model.heard_ms(), 0, "not itself");
    call.state("listening").await;
    call.phone.say(&voice(1_000));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(model.heard_ms() >= 900, "the person: {}", model.heard_ms());
}

#[tokio::test(start_paused = true)]
async fn an_app_that_plays_no_running_voice_talks_as_before() {
    let live = Arc::<FakeLive>::default();
    let hub = hub_live(Script::saying("Сейчас пять часов."), &["который час"], Some(live.clone()));
    let mut phone = Phone::call(&hub, "u-1", "phone:p1", ALOUD, None).await.unwrap();
    phone.until("it listens", |event| event["state"] == "listening").await;
    phone.say(&said(900));
    phone.until("the answer's sound", |event| event.get("play").is_some()).await;
    assert!(live.talks.lock().unwrap().is_empty());
    assert!(!phone.seen.iter().any(|event| event.get("live").is_some()), "{:?}", phone.seen);
    // Nor does one that only shows the answers.
    let quiet = Own { aloud: false, echo: true };
    let mut phone = Phone::call(&hub, "u-2", "phone:p2", quiet, Some(Format::Opus)).await.unwrap();
    phone.until("it listens", |event| event["state"] == "listening").await;
    assert!(live.talks.lock().unwrap().is_empty());
}

/// The call goes on with the usual ear and voice. A home that has none: it ends, and the phone knows why.
#[tokio::test(start_paused = true)]
async fn a_line_that_breaks_is_told_to_the_phone_with_its_cause() {
    let broke = json!({ "problem": "live", "why": NO_MONEY });
    let mut call = Call::begins(Script::saying("Сейчас пять часов."), &["который час"], ALOUD).await;
    call.model().tell(Line::Over("429 insufficient_quota".into()));
    call.phone.until("why it broke", |event| *event == broke).await;
    assert!(call.phone.seen.contains(&json!({ "live": null })));
    call.room.abort();
    call.phone.say(&said(900));
    call.phone.until("our own ear hears", |event| event["phrase"] == "который час").await;
    call.phone.until("our own voice answers", |event| event.get("play").is_some()).await;

    let live = Arc::<FakeLive>::default();
    let hub = hub_live(Script::saying("—"), &[], Some(live.clone()));
    hub.hear.deaf.store(true, std::sync::atomic::Ordering::Relaxed);
    let refused = Phone::call(&hub, "u-1", "phone:p1", ALOUD, None).await.err();
    assert_eq!(refused, Some(crate::tr!(services::hearing_is_off)), "nobody hears an older app there");
    let mut call = Call::on(hub, live, ALOUD, Format::Pcm).await;
    call.model().tell(Line::Over("429 insufficient_quota".into()));
    let end = call.phone.until("the call ends", |event| event.get("end").is_some()).await;
    assert_eq!(end["end"], "off");
    assert!(call.phone.seen.contains(&broke), "{:?}", call.phone.seen);
}

/// The packets are 20 ms each at 24 kHz, whole ones only: an end shorter than that waits for more.
#[tokio::test(start_paused = true)]
async fn the_live_voice_goes_down_as_opus() {
    let (out, mut events) = mpsc::unbounded_channel();
    let port = PhonePort::new(out, true, Some(Format::Opus));
    assert!(port.plays_on() && port.gathers().is_zero());
    let ms = |ms: usize| vec![4_000; ms * VOICE_RATE as usize / 1_000];
    drop(port.play_on(ms(250), VOICE_RATE));
    assert!(port.play_on(ms(5), VOICE_RATE).await, "nothing whole yet: nothing to wait for");
    drop(port.play_on(ms(30), VOICE_RATE));
    let mut decoder = Decoder::new(VOICE_RATE, 1).unwrap();
    let mut got = Vec::new();
    while let Ok(event) = events.try_recv() {
        let packets = LengthPrefixed::new().push(&sound(&event)).unwrap();
        let samples: usize = packets.iter().map(|packet| decoder.decode(packet).unwrap().len()).sum();
        got.push((event["voice"]["at"].as_u64().unwrap(), samples / 24));
    }
    assert_eq!(got, [(0, 200), (200, 40), (240, 40)], "285 ms of it, 280 in whole packets");
    assert_eq!(port.unheard(), Some(Duration::from_millis(280)));
}

/// The queue ran dry on the way and went on: a piece is over when the phone's place passes its end.
#[tokio::test(start_paused = true)]
async fn a_piece_is_over_when_the_phones_place_passes_its_end() {
    let (out, _events) = mpsc::unbounded_channel();
    let port = PhonePort::new(out, true, Some(Format::Pcm));
    let second = vec![4_000; VOICE_RATE as usize];
    let first = tokio::spawn(port.play_on(second.clone(), VOICE_RATE));
    let next = tokio::spawn(port.play_on(second.clone(), VOICE_RATE));
    let ms = Duration::from_millis;
    port.voice_at(ms(0), true);
    tokio::time::sleep(ms(600)).await;
    assert_eq!(port.unheard(), Some(ms(1_400)));
    port.voice_at(ms(600), false);
    tokio::time::sleep(ms(5_000)).await;
    assert_eq!((first.is_finished(), port.unheard()), (false, Some(ms(1_400))), "it waits where it stopped");
    port.voice_at(ms(600), true);
    let went_on = Instant::now();
    assert!(first.await.unwrap());
    assert_eq!(went_on.elapsed().as_millis() / 10, 40);
    // Its player's clock is a little behind ours when all of it has sounded.
    port.voice_at(ms(1_960), false);
    assert!(next.await.unwrap());
    // The next answer comes before its word that the last one has ended.
    port.voice_at(ms(1_960), true);
    tokio::time::sleep(ms(3_000)).await;
    let late = tokio::spawn(port.play_on(second.clone(), VOICE_RATE));
    tokio::time::sleep(ms(300)).await;
    assert_eq!((late.is_finished(), port.unheard()), (false, Some(ms(700))), "it began with this answer");
    port.voice_at(ms(2_000), true);
    let began = Instant::now();
    assert!(late.await.unwrap());
    assert_eq!(began.elapsed().as_millis() / 10, 100);
    let cut = tokio::spawn(port.play_on(second, VOICE_RATE));
    port.stop_playing();
    assert!(!cut.await.unwrap(), "a hush cuts it");
    assert_eq!(port.unheard(), Some(ms(0)), "what was dropped is waited for no more");
}
