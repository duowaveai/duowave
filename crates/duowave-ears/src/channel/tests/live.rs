//! The live talk (channel/live.rs): a model of the test's instead of a service, the rest as in the other tests.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use super::*;
use crate::speech::services::live::{Event as Line, Exchange, Order, Request, Talk, VOICE_RATE};

/// The home's live model: every talk with it, from the model's end.
#[derive(Default)]
pub(super) struct FakeLive {
    pub(super) talks: Mutex<Vec<Arc<Model>>>,
    /// A dangerous question waits for its answer.
    danger: Arc<AtomicBool>,
    /// How the lines went, as the settings are told: why each was over, None for one that opened.
    went: Mutex<Vec<Option<String>>>,
}

/// Why a line is over, as the settings say it.
pub(super) const NO_MONEY: &str = "У вас на счёте в сервисе нет денег.";

/// The model's end of one talk.
pub(super) struct Model {
    tells: mpsc::UnboundedSender<Line>,
    got: Arc<Mutex<Vec<Order>>>,
    before: Vec<Exchange>,
    over: Arc<AtomicBool>,
}

impl LiveTalks for FakeLive {
    fn ready(&self) -> bool {
        true
    }

    fn open(&self, _person: Option<&str>, before: Vec<Exchange>) -> Option<LiveTalk> {
        let (talk, mut engine) = Talk::open();
        let (tells, mut told) = mpsc::unbounded_channel();
        let (got, over) = (Arc::<Mutex<Vec<Order>>>::default(), Arc::<AtomicBool>::default());
        self.talks.lock().unwrap().push(Arc::new(Model { tells, got: got.clone(), before, over: over.clone() }));
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    order = engine.next() => match order {
                        Some(order) => got.lock().unwrap().push(order),
                        None => return over.store(true, Relaxed),
                    },
                    Some(event) = told.recv() => engine.tell(event),
                }
            }
        });
        Some(LiveTalk { service: "gemini", title: "Gemini", model: "gemini-live".to_string(), talk })
    }

    fn went(&self, service: &'static str, why: Option<&str>) -> Option<String> {
        assert_eq!(service, "gemini");
        self.went.lock().unwrap().push(why.map(str::to_string));
        why.map(|_| NO_MONEY.to_string())
    }

    fn own_ear(&self) -> bool {
        self.danger.load(Relaxed)
    }
}

impl Model {
    pub(super) fn tell(&self, event: Line) {
        self.tells.send(event).unwrap();
    }

    /// It writes down the person's next words.
    pub(super) fn hears(&self, words: &str) {
        self.tell(Line::Heard(words.to_string()));
    }

    /// It heard this and gives it to DuoWave.
    pub(super) fn asks(&self, id: &str, words: &str) {
        self.hears(words);
        self.tell(Line::Asks(Request { id: id.to_string(), words: words.to_string(), reading: None }));
    }

    /// It speaks for so long.
    pub(super) fn sounds(&self, ms: u64) {
        self.tell(Line::Sound(vec![5_000; (ms * u64::from(VOICE_RATE) / 1000) as usize]));
    }

    pub(super) fn says(&self, words: &str, ms: u64) {
        self.tell(Line::Says(words.to_string()));
        self.sounds(ms);
    }

    pub(super) fn got<T>(&self, of: impl Fn(&Order) -> Option<T>) -> Vec<T> {
        self.got.lock().unwrap().iter().filter_map(of).collect()
    }

    /// What it was given to say of a request.
    pub(super) fn to_say(&self, id: &str) -> Vec<String> {
        self.got(|order| match order {
            Order::Answer { ask, words, aloud: true } if ask == id => Some(words.clone()),
            _ => None,
        })
    }

    /// What it was given to know, of a request or of none.
    pub(super) fn to_know(&self) -> Vec<String> {
        self.got(|order| match order {
            Order::Answer { words, aloud: false, .. } | Order::Knows(words) => Some(words.clone()),
            _ => None,
        })
    }

    pub(super) fn answered(&self, id: &str) -> bool {
        !self.got(|order| matches!(order, Order::Answered(ask) if ask == id).then_some(())).is_empty()
    }

    /// The requests that ended without their answer.
    pub(super) fn stopped(&self) -> Vec<String> {
        self.got(|order| match order {
            Order::Stopped { ask, .. } => Some(ask.clone()),
            _ => None,
        })
    }

    pub(super) fn hushed(&self) -> bool {
        !self.got(|order| (*order == Order::Hush).then_some(())).is_empty()
    }

    /// How long it heard a voice, in ms.
    pub(super) fn heard_ms(&self) -> usize {
        let voiced = |pcm: &Vec<i16>| pcm.iter().any(|sample| sample.unsigned_abs() > 1_000).then_some(pcm.len());
        self.got(|order| match order {
            Order::Sound(pcm) => voiced(pcm),
            _ => None,
        })
        .into_iter()
        .sum::<usize>()
            / (RATE as usize / 1000)
    }

    pub(super) fn over(&self) -> bool {
        self.over.load(Relaxed)
    }
}

/// The problems the strip was told of, and why.
type Problems = Vec<(String, Option<String>)>;

/// A computer of a home with a live model, in a room that is never without a sound.
struct Room {
    rig: Rig,
    live: Arc<FakeLive>,
    problems: Arc<Mutex<Problems>>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Room {
    fn drop(&mut self) {
        self.tasks.iter().for_each(|task| task.abort());
    }
}

impl Room {
    fn new(script: Script, heard: &[&str]) -> Room {
        Room::with(script, heard, Arc::default())
    }

