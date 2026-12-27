//! The switch's tests: scripted Thinkings stand behind it (the door's `script`), a phrase goes through it, and the news
//! comes back to the one whose turn, call or notice it is. `OurThinking` on a whole gateway is tested in the program
//! (gateway/src/whole_tests/thinking.rs).

use std::sync::Arc;

use futures::StreamExt;
use serde_json::json;

use super::settings::THINKING;
use super::switch::Switch;
use crate::core::events::EventBus;
use crate::door::script::{Script, Step};
use crate::door::{
    self, Budget, Context, Expects, Hint, Kind, News, Notice, NoticeWhy, Opened, Outcome, Outside, Phrase, Place,
    StopWhy, Thinking, To, Told, Unasked, Urgency, What, Who, V,
};
use crate::settings::SettingsService;
use crate::storage::Db;

fn phrase(turn: &str, kind: Kind, voice: bool) -> Phrase {
    Phrase {
        v: V,
        turn: turn.into(),
        text: "привет".into(),
        lang: None,
        lang_from: None,
        alts: Vec::new(),
        who: Who::default(),
        to: To::default(),
        place: Place {
            device: if kind == Kind::Computer { "computer".into() } else { "kitchen".into() },
            room: None,
            kind,
            screen: false,
            speaker: true,
        },
        hands: Vec::new(),
        opened: if voice { Opened::Button } else { Opened::Text },
        context: Context::default(),
        budget: Budget { voice, first_word_ms: Some(1500), limit_ms: None },
        heard: None,
        at: None,
    }
}

fn settings() -> Arc<SettingsService> {
    Arc::new(SettingsService::new(Arc::new(Db::memory()), EventBus::new()))
}

async fn said(events: door::Events) -> Vec<String> {
    events
        .filter_map(|event| async move {
            match event.what {
                What::Say { text, .. } => Some(text),
                _ => None,
            }
        })
        .collect()
        .await
}

fn set(settings: &SettingsService, value: serde_json::Value) {
    let parsed: super::Settings = serde_json::from_value(value).unwrap();
    settings.set(&THINKING, &parsed, None).unwrap();
}

#[tokio::test]
async fn the_setting_picks_the_thinking_per_kind_of_device_from_the_next_phrase() {
    let (talk, ours) = (Arc::new(Script::saying("talk")), Arc::new(Script::saying("ours")));
    let store = settings();
    let switch = Switch::new(talk.clone(), ours.clone(), store.clone());
    assert_eq!(said(switch.phrase(phrase("t-1", Kind::Computer, true))).await, ["ours"], "ours by default");
    let station = said(switch.phrase(phrase("t-0", Kind::Station, true))).await;
    assert_eq!(station, ["ours"], "the station is behind ours too");
    assert!(super::Settings::of(&store).takes_station());
    set(&store, json!({"implementation": {"default": "ours", "station": "talk"}}));
    assert_eq!(said(switch.phrase(phrase("t-01", Kind::Station, true))).await, ["talk"], "its old chain back");
    set(&store, json!({"implementation": {"default": "ours", "computer": "talk"}}));
    assert_eq!(said(switch.phrase(phrase("t-2", Kind::Computer, true))).await, ["talk"]);
    assert_eq!(said(switch.phrase(phrase("t-3", Kind::Station, true))).await, ["ours"]);
    set(&store, json!({"implementation": {"default": "ours", "text": "talk"}}));
    assert_eq!(said(switch.phrase(phrase("t-4", Kind::Computer, false))).await, ["talk"], "typed");
    assert_eq!(said(switch.phrase(phrase("t-5", Kind::Computer, true))).await, ["ours"], "spoken");
    assert_eq!((talk.phrases().len(), ours.phrases().len()), (3, 4));
    set(&store, json!({"implementation": {"station": "ours"}}));
    assert!(super::Settings::of(&store).takes_station(), "the station behind ours, by the setting");
}

#[tokio::test(start_paused = true)]
async fn a_stop_and_a_hand_s_result_reach_the_thinking_whose_turn_and_call_they_are() {
    let talk = Arc::new(Script::saying("talk"));
    let ours = Arc::new(Script::answering(|_| {
        vec![
            Step::Event(What::Hands {
                call: "c-1".into(),
                device: "kitchen".into(),
                hand: "sound.set".into(),
                args: json!({"level": 3}),
            }),
            Step::Pause(std::time::Duration::from_secs(5)),
            Step::say("Готово."),
            Step::end(Outcome::Answered),
        ]
    }));
    let switch = Switch::new(talk.clone(), ours.clone(), settings());
    let mut events = switch.phrase(phrase("t-1", Kind::Computer, true));
    assert!(matches!(events.next().await.unwrap().what, What::Hands { .. }));
    switch.tell(News::new(Told::HandsDone { call: "c-1".into(), ok: true, note: None, error: None }));
    switch.tell(News::new(Told::Stop { turn: "t-1".into(), why: StopWhy::Word, heard: None }));
    assert!(events.next().await.is_none(), "the stopped turn says nothing more");
    assert_eq!(ours.news().len(), 2, "both reached ours");
    assert!(talk.news().is_empty(), "none reached the other");
    // News nobody owns reaches every Thinking.
    switch.tell(News::new(Told::NoAnswer { question: "question".into() }));
    assert_eq!((ours.news().len(), talk.news().len()), (3, 1));
}

fn notice(id: &str) -> Outside {
    Outside::new(Unasked::Notice(Notice {
        notice: id.into(),
        text: "Курс валют: готово.".into(),
        speaker: None,
        why: NoticeWhy::WorkReady,
        work: Some("w-1".into()),
        question: None,
        urgency: Urgency::Now,
        to: Some(Hint { device: Some("computer".into()), ..Hint::default() }),
        until: None,
        expects: Expects::Free,
        waited: false,
    }))
}

#[tokio::test]
async fn a_notice_is_said_once_by_the_thinking_that_stands_for_its_device_now() {
    let (talk, ours) = (Arc::new(Script::saying("talk")), Arc::new(Script::saying("ours")));
    let store = settings();
    let switch = Switch::new(talk.clone(), ours.clone(), store.clone());
    let mut heard = switch.notices();
    talk.notice(notice("work:1"));
    ours.notice(notice("work:1"));
    let first = heard.next().await.unwrap();
    assert_eq!(first, notice("work:1"), "ours stands for the computer by default");
    // Its delivery goes to the one that said it.
    switch.tell(News::new(Told::Delivered {
        notice: Some("work:1".into()),
        outcome: door::Delivery::Said,
        device: "computer".into(),
        heard: None,
    }));
    assert_eq!((ours.news().len(), talk.news().len()), (1, 0));
    set(&store, json!({"implementation": "talk"}));
    ours.notice(notice("work:2"));
    talk.notice(notice("work:2"));
    let next = heard.next().await.unwrap();
    assert_eq!(next, notice("work:2"));
    let more = futures::FutureExt::now_or_never(heard.next());
    assert!(more.is_none(), "the other's notice of the same work is not said twice");
}

/// docs/plans/voiced-results.md: a phone is no station. Its notices are the talk layer's, whoever stands for the
/// computer and the stations, and what became of one goes back there.
#[tokio::test]
async fn a_phone_s_notice_is_the_talk_layer_s() {
    let (talk, ours) = (Arc::new(Script::saying("talk")), Arc::new(Script::saying("ours")));
    let switch = Switch::new(talk.clone(), ours.clone(), settings());
    let mut heard = switch.notices();
    let to = |device: &str| {
        let mut outside = notice("work:1");
        if let Unasked::Notice(notice) = &mut outside.what {
            notice.to = Some(Hint { device: Some(device.into()), ..Hint::default() });
        }
        outside
    };
    talk.notice(to("kitchen"));
    talk.notice(to("phone:p1"));
    let first = futures::FutureExt::now_or_never(heard.next()).flatten();
    assert_eq!(first, Some(to("phone:p1")), "said into the call; the station's is ours by default");
    switch.tell(News::new(Told::Delivered {
        notice: Some("work:1".into()),
        outcome: door::Delivery::Said,
        device: "phone:p1".into(),
        heard: None,
    }));
    assert_eq!((ours.news().len(), talk.news().len()), (0, 1));
}

#[tokio::test]
async fn a_phrase_said_to_a_second_agent_goes_to_its_thinking_and_the_rest_to_ours() {
    let (talk, ours) = (Arc::new(Script::saying("talk")), Arc::new(Script::saying("ours")));
    let hermes = Arc::new(Script::saying("hermes"));
    let switch = Switch::new(talk, ours.clone(), settings());
    switch.add_agent("agent:hermes", hermes.clone());
    let mut to_hermes = phrase("t-1", Kind::Computer, true);
    to_hermes.to =
        To { agent: Some("agent:hermes".into()), by: door::By::Word, name: Some("Гермес".into()), part: None };
    assert_eq!(said(switch.phrase(to_hermes)).await, ["hermes"]);
    assert_eq!(said(switch.phrase(phrase("t-2", Kind::Computer, true))).await, ["ours"]);
    switch.remove_agent("agent:hermes");
    let mut again = phrase("t-3", Kind::Computer, true);
    again.to.agent = Some("agent:hermes".into());
    assert_eq!(said(switch.phrase(again)).await, ["ours"], "an agent that left: ours answers");
    assert_eq!(hermes.phrases().len(), 1);
}