    fn with(script: Script, heard: &[&str], danger: Arc<AtomicBool>) -> Room {
        let live = Arc::new(FakeLive { danger, ..FakeLive::default() });
        let rig = rig_live(script, heard, None, None, Some(live.clone()));
        let (port, mut seen) = (rig.port.clone(), rig.channel.watch());
        let problems = Arc::<Mutex<Problems>>::default();
        let kept = problems.clone();
        let sounds = async move {
            loop {
                port.hear(&silence(100));
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        let watches = async move {
            while seen.changed().await.is_ok() {
                let view = seen.borrow_and_update().clone();
                kept.lock().unwrap().extend(view.problem.map(|problem| (problem, view.problem_why)));
            }
        };
        Room { rig, live, problems, tasks: vec![tokio::spawn(sounds), tokio::spawn(watches)] }
    }

    /// The same with a call the person began, and the model listens.
    async fn in_call(script: Script, heard: &[&str]) -> Room {
        let room = Room::new(script, heard);
        room.rig.channel.session(TALK);
        room.opens(0).await;
        room
    }

    /// The talk's line opens, and the call's start has sounded.
    async fn opens(&self, talk: usize) {
        until_in(&self.rig, "a talk with the model", || self.talks() > talk).await;
        self.model(talk).tell(Line::Ready);
        self.comes("the model listens", |view| view.state == State::Listening && view.live.is_some()).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    fn talks(&self) -> usize {
        self.live.talks.lock().unwrap().len()
    }

    fn model(&self, talk: usize) -> Arc<Model> {
        self.live.talks.lock().unwrap()[talk].clone()
    }

    fn view(&self) -> View {
        self.rig.channel.view()
    }

    async fn comes(&self, what: &str, is: impl Fn(&View) -> bool) {
        until_in(&self.rig, what, || is(&self.view())).await;
    }

    async fn listens(&self) {
        self.comes("the model listens again", |view| view.state == State::Listening && view.live.is_some()).await;
    }

    /// What was told to Thinking.
    fn told(&self, is: impl Fn(&Told) -> bool) -> bool {
        self.rig.script.news().iter().any(|news| is(&news.what))
    }

    fn phrases(&self) -> Vec<Phrase> {
        self.rig.script.phrases()
    }

    async fn phrase(&self, at: usize) -> Phrase {
        until_in(&self.rig, "a phrase", || self.phrases().len() > at).await;
        self.phrases().remove(at)
    }

    /// The `talk.live` events: what became of each line, and why.
    fn lines(&self) -> Vec<(String, Option<String>)> {
        let course = self.rig.course.lock().unwrap();
        let of = |event: &&crate::course::Event| event.kind == crate::course::kinds::TALK_LIVE;
        let told = |event: &crate::course::Event| {
            (event.field("phase").unwrap_or_default().to_string(), event.field("why").map(str::to_string))
        };
        course.iter().filter(of).map(told).collect()
    }

    fn problems(&self) -> Problems {
        self.problems.lock().unwrap().clone()
    }

    fn went(&self) -> Vec<Option<String>> {
        self.live.went.lock().unwrap().clone()
    }

    fn ended(&self) -> Option<String> {
        self.rig.sessions().into_iter().rev().find(|(phase, _)| phase == "ended").map(|(_, why)| why)
    }
}

fn exchange(person: &str, answer: &str) -> Exchange {
    Exchange { person: person.to_string(), answer: answer.to_string() }
}

/// It thinks for a second, says these and is done.
fn thinks(lines: &'static [&'static str]) -> Script {
    Script::answering(move |_| {
        let mut does = vec![Does::Pause(Duration::from_secs(1))];
        does.extend(lines.iter().map(|line| Does::say(line)));
        does.push(Does::end(Outcome::Answered));
        does
    })
}

const TALE: &str = "Жил да был на свете кот, и звали его Мурзик. Он любил рыбу и тёплую печку.";

#[tokio::test(start_paused = true)]
async fn a_request_goes_to_thinking_and_the_model_says_its_answer() {
    let room = Room::in_call(thinks(&["Свет на кухне включён."]), &[]).await;
    let (rig, model) = (&room.rig, room.model(0));
    assert_eq!((room.view().session.as_deref(), room.view().live.as_deref()), (Some("talk"), Some("Gemini")));
    rig.port.hear(&voice(600));
    model.hears("Включи свет");
    model.hears(" на кухне");
    room.comes("the words are shown", |view| view.heard.as_deref() == Some("Включи свет на кухне")).await;
    model.tell(Line::Asks(Request {
        id: "a1".into(),
        words: "Включи свет на кухне".into(),
        reading: Some("Turn on the light in the kitchen".into()),
    }));
    let phrase = room.phrase(0).await;
    assert_eq!((phrase.text.as_str(), phrase.opened), ("Включи свет на кухне", Opened::Button));
    assert_eq!(phrase.alts, ["Turn on the light in the kitchen"], "what the model understood goes beside the words");
    let heard = phrase.heard.as_ref().map(|heard| (heard.by.as_str(), heard.model.as_deref()));
    assert_eq!(heard, Some(("cloud", Some("gemini-live"))));
    assert_eq!(phrase.context.from, Some("nobody"), "a model stands between: never a yes to anything dangerous");
    room.comes("DuoWave thinks", |view| view.state == State::Thinking).await;
    until_in(rig, "the answer goes to the model", || model.answered("a1")).await;
    assert_eq!(model.to_say("a1"), ["Свет на кухне включён."]);
    assert_eq!(room.view().state, State::Thinking, "nothing sounds yet");
    model.says("Включил свет на кухне.", 1_500);
    room.comes("it speaks", |view| view.state == State::Speaking).await;
    assert_eq!(room.view().saying.as_deref(), Some("Включил свет на кухне."), "in the words it says");
    assert!(!room.told(|told| matches!(told, Told::Said { .. })), "not said to its end yet");
    room.listens().await;
    assert!(room.told(|told| matches!(told, Told::Said { turn, .. } if *turn == phrase.turn)));
    assert!(spoken(rig).is_empty(), "our own voice is silent");
    assert!(model.heard_ms() >= 500, "the microphone goes to the model");
    let trips = rig.trips.all();
    let of = |trip: &RequestView| (trip.text.clone(), trip.answer.clone(), trip.status);
    let whole = (Some("Включи свет на кухне".into()), Some("Свет на кухне включён.".into()), RequestStatus::Answered);
    assert_eq!(trips.iter().map(of).collect::<Vec<_>>(), [whole], "one request, with DuoWave's own answer");
    assert_eq!(rig.lines(), [("live".into(), "said".into(), None)]);
    assert_eq!(room.lines(), [("opened".into(), None)]);
}

#[tokio::test(start_paused = true)]
async fn what_the_two_say_to_each_other_is_told_and_a_later_line_knows_it() {
    let room = Room::in_call(Script::saying("—"), &[]).await;
    let model = room.model(0);
    model.hears("Как дела?");
    model.says("Хорошо, спасибо.", 900);
    model.tell(Line::Aside(exchange("Как дела?", "Хорошо, спасибо.")));
    let aside = |told: &Told| matches!(told, Told::Aside { phrase, said } if phrase.text == "Как дела?" && said == "Хорошо, спасибо.");
    until_in(&room.rig, "Thinking is told", || room.told(aside)).await;
    room.listens().await;
    assert!(room.phrases().is_empty(), "nothing is asked of it");
    let trips = room.rig.trips.all();
    assert_eq!(trips.len(), 1);
    assert_eq!((trips[0].text.as_deref(), trips[0].answer.as_deref()), (Some("Как дела?"), Some("Хорошо, спасибо.")));
    let models = |told: &Told| matches!(told, Told::Aside { phrase, .. } if phrase.heard.as_ref().is_some_and(|heard| heard.model.as_deref() == Some("gemini-live")));
    assert!(room.told(models), "the home knows who answered");
    assert_eq!(*room.rig.trips.offered.lock().unwrap(), [trips[0].id.clone()], "the home's history is of that trip");

    // The microphone off: the line goes, for its every minute costs. On again: another, which knows of what was said.
    room.rig.channel.mute_session(true);
    until_in(&room.rig, "the line goes", || model.over()).await;
    assert!(room.view().live.is_none() && room.view().muted);
    room.rig.channel.mute_session(false);
    room.opens(1).await;
    assert_eq!(room.model(1).before, [exchange("Как дела?", "Хорошо, спасибо.")]);
    assert_eq!(room.lines().iter().map(|(phase, _)| phase.as_str()).collect::<Vec<_>>(), ["opened", "left", "opened"]);
}

/// A call often ends while the model still speaks: what the two were saying is the home's all the same. What went to
/// DuoWave is told once, with its answer.
#[tokio::test(start_paused = true)]
async fn what_was_being_said_when_the_call_ended_is_told_too() {
    let room = Room::in_call(thinks(&["Завтра дождь."]), &[]).await;
    let model = room.model(0);
    let sky = exchange("Почему небо голубое?", "Свет рассеивается в воздухе.");
    model.hears(&sky.person);
    model.says(&sky.answer, 5_000);
    model.tell(Line::SoFar(sky.clone()));
    tokio::time::sleep(Duration::from_secs(1)).await;
    let asides = || {
        let aside = |told: &Told| matches!(told, Told::Aside { phrase, said } if phrase.text == sky.person && *said == sky.answer);
        room.told(aside)
    };
    assert!(!asides(), "it goes on");
    room.rig.channel.stop();
    until_in(&room.rig, "the line goes", || model.over()).await;
    assert!(asides());
    assert_eq!(room.rig.trips.all().len(), 1);

    room.rig.channel.session(TALK);
    room.opens(1).await;
    let model = room.model(1);
    assert_eq!(model.before, [sky], "the next call knows of it");
    model.tell(Line::SoFar(exchange("Какая завтра погода?", "Сейчас посмотрю для вас.")));
    model.asks("a1", "Какая завтра погода?");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    room.rig.channel.end_session();
    until_in(&room.rig, "the line goes", || model.over()).await;
    assert!(!room.told(|told| matches!(told, Told::Aside { phrase, .. } if phrase.text == "Какая завтра погода?")));
}

#[tokio::test(start_paused = true)]
async fn a_stop_silences_the_model_at_once_and_the_call_ends() {
    let room = Room::in_call(thinks(&[TALE]), &[]).await;
    let model = room.model(0);
    model.asks("a1", "Расскажи сказку");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    // It all comes at once and sounds for twenty seconds.
    model.says(TALE, 20_000);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(room.view().state, State::Speaking);
    model.hears("Хватит");
    let from = Instant::now();
    room.comes("silence", |view| view.state != State::Speaking).await;
    assert!(from.elapsed() < Duration::from_millis(600), "at once: {:?}", from.elapsed());
    assert!(model.hushed(), "the model is told as well");
    assert_eq!(room.rig.lines(), [("live".into(), "cut".into(), Some("over".into()))]);
    let turn = room.phrases()[0].turn.clone();
    assert!(room.told(|told| matches!(told, Told::Stop { turn: stopped, why: StopWhy::Over, .. } if *stopped == turn)));
    until_in(&room.rig, "the call ends", || room.ended().is_some()).await;
    assert_eq!(room.ended().as_deref(), Some("closing"));
    until_in(&room.rig, "its line goes", || model.over()).await;
}

/// «Сбрось звонок»: DuoWave ends the talk, and the line goes once the model has said so. A model that only promises it
/// gives no request: the call ends all the same.
#[tokio::test(start_paused = true)]
async fn a_call_is_hung_up_in_words() {
    let script = Script::answering(|_| {
        let talk = Does::Event(What::Talk { on: false });
        vec![Does::say("Хорошо, больше не слушаю."), talk, Does::end(Outcome::Answered)]
    });
    let room = Room::in_call(script, &[]).await;
    let model = room.model(0);
    model.asks("a1", "Сбрось звонок.");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    assert_eq!(room.ended().as_deref(), Some("phrase"));
    assert!(!model.over(), "it says the answer first");
    model.says("Хорошо, больше не слушаю.", 1_500);
    until_in(&room.rig, "its line goes", || model.over()).await;
    assert!(spoken(&room.rig).is_empty(), "the model says it, not our own voice");

    let room = Room::in_call(thinks(&["Двенадцать."]), &[]).await;
    let model = room.model(0);
    model.hears("ДиВи, положи трубку");
    model.says("Сейчас завершу звонок.", 1_500);
    until_in(&room.rig, "the call ends", || room.ended().is_some()).await;
    assert_eq!((room.ended().as_deref(), room.phrases().len()), (Some("closing"), 0));
}

/// While DuoWave thinks, it is one phrase with the one before it, as any other: that one is answered, and the call ends.
#[tokio::test(start_paused = true)]
async fn a_call_hung_up_while_duowave_thinks_ends_with_the_answer() {
    let room = Room::in_call(thinks(&["Поставила."]), &[]).await;
    let model = room.model(0);
    model.asks("a1", "Поставь таймер на пять минут");
    room.phrase(0).await;
    model.asks("a2", "Ладно, сбрось звонок");
    assert_eq!(room.phrase(1).await.text, "Поставь таймер на пять минут Ладно, сбрось звонок");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a2")).await;
    assert_eq!(room.ended(), None, "it is to be said yet");
    model.says("Поставила.", 900);
    until_in(&room.rig, "the call ends", || room.ended().is_some()).await;
    assert_eq!(room.ended().as_deref(), Some("closing"));
}

/// A goodbye ends the call once the model has answered it: before its words are written down, after them, or over a tale.
/// One that answers DuoWave's question does not.
#[tokio::test(start_paused = true)]
async fn a_goodbye_ends_the_call_once_it_is_answered() {
    for words_first in [true, false] {
        let room = Room::in_call(thinks(&[]), &[]).await;
        let model = room.model(0);
        if words_first {
            model.hears("Спасибо, пока!");
            tokio::time::sleep(Duration::from_millis(600)).await;
        }
        model.says("Пока, хорошего вечера!", 4_000);
        room.comes("it speaks", |view| view.state == State::Speaking).await;
        if !words_first {
            model.hears("Пока!");
        }
        model.tell(Line::SoFar(exchange("Пока!", "Пока, хорошего вечера!")));
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!((room.view().state, room.ended()), (State::Speaking, None), "it says its goodbye to the end");
        until_in(&room.rig, "the call ends", || room.ended().is_some()).await;
        assert_eq!(room.ended().as_deref(), Some("closing"));
        until_in(&room.rig, "its line goes", || model.over()).await;
        assert!(
            room.told(|told| matches!(told, Told::Aside { phrase, .. } if phrase.text == "Пока!")),
            "it is in the chat"
        );
        assert!(overs(&room.rig).is_empty(), "nobody spoke over it: {:?}", overs(&room.rig));
    }

    let room = Room::in_call(thinks(&[TALE]), &[]).await;
    let model = room.model(0);
    model.asks("a1", "Расскажи сказку");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    model.says(TALE, 20_000);
    tokio::time::sleep(Duration::from_secs(3)).await;
    let from = Instant::now();
    model.hears("Ладно, спасибо, до связи");
    until_in(&room.rig, "the call ends", || room.ended().is_some()).await;
    assert!(from.elapsed() < Duration::from_secs(4), "the tale is not told to its end: {:?}", from.elapsed());

    let script =
        Script::answering(|_| vec![Does::say("Что ей написать?"), Does::ask("text"), Does::end(Outcome::Asked)]);
    let room = Room::in_call(script, &[]).await;
    let model = room.model(0);
    model.asks("a1", "Напиши Ане");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    model.says("Что ей написать?", 1_000);
    room.comes("it speaks", |view| view.state == State::Speaking).await;
    room.listens().await;
    model.hears("До связи");
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(room.ended(), None, "these are the words of the message");
}

#[tokio::test(start_paused = true)]
async fn wait_asks_for_quiet_alone() {
    let room = Room::in_call(thinks(&[TALE]), &[]).await;
    let model = room.model(0);
    model.asks("a1", "Расскажи сказку");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    model.says(TALE, 20_000);
    tokio::time::sleep(Duration::from_secs(3)).await;
    model.asks("a2", "Подожди");
    room.listens().await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(room.phrases().len(), 1, "nothing of it is for Thinking");
    assert!(model.stopped().contains(&"a2".to_string()));
    assert_eq!(room.view().session.as_deref(), Some("talk"), "the call stands");
}

/// «Угу» is a listener's nod, and the model's own words come back through a poor microphone: the answer goes on.
#[tokio::test(start_paused = true)]
async fn a_nod_and_its_own_words_do_not_stop_the_model() {
    let room = Room::in_call(thinks(&[TALE]), &[]).await;
    let model = room.model(0);
    model.asks("a1", "Расскажи сказку");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    model.says(TALE, 20_000);
    for words in ["Угу", "звали его Мурзик"] {
        tokio::time::sleep(Duration::from_secs(3)).await;
        model.hears(words);
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(room.view().state, State::Speaking);
    assert!(!model.hushed());
}

/// An answer often says the question over, and the question's last words come when it sounds already. That is no echo:
/// the microphone stays open over the voice, however often it happens. Its words that come later are its own.
#[tokio::test(start_paused = true)]
async fn an_answer_that_says_the_question_over_is_no_echo_of_the_model() {
    let room = Room::in_call(Script::saying("—"), &[]).await;
    let model = room.model(0);
    for (question, answer) in [
        ("Сколько по таймеру осталось?", "Секунду, гляну, сколько осталось."),
        ("Отмени таймер.", "Сейчас отменю таймер."),
        ("Который час в Пхукете?", "Смотрю, который час в Пхукете."),
    ] {
        model.hears(question);
        model.says(answer, 1_500);
        room.comes("it speaks", |view| view.state == State::Speaking).await;
        room.listens().await;
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    assert_eq!((overs(&room.rig), room.view().hears_itself), (Vec::new(), false));

    model.says(TALE, 20_000);
    for heard in ["и звали его Мурзик", "он любил рыбу"] {
        tokio::time::sleep(Duration::from_secs(3)).await;
        model.hears(heard);
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let echo = || ("on".to_string(), "echo".to_string());
    assert_eq!((overs(&room.rig), room.view().hears_itself), (vec![echo(), echo()], true));
    assert_eq!(room.view().state, State::Speaking, "it goes on");
}

#[tokio::test(start_paused = true)]
async fn a_phrase_over_the_answer_stops_it_and_goes_as_one_over_it() {
    let room = Room::in_call(thinks(&[TALE]), &[]).await;
    let model = room.model(0);
    model.asks("a1", "Расскажи сказку");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    model.says(TALE, 20_000);
    tokio::time::sleep(Duration::from_secs(4)).await;
    model.hears("А какая завтра погода");
    room.listens().await;
    model.tell(Line::Asks(Request {
        id: "a2".into(), words: "А какая завтра погода".into(), reading: None
    }));
    let (first, second) = (room.phrase(0).await, room.phrase(1).await);
    assert_eq!(second.context.over.as_deref(), Some(first.turn.as_str()));
    // A fifth of its sound was heard.
    let heard = |told: &Told| match told {
        Told::Stop { turn, heard: Some(heard), .. } if *turn == first.turn => heard.chars,
        _ => None,
    };
    let heard: Vec<u64> = room.rig.script.news().iter().filter_map(|news| heard(&news.what)).collect();
    assert_eq!(heard, [0], "no line of it was said to its end");
}

/// «Стоп» to a timer that rings in the call stops the timer. The call goes on, and the model's own request with the
/// same word is not another one.
#[tokio::test(start_paused = true)]
async fn a_stop_to_a_ringing_timer_is_the_timers_and_the_call_goes_on() {
    let script = Script::answering(|_| vec![Does::end(Outcome::Answered)]);
    let room = Room::in_call(script, &[]).await;
    let model = room.model(0);
    room.rig.channel.timers(DEVICE, vec![timer(true)]);
    room.rig.channel.rang(DEVICE, &timer(true), "Таймер на 3 минуты: время вышло.");
    until_in(&room.rig, "its line is said", || !spoken(&room.rig).is_empty()).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    // Gemini's words of the person come with its own answer to them.
    model.says("Поняла, останавливаю.", 500);
    room.comes("the model answers", |view| view.state == State::Speaking).await;
    model.hears("Стоп.");
    assert_eq!(room.phrase(0).await.text, "Стоп.");
    room.rig.channel.timers(DEVICE, Vec::new());
    model.tell(Line::Asks(Request { id: "a1".into(), words: "Стоп.".into(), reading: None }));
    room.listens().await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!((room.phrases().len(), model.stopped()), (1, vec!["a1".to_string()]));
    assert_eq!((room.ended(), room.view().session.as_deref()), (None, Some("talk")));
}

/// OpenAI's voice comes at the pace of speech, and its pauses come as sound too.
#[tokio::test(start_paused = true)]
async fn the_next_reply_is_heard_though_the_model_sends_its_pause_as_sound() {
    let room = Room::in_call(thinks(&[TALE]), &[]).await;
    let model = room.model(0);
    let goes_on = |loud: i16, tenths: usize| {
        let model = &model;
        async move {
            for _ in 0..tenths {
                tokio::time::sleep(Duration::from_millis(100)).await;
                model.tell(Line::Sound(vec![loud; VOICE_RATE as usize / 10]));
            }
        }
    };
    model.asks("a1", "Расскажи сказку");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    goes_on(5_000, 30).await;
    model.hears("А какая столица у Австралии");
    // The rest of the tale, with a pause in it, and then the model's silence before its answer.
    goes_on(5_000, 6).await;
    goes_on(400, 7).await;
    goes_on(5_000, 3).await;
    assert_eq!(room.view().state, State::Listening, "nothing of the rest is heard");
    goes_on(400, 12).await;
    assert_eq!(room.view().state, State::Listening);
    goes_on(5_000, 5).await;
    assert_eq!(room.view().state, State::Speaking, "«Канберра»");
}

/// Gemini tells that it fell silent before the person's words come: the turn waits for them.
#[tokio::test(start_paused = true)]
async fn a_model_that_falls_silent_for_the_person_leaves_the_turn_for_their_words() {
    let room = Room::in_call(thinks(&[TALE]), &[]).await;
    let model = room.model(0);
    model.asks("a1", "Расскажи сказку");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    model.says(TALE, 20_000);
    tokio::time::sleep(Duration::from_secs(4)).await;
    model.tell(Line::Interrupted);
    room.listens().await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    model.hears("А короче можно?");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let first = room.phrases()[0].turn.clone();
    assert!(room.told(|told| matches!(told, Told::Stop { turn, why: StopWhy::Over, .. } if *turn == first)));
    model.tell(Line::Asks(Request { id: "a2".into(), words: "А короче можно?".into(), reading: None }));
    assert_eq!(room.phrase(1).await.context.over, Some(first));

    // Silent for a cough: no words come, the turn is over by itself and the model listens on.
    until_in(&room.rig, "the second answer", || model.answered("a2")).await;
    model.says(TALE, 20_000);
    tokio::time::sleep(Duration::from_secs(4)).await;
    model.tell(Line::Interrupted);
    tokio::time::sleep(Duration::from_secs(3)).await;
    model.asks("a3", "Который час");
    let third = room.phrase(2).await;
    assert_eq!((third.text.as_str(), third.context.over), ("Который час", None), "not a phrase of that turn");
}

#[tokio::test(start_paused = true)]
async fn what_is_said_while_duowave_thinks_joins_the_phrase_before_it() {
    let script = Script::answering(|_| {
        vec![Does::Pause(Duration::from_secs(10)), Does::say("Нашёл."), Does::end(Outcome::Answered)]
    });
    let room = Room::in_call(script, &[]).await;
    let model = room.model(0);
    model.asks("a1", "Найди билеты в Пхукет");
    room.phrase(0).await;
    // It says that it looks for them: that ends nothing.
    model.says("Сейчас посмотрю.", 900);
    room.comes("it speaks", |view| view.state == State::Speaking).await;
    room.comes("DuoWave still thinks", |view| view.state == State::Thinking).await;
    model.asks("a2", "на завтра");
    assert_eq!(room.phrase(1).await.text, "Найди билеты в Пхукет на завтра");
    assert_eq!(room.rig.joined(), ["joined"]);
    assert_eq!(model.stopped(), ["a1"]);
    // A stop while it thinks: nothing goes, and the call ends.
    model.asks("a3", "Стоп");
    until_in(&room.rig, "the call ends", || room.ended().is_some()).await;
    assert_eq!((room.phrases().len(), room.ended().as_deref()), (2, Some("closing")));
    assert_eq!(room.rig.joined(), ["joined", "stopped"]);
}

/// The person answers DuoWave's question at once, or after a while: it is its answer both times.
#[tokio::test(start_paused = true)]
async fn a_question_of_duowaves_gets_its_answer() {
    let script = Script::answering(|phrase| match phrase.context.answer_to {
        Some(_) => vec![Does::say("Хорошо."), Does::end(Outcome::Answered)],
        None => vec![Does::say("На какой день?"), Does::ask("day"), Does::end(Outcome::Asked)],
    });
    let room = Room::in_call(script, &[]).await;
    let model = room.model(0);
    for (at, wait) in [(0, 300), (2, 2_000)] {
        model.asks(&format!("a{at}"), "Найди билеты в Пхукет");
        until_in(&room.rig, "the question", || model.answered(&format!("a{at}"))).await;
        model.says("На какой день искать?", 1_200);
        room.comes("it speaks", |view| view.state == State::Speaking).await;
        tokio::time::sleep(Duration::from_millis(1_200 + wait)).await;
        model.asks(&format!("b{at}"), "На завтра");
        let answer = room.phrase(at + 1).await;
        assert_eq!((answer.text.as_str(), answer.opened), ("На завтра", Opened::Window));
        assert_eq!((answer.context.answer_to.as_deref(), answer.context.after), (Some("day"), Some(After::Ask)));
        until_in(&room.rig, "the answer's own end", || model.answered(&format!("b{at}"))).await;
        model.says("Хорошо.", 600);
        room.comes("it speaks", |view| view.state == State::Speaking).await;
        room.listens().await;
    }
    // Nobody answers: Thinking hears that too, and what is said later is a phrase by itself.
    model.asks("a4", "Найди билеты в Пхукет");
    until_in(&room.rig, "the question", || model.answered("a4")).await;
    model.says("На какой день искать?", 1_200);
    until_in(&room.rig, "no answer", || {
        room.told(|told| matches!(told, Told::NoAnswer { question } if question == "day"))
    })
    .await;
    model.asks("a5", "Который час");
    assert_eq!(room.phrase(5).await.context.answer_to, None);
}

#[tokio::test(start_paused = true)]
async fn a_line_that_breaks_leaves_the_call_to_our_own_ear_and_voice() {
    let room = Room::in_call(thinks(&["Нашёл три билета."]), &["Самый дешёвый"]).await;
    let (rig, model) = (&room.rig, room.model(0));
    model.asks("a1", "Найди билеты в Пхукет");
    until_in(rig, "the answer goes to the model", || model.answered("a1")).await;
    model.tell(Line::Over("Gemini: the line broke".into()));
    until_in(rig, "our own voice says the answer", || spoken(rig) == ["Нашёл три билета."]).await;
    room.comes("our own ear listens", |view| view.state == State::Window && view.live.is_none()).await;
    assert_eq!(room.problems(), [("live".into(), Some(NO_MONEY.into()))], "the strip tells, with why");
    assert_eq!(room.went(), [None, Some("Gemini: the line broke".into())], "and the settings keep it");
    assert_eq!(room.view().session.as_deref(), Some("talk"), "the call stands");
    rig.port.hear(&said(900));
    let phrase = room.phrase(1).await;
    assert_eq!(phrase.text, "Самый дешёвый");
    assert_eq!((phrase.heard.map(|heard| heard.by), phrase.context.from), (Some("home".into()), None));
    until_in(rig, "our own voice answers it", || spoken(rig).len() == 2).await;
    assert_eq!(room.talks(), 1, "no other line in this call");
    assert_eq!(room.lines()[1], ("broke".into(), Some("Gemini: the line broke".into())));
}

/// What was said before the line opened, or while it never did, is not lost.
#[tokio::test(start_paused = true)]
async fn a_line_that_never_opens_gives_what_it_heard_to_our_own_ear() {
    let room = Room::new(Script::saying("Пять часов."), &["Который час"]);
    room.rig.channel.session(TALK);
    until_in(&room.rig, "a talk with the model", || room.talks() == 1).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    room.rig.port.hear(&said(900));
    let phrase = room.phrase(0).await;
    assert_eq!((phrase.text.as_str(), phrase.heard.map(|heard| heard.by)), ("Который час", Some("home".into())));
    until_in(&room.rig, "our own voice answers", || spoken(&room.rig) == ["Пять часов."]).await;
    assert_eq!(room.lines(), [("failed".into(), Some("it did not open in time".into()))]);
    assert_eq!(room.problems(), [("no_live".into(), Some(NO_MONEY.into()))], "it did not break: it never began");
}

/// The line breaks while DuoWave thinks: our own ear hears on, and our own voice says what comes.
#[tokio::test(start_paused = true)]
async fn a_line_that_breaks_while_duowave_thinks_loses_nothing() {
    let script = Script::answering(|_| {
        vec![Does::Pause(Duration::from_secs(5)), Does::say("Нашёл."), Does::end(Outcome::Answered)]
    });
    let room = Room::in_call(script, &["на завтра"]).await;
    let model = room.model(0);
    model.asks("a1", "Найди билеты в Пхукет");
    room.phrase(0).await;
    model.tell(Line::Over("Gemini: the line broke".into()));
    room.comes("the call is ours", |view| view.live.is_none()).await;
    assert_eq!(room.view().state, State::Thinking);
    tokio::time::sleep(Duration::from_millis(500)).await;
    room.rig.say_in_time([voice(900), silence(1_500)].concat()).await;
    assert_eq!(room.phrase(1).await.text, "Найди билеты в Пхукет на завтра");
    until_in(&room.rig, "our own voice answers", || spoken(&room.rig) == ["Нашёл."]).await;
}

/// With no «Слух» of ours the call is the model's alone: it begins all the same, and ends with the line.
#[tokio::test(start_paused = true)]
async fn a_home_without_its_own_hearing_talks_with_the_model_alone() {
    let room = Room::new(thinks(&["Нашёл три билета."]), &[]);
    room.rig.hear.deaf.store(true, Relaxed);
    room.rig.channel.session(TALK);
    room.opens(0).await;
    let model = room.model(0);
    model.asks("a1", "Найди билеты в Пхукет");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    model.says("Есть три билета.", 1_200);
    room.comes("it speaks", |view| view.state == State::Speaking).await;
    room.listens().await;
    model.tell(Line::Over("Gemini: the line broke".into()));
    until_in(&room.rig, "the call ends", || room.ended().is_some()).await;
    assert_eq!(room.ended().as_deref(), Some("live"));
    until_in(&room.rig, "the person hears why", || !spoken(&room.rig).is_empty()).await;
    assert_eq!(spoken(&room.rig), [format!("{} {NO_MONEY}", crate::tr!(devices::live_talk_broke))]);
    room.comes("quiet", |view| view.state == State::Quiet).await;
    assert_eq!(room.problems(), [("live".into(), Some(NO_MONEY.into()))], "not that nobody hears here");
}

/// Private words are said by our own voice, once the model is silent: the model hears neither them nor what they are.
#[tokio::test(start_paused = true)]
async fn private_words_are_never_the_models() {
    let room = Room::in_call(reads_a_message(), &[]).await;
    let (rig, model) = (&room.rig, room.model(0));
    model.says("Сейчас прочитаю.", 3_000);
    room.comes("it speaks", |view| view.state == State::Speaking).await;
    model.asks("a1", "Прочитай сообщения");
    until_in(rig, "the answer's end", || model.answered("a1")).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(rig.speak.1.lock().unwrap().is_empty(), "not over the model's voice");
    // The rest of what it says comes meanwhile: the two do not wait for each other.
    model.sounds(1_000);
    until_in(rig, "our own voice says it", || rig.speak.1.lock().unwrap().len() == 2).await;
    room.listens().await;
    assert_eq!(model.to_say("a1"), Vec::<String>::new());
    let knows = model.to_know();
    assert!(knows.iter().all(|words| !words.contains("пароль")), "{knows:?}");
    assert!(knows.iter().any(|words| words.contains("Личное.")), "that there was something private: {knows:?}");
}

/// The answer to a dangerous question is heard by our own ear, and the model hears silence.
#[tokio::test(start_paused = true)]
async fn a_dangerous_question_is_our_own_to_ask_and_to_hear() {
    let danger = Arc::<AtomicBool>::default();
    let asks = danger.clone();
    let script = Script::answering(move |phrase| {
        if phrase.context.answer_to.is_some() {
            asks.store(false, Relaxed);
            return vec![Does::say("Оплачено."), Does::end(Outcome::Answered)];
        }
        asks.store(true, Relaxed);
        vec![Does::say("Оплатить счёт на 500 рублей?"), Does::ask("allow"), Does::end(Outcome::Asked)]
    });
    let room = Room::with(script, &["Да, оплати"], danger);
    room.rig.channel.session(TALK);
    room.opens(0).await;
    let (rig, model) = (&room.rig, room.model(0));
    model.asks("a1", "Оплати счёт");
    until_in(rig, "our own voice asks", || spoken(rig) == ["Оплатить счёт на 500 рублей?"]).await;
    room.comes("our own ear waits", |view| view.state == State::Window).await;
    assert_eq!(room.view().why.as_deref(), Some("question"));
    assert!(model.to_say("a1").is_empty(), "the model does not ask it");
    // The model speaks up meanwhile: nothing of it sounds.
    let (before, played) = (model.heard_ms(), rig.port.played().len());
    model.says("Конечно!", 1_000);
    until_in(rig, "the model is told to be silent", || model.hushed()).await;
    assert_eq!(rig.port.played().len(), played);
    rig.port.hear(&said(900));
    let yes = room.phrase(1).await;
    assert_eq!((yes.text.as_str(), yes.context.answer_to.as_deref()), ("Да, оплати", Some("allow")));
    assert_eq!(yes.context.from, None, "said to our own ear: as any voice at this computer");
    assert_eq!(model.heard_ms(), before, "the model heard none of it");
    until_in(rig, "our own voice answers", || spoken(rig).len() == 2).await;
    room.listens().await;
    assert!(model.to_know().iter().any(|words| words.contains("Оплачено.")), "it learns what came of it");
}

/// A work's «готово» waits until the person has said theirs; our own voice tells it, and the model learns it.
#[tokio::test(start_paused = true)]
async fn a_notice_is_ours_to_tell_in_a_quiet_moment() {
    let room = Room::in_call(Script::saying("На столе."), &[]).await;
    let (rig, model) = (&room.rig, room.model(0));
    model.hears("Так, а что там");
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.script.notice(ready_notice());
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(spoken(rig).is_empty(), "not over the person's words");
    until_in(rig, "the notice is told", || spoken(rig).len() == 1).await;
    // What the model says over it waits for its end.
    let played = rig.port.played().len();
    model.sounds(1_000);
    room.listens().await;
    assert!(room.told(|told| matches!(told, Told::Delivered { outcome: Delivery::Said, .. })));
    assert!(rig.port.played().len() > played);
    assert!(model.to_know().iter().any(|words| words.contains("Курс валют: готово")), "{:?}", model.to_know());
    model.asks("a1", "На стол");
    let answer = room.phrase(0).await;
    assert_eq!((answer.context.answer_to.as_deref(), answer.context.after), (Some("ready"), Some(After::Notice)));
}

/// An answer the model says nothing of is not lost: our own voice says it.
#[tokio::test(start_paused = true)]
async fn an_answer_the_model_keeps_silent_about_is_said_by_our_own_voice() {
    let room = Room::in_call(thinks(&["Нашёл три билета."]), &[]).await;
    let model = room.model(0);
    model.asks("a1", "Найди билеты в Пхукет");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(spoken(&room.rig).is_empty(), "it has time to begin");
    until_in(&room.rig, "our own voice says it", || spoken(&room.rig) == ["Нашёл три билета."]).await;
    assert_eq!(model.stopped(), ["a1"], "and the model does not say it after us");
    room.listens().await;
}

/// The key: a tap in the call ends it, as with our own ear.
#[tokio::test(start_paused = true)]
async fn the_keys_tap_begins_the_call_and_ends_it() {
    let room = Room::new(thinks(&[TALE]), &[]);
    let tap = || {
        room.rig.channel.press_held();
        room.rig.channel.release(80);
    };
    tap();
    room.opens(0).await;
    let model = room.model(0);
    model.asks("a1", "Расскажи сказку");
    until_in(&room.rig, "the answer goes to the model", || model.answered("a1")).await;
    model.says(TALE, 20_000);
    tokio::time::sleep(Duration::from_secs(2)).await;
    tap();
    until_in(&room.rig, "the call ends", || room.ended().is_some()).await;
    assert_eq!(room.ended().as_deref(), Some("key"));
    until_in(&room.rig, "its line goes", || model.over()).await;
    let left = room.rig.port.played().len();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!((room.view().state, room.rig.port.played().len()), (State::Quiet, left), "nothing sounds after it");
    assert_eq!(room.rig.port.capturing(), None, "the microphone is closed");
    assert_eq!(room.rig.trips.all().len(), 1, "the tap's own trip is the first phrase's");
}

/// It costs money by the minute, so it stands only in a call the person began: never after an answer, in a part's
/// session, on a phone's ear, nor where answers are not said aloud.
#[tokio::test(start_paused = true)]
async fn only_a_call_the_person_began_is_the_models() {
    let room = Room::new(Script::saying("Пять часов."), &["Который час"]);
    let voice = TalkVoice { after_answer: true, ..TalkVoice::default() };
    room.rig.settings.set(&TALK_VOICE, &voice, None).unwrap();
    room.rig.channel.press();
    until_in(&room.rig, "the microphone opens", || room.rig.port.capturing().is_some()).await;
    room.rig.port.hear(&said(900));
    until_in(&room.rig, "a talk after the answer", || !room.rig.sessions().is_empty()).await;
    room.comes("our own ear", |view| view.state == State::Window).await;
    room.rig.channel.stop();

    room.rig.channel.session("touch");
    room.comes("the part's session", |view| view.session.as_deref() == Some("touch")).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    room.rig.channel.stop();

    let voice = TalkVoice { aloud: false, ..TalkVoice::default() };
    room.rig.settings.set(&TALK_VOICE, &voice, None).unwrap();
    room.rig.channel.session(TALK);
    room.comes("the call", |view| view.session.as_deref() == Some("talk")).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(room.talks(), 0);
}

#[tokio::test(start_paused = true)]
async fn the_call_ends_by_a_quiet_minute_and_by_its_longest() {
    let room = Room::in_call(Script::saying("—"), &[]).await;
    let from = Instant::now();
    // A television: words come and nobody answers them.
    let model = room.model(0);
    let mut words = 0;
    while room.ended().is_none() {
        model.hears("и снова о погоде ");
        words += 1;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(words < 100, "a television holds no call open");
    }
    assert_eq!(room.ended().as_deref(), Some("quiet"));
    assert!(from.elapsed() > Duration::from_secs(60));

    // One it talks with holds it for an hour.
    room.rig.channel.session(TALK);
    room.opens(1).await;
    let (from, model) = (Instant::now(), room.model(1));
    while room.ended().as_deref() == Some("quiet") {
        model.hears("И снова о погоде.");
        model.says("Понятно.", 700);
        model.tell(Line::Aside(exchange("И снова о погоде.", "Понятно.")));
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert!(from.elapsed() < Duration::from_secs(2 * 60 * 60), "and no longer");
    }
    assert_eq!(room.ended().as_deref(), Some("long"));
}

/// The port drops the capture by itself when a device changes: the model hears on.
#[tokio::test(start_paused = true)]
async fn a_microphone_that_was_changed_opens_again() {
    let room = Room::in_call(Script::saying("—"), &[]).await;
    room.rig.port.stop_capture();
    until_in(&room.rig, "the microphone opens again", || room.rig.port.capturing() == Some(true)).await;
    let model = room.model(0);
    let before = model.heard_ms();
    room.rig.port.hear(&voice(600));
    until_in(&room.rig, "the model hears", || model.heard_ms() > before).await;
}

/// With no echo cancelling the model hears nothing while a voice of the computer's sounds, itself first of all.
#[tokio::test(start_paused = true)]
async fn without_echo_cancelling_the_model_does_not_hear_itself() {
    let room = Room::in_call(Script::saying("—"), &[]).await;
    let model = room.model(0);
    room.rig.port.set_no_echo_cancelling();
    model.says(TALE, 5_000);
    room.comes("it speaks", |view| view.state == State::Speaking).await;
    let before = model.heard_ms();
    room.rig.port.hear(&voice(1_000));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(model.heard_ms(), before);
    room.listens().await;
    room.rig.port.hear(&voice(1_000));
    until_in(&room.rig, "it hears the person", || model.heard_ms() > before).await;
}

/// A timer rings and says its line in the middle of the model's words: each waits for the other's end.
#[tokio::test(start_paused = true)]
async fn a_timers_line_waits_for_the_model() {
    let room = Room::in_call(Script::saying("—"), &[]).await;
    let (rig, model) = (&room.rig, room.model(0));
    model.says(TALE, 4_000);
    room.comes("it speaks", |view| view.state == State::Speaking).await;
    rig.channel.timers(DEVICE, vec![timer(true)]);
    rig.channel.rang(DEVICE, &timer(true), "Чай готов.");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(spoken(rig).is_empty());
    until_in(rig, "the timer's line", || spoken(rig) == ["Чай готов."]).await;
    rig.channel.timers(DEVICE, Vec::new());
    room.listens().await;
}