#[test]
fn a_work_s_question_tells_what_it_expects() {
    use crate::talk::asked::Kind as Asked;
    let choice =
        |options: &[&str]| Expects::Choice { options: options.iter().map(|option| option.to_string()).collect() };
    assert_eq!(super::expects_of(Some(Asked::Ready)), choice(&["desk", "try"]), "«На стол или примерить?»");
    assert_eq!(super::expects_of(Some(Asked::Wait)), choice(&["wait", "stop"]), "«подождать или остановить?»");
    assert_eq!(super::expects_of(Some(Asked::Unfinished)), Expects::YesNo, "«Продолжить?»");
    assert_eq!(super::expects_of(Some(Asked::Talk)), Expects::Free);
    assert_eq!(super::expects_of(None), Expects::Free);
    // Work systems (docs/plans/work-systems.md): a system's question of rights and «Делаю?» of a plan are yes or no;
    // a limit's question expects what it offers too.
    assert_eq!(super::expects_of(Some(Asked::Permission)), Expects::YesNo, "«Claude Code спрашивает: …»");
    assert_eq!(super::expects_of(Some(Asked::Plan)), Expects::YesNo, "«План для …: … Делаю?»");
    let mut limit = crate::talk::works::Question::new("Лимит кончился.".into(), 0, Asked::Wait);
    for kind in ["switch", "hand"] {
        limit.offers.push(crate::talk::works::Offer { kind: kind.into(), id: "x".into(), title: "x".into() });
    }
    assert_eq!(super::expects_of_question(Some(&limit)), choice(&["wait", "stop", "switch", "hand"]));
    assert_eq!(super::expects_of_question(None), Expects::Free);
}

/// A foreign agent that answers every phrase with its words, and hears its stops.
struct Hermes(std::sync::Mutex<Vec<String>>);

impl super::foreign::ForeignAgent for Hermes {
    fn ask(&self, phrase: &Phrase) -> futures::future::BoxFuture<'static, anyhow::Result<String>> {
        let text = format!("Гермес: {}", phrase.text);
        Box::pin(async move { Ok(text) })
    }

    fn stop(&self, turn: &str) {
        self.0.lock().unwrap().push(turn.to_string());
    }
}

#[tokio::test]
async fn a_foreign_agent_answers_in_its_voice_and_its_notices_carry_its_as() {
    let (talk, ours) = (Arc::new(Script::saying("talk")), Arc::new(Script::saying("ours")));
    let switch = Switch::new(talk, ours, settings());
    let hermes = Arc::new(Hermes(std::sync::Mutex::new(Vec::new())));
    let foreign = Arc::new(super::foreign::Foreign { id: "agent:hermes".into(), agent: hermes.clone() });
    switch.add_agent("agent:hermes", foreign);
    let mut to_hermes = phrase("t-1", Kind::Computer, true);
    to_hermes.to =
        To { agent: Some("agent:hermes".into()), by: door::By::Word, name: Some("Гермес".into()), part: None };
    let events: Vec<_> = switch.phrase(to_hermes).collect().await;
    assert!(events.iter().all(|event| event.speaker.as_deref() == Some("agent:hermes")), "{events:?}");
    assert!(matches!(&events[0].what, What::Say { text, .. } if text == "Гермес: привет"));
    // Its notices, from a scripted second agent, carry its `as`.
    let noisy = Arc::new(Script::saying("—"));
    switch.add_agent("agent:noisy", noisy.clone());
    let mut heard = switch.notices();
    noisy.notice(notice("n-1"));
    let said = heard.next().await.unwrap();
    let Unasked::Notice(said) = said.what else { panic!("a notice") };
    assert_eq!(said.speaker.as_deref(), Some("agent:noisy"));
}

#[tokio::test(start_paused = true)]
async fn a_new_phrase_on_the_device_stops_the_turn_going_on_there() {
    let slow =
        Arc::new(Script::answering(|_| vec![Step::Pause(std::time::Duration::from_secs(30)), Step::say("поздно")]));
    let ours = Arc::new(Script::saying("ours"));
    let switch = Switch::new(Arc::new(Script::saying("talk")), ours, settings());
    switch.add_agent("agent:slow", slow.clone());
    let mut to_slow = phrase("t-1", Kind::Computer, true);
    to_slow.to.agent = Some("agent:slow".into());
    let _going = switch.phrase(to_slow);
    let _next: Vec<_> = switch.phrase(phrase("t-2", Kind::Computer, true)).collect().await;
    let stops: Vec<_> = slow.news().into_iter().filter(|news| matches!(news.what, Told::Stop { .. })).collect();
    assert_eq!(stops.len(), 1, "the slow agent's turn is stopped by the new phrase on its device");
}

/// «На компьютере …» (docs/plans/touch-voice.md): the computer's own part takes a phrase its words call, from every
/// switch that shares the parts; its own key always; the rest goes on as before. While the part says no to its words
/// (off), the phrase is ours.
#[tokio::test]
async fn a_phrase_that_calls_a_part_by_its_words_goes_to_it_from_every_switch_sharing_the_parts() {
    let (talk, ours) = (Arc::new(Script::saying("talk")), Arc::new(Script::saying("ours")));
    let screen = Arc::new(Script::saying("screen"));
    let parts = Arc::new(super::OwnParts::default());
    let computer = Switch::with_parts(talk.clone(), ours.clone(), settings(), parts.clone());
    let station = Switch::with_parts(talk, ours, settings(), parts.clone());
    let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let called = {
        let on = on.clone();
        Arc::new(move |text: &str| on.load(std::sync::atomic::Ordering::SeqCst) && text.starts_with("на компьютере"))
    };
    parts.add("touch", super::Part { thinking: screen.clone(), called: Some(called), meant: None });
    let mut said_to = phrase("t-1", Kind::Computer, true);
    said_to.text = "на компьютере открой почту".into();
    assert_eq!(said(computer.phrase(said_to)).await, ["screen"]);
    let mut from_station = phrase("t-2", Kind::Station, true);
    from_station.text = "на компьютере открой почту".into();
    assert_eq!(said(station.phrase(from_station)).await, ["screen"], "the part added once is heard from both");
    assert_eq!(said(computer.phrase(phrase("t-3", Kind::Computer, true))).await, ["ours"]);
    let mut by_key = phrase("t-4", Kind::Computer, true);
    by_key.to.part = Some("touch".into());
    assert_eq!(said(computer.phrase(by_key)).await, ["screen"], "its own key, whatever the words");
    on.store(false, std::sync::atomic::Ordering::SeqCst);
    let mut off = phrase("t-5", Kind::Computer, true);
    off.text = "на компьютере открой почту".into();
    assert_eq!(said(computer.phrase(off)).await, ["ours"], "off, its words are ours");
    assert_eq!(screen.phrases().len(), 3);
}

/// «On screen …» and «On computer …» (layer 6 of docs/plans/continuous-talk-b9-fixes.md, check 83 of 20.12): the pack's
/// calls match with their optional words left out, so the screen part takes them, as «на экране …» in Russian; a phrase
/// with no call stays where it went, with no «Чутьё» asked while it takes no phrase by meaning.
#[tokio::test]
async fn on_screen_and_on_computer_go_to_the_screen_part() {
    let (talk, ours) = (Arc::new(Script::saying("talk")), Arc::new(Script::saying("ours")));
    let screen = Arc::new(Script::saying("screen"));
    let parts = Arc::new(super::OwnParts::default());
    let computer = Switch::with_parts(talk, ours, settings(), parts.clone());
    let called = Arc::new(|text: &str| crate::talk::touch::called(text).is_some());
    parts.add("touch", super::Part { thinking: screen.clone(), called: Some(called), meant: None });
    let texts = [
        ("t-1", "On screen reply to the last mail in Mail."),
        ("t-2", "On computer, open Safari."),
        ("t-3", "On my screen close all the windows."),
        ("t-4", "На экране ответь на последнее письмо в Почте."),
    ];
    for (turn, text) in texts {
        let mut said_to = phrase(turn, Kind::Computer, true);
        said_to.text = text.into();
        assert_eq!(said(computer.phrase(said_to)).await, ["screen"], "{text}");
    }
    let mut other = phrase("t-5", Kind::Computer, true);
    other.text = "Reply to the last mail in Mail.".into();
    assert_eq!(said(computer.phrase(other)).await, ["ours"], "no call: as before");
}

/// «Чутьё»'s `screen` as a test gives it: on or in shadow, one pick at one sureness; how often it was asked.
struct ScreenModel {
    mode: crate::sense::Mode,
    pick: &'static str,
    p: f32,
    asked: std::sync::atomic::AtomicUsize,
}

#[async_trait::async_trait]
impl crate::sense::ModelStep for ScreenModel {
    fn by(&self) -> crate::sense::By {
        crate::sense::By::Model
    }

    fn mode(&self, kind: crate::sense::Kind) -> crate::sense::Mode {
        if kind == crate::sense::Kind::Screen {
            self.mode
        } else {
            crate::sense::Mode::Off
        }
    }

    async fn ask(&self, _question: &crate::sense::Question) -> Result<crate::sense::Answer, crate::sense::Missed> {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(crate::sense::Answer {
            pick: Some(self.pick.into()),
            p: vec![(self.pick.into(), self.p)],
            ..crate::sense::Answer::default()
        })
    }

    fn threshold(&self, _kind: crate::sense::Kind, _lang: &str) -> f32 {
        0.5
    }
}

/// «Чутьё»'s `screen` (layer 6 of docs/plans/continuous-talk-b9-fixes.md): once it decides, a phrase said on this
/// computer with no call goes to the screen part when `screen` is sure, while the part takes phrases by meaning, and
/// the journal says what was done; a phone's phrase, `other`, a pick under the bar, or the part off go on as before.
/// In shadow the phrase goes on as before, and the question is asked beside it and only written.
#[tokio::test]
async fn a_phrase_said_on_this_computer_goes_to_the_screen_part_when_screen_is_sure() {
    use crate::sense::{Journal, Mode, Sense};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let on = Arc::new(AtomicBool::new(true));
    let journal = Arc::new(Journal::new(Arc::new(Db::memory()), 100));
    let switch = |mode: Mode, pick: &'static str, p: f32| {
        let model = Arc::new(ScreenModel { mode, pick, p, asked: AtomicUsize::new(0) });
        let sense = Arc::new(Sense::new(Vec::new()).with_models(vec![model.clone()]).with_journal(journal.clone()));
        let (talk, ours) = (Arc::new(Script::saying("talk")), Arc::new(Script::saying("ours")));
        let screen = Arc::new(Script::saying("screen"));
        let parts = Arc::new(super::OwnParts::default());
        let meant = {
            let on = on.clone();
            Arc::new(move || on.load(Ordering::SeqCst))
        };
        parts.add("touch", super::Part { thinking: screen, called: None, meant: Some(meant) });
        (Switch::with_parts(talk, ours, settings(), parts).asking(sense), model)
    };
    let mail = |turn: &str, kind: Kind| {
        let mut phrase = phrase(turn, kind, true);
        phrase.text = "Reply to the last mail in Mail that I'll be there on Friday.".into();
        phrase
    };
    let acted = |turn: &str| {
        let rows = journal.rows(crate::sense::Kind::Screen, 100);
        let row = rows.into_iter().find(|row| row.about.as_deref() == Some(turn) && !row.shadow);
        row.and_then(|row| row.acted)
    };
    let (sure, model) = switch(Mode::On, "screen", 0.95);
    assert_eq!(said(sure.phrase(mail("t-1", Kind::Computer))).await, ["screen"]);
    assert_eq!(model.asked.load(Ordering::SeqCst), 1);
    assert_eq!(acted("t-1").as_deref(), Some("screen"));
    assert_eq!(said(sure.phrase(mail("t-2", Kind::Phone))).await, ["ours"], "said on a phone: not asked");
    assert_eq!(model.asked.load(Ordering::SeqCst), 1);
    let (other, _) = switch(Mode::On, "other", 0.95);
    assert_eq!(said(other.phrase(mail("t-3", Kind::Computer))).await, ["ours"]);
    assert_eq!(acted("t-3").as_deref(), Some("other"));
    let (unsure, _) = switch(Mode::On, "screen", 0.7);
    assert_eq!(said(unsure.phrase(mail("t-4", Kind::Computer))).await, ["ours"], "under the bar");
    assert_eq!(acted("t-4").as_deref(), Some("unsure"));
    let (shadow, model) = switch(Mode::Shadow, "screen", 0.95);
    assert_eq!(said(shadow.phrase(mail("t-5", Kind::Computer))).await, ["ours"], "in shadow: only written");
    for _ in 0..50 {
        if model.asked.load(Ordering::SeqCst) > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(model.asked.load(Ordering::SeqCst), 1, "asked beside");
    let written = journal.rows(crate::sense::Kind::Screen, 100);
    let beside = written.iter().find(|row| row.about.as_deref() == Some("t-5") && row.shadow);
    assert_eq!(beside.and_then(|row| row.pick.as_deref()), Some("screen"), "written in the journal");
    on.store(false, Ordering::SeqCst);
    let (off, model) = switch(Mode::On, "screen", 0.95);
    assert_eq!(said(off.phrase(mail("t-6", Kind::Computer))).await, ["ours"], "the part off");
    assert_eq!(model.asked.load(Ordering::SeqCst), 0);
}

/// One reading for a phrase is planned at the door (stage Б2 of docs/plans/sense-decision-models.md): the switch
/// calls the planner for every phrase, once, before `screen` is asked, with whether the phrase goes to our Thinking
/// and with `screen`'s question when the switch asks it. A phrase said to a second agent or to a part by its words
/// is not ours; a phone's phrase has no question of the screen.
#[tokio::test]
async fn every_phrase_is_planned_at_the_door_before_the_screen_is_asked() {
    use crate::sense::{Mode, Sense};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let model = Arc::new(ScreenModel { mode: Mode::On, pick: "other", p: 0.95, asked: AtomicUsize::new(0) });
    let sense = Arc::new(Sense::new(Vec::new()).with_models(vec![model.clone()]));
    let (talk, ours) = (Arc::new(Script::saying("talk")), Arc::new(Script::saying("ours")));
    let parts = Arc::new(super::OwnParts::default());
    let called = Arc::new(|text: &str| text.starts_with("на компьютере"));
    let meant = Arc::new(|| true);
    let screen = Arc::new(Script::saying("screen"));
    parts.add("touch", super::Part { thinking: screen, called: Some(called), meant: Some(meant) });
    // What the planner saw: the turn, whether it is ours, the screen's question, and how often the model had been
    // asked by then.
    type Seen = (String, bool, Option<crate::sense::Question>, usize);
    let seen: Arc<std::sync::Mutex<Vec<Seen>>> = Arc::default();
    let planner: super::Planner = {
        let (seen, model) = (seen.clone(), model.clone());
        Arc::new(move |phrase: &Phrase, ours: bool, screen: Option<&crate::sense::Question>| {
            let asked = model.asked.load(Ordering::SeqCst);
            seen.lock().unwrap().push((phrase.turn.clone(), ours, screen.cloned(), asked));
        })
    };
    let switch = Switch::with_parts(talk, ours, settings(), parts).asking(sense).planning(planner);
    switch.add_agent("agent:hermes", Arc::new(Script::saying("hermes")));

    let mut mail = phrase("t-1", Kind::Computer, true);
    mail.text = "Ответь на последнее письмо в Почте".into();
    assert_eq!(said(switch.phrase(mail)).await, ["ours"]);
    assert_eq!(said(switch.phrase(phrase("t-2", Kind::Phone, true))).await, ["ours"]);
    let mut to_hermes = phrase("t-3", Kind::Computer, true);
    to_hermes.to.agent = Some("agent:hermes".into());
    assert_eq!(said(switch.phrase(to_hermes)).await, ["hermes"]);
    let mut by_words = phrase("t-4", Kind::Computer, true);
    by_words.text = "на компьютере открой почту".into();
    assert_eq!(said(switch.phrase(by_words)).await, ["screen"]);

    let seen = seen.lock().unwrap().clone();
    let turns: Vec<(&str, bool, bool, usize)> =
        seen.iter().map(|(turn, ours, screen, asked)| (turn.as_str(), *ours, screen.is_some(), *asked)).collect();
    assert_eq!(
        turns,
        [
            // Planned before `screen` was asked of it: the model had not been asked yet.
            ("t-1", true, true, 0),
            ("t-2", true, false, 1),
            ("t-3", false, false, 1),
            ("t-4", false, false, 1),
        ]
    );
    // The question the planner got is the one the switch then asked: the phrase, its device, the turn it is about.
    let question = seen[0].2.clone().unwrap();
    assert_eq!(question.kind, crate::sense::Kind::Screen);
    assert_eq!(question.text, "Ответь на последнее письмо в Почте");
    assert_eq!((question.device.as_deref(), question.about.as_deref()), (Some("computer"), Some("t-1")));
    assert_eq!(model.asked.load(Ordering::SeqCst), 1);
}
