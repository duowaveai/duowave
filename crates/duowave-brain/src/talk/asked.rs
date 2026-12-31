//! The question a device was just asked by the layer (docs/plans/audio-interface.md, «Честное «Готово» и вопрос в
//! конце»): «На стол или примерить?», «Продолжить?», «Применить?», «Удалить черновик?». It is the device's own, in
//! the layer — not the station's one `continuation`: the station listens after the question because its answer asked
//! it to (`listen`). A phrase without the wake word belongs to the question for a short while; the pack reads it, and
//! what it cannot read is not the question's — the phrase goes on as any other. Its words also stay in the work's
//! record: silence leaves the question there, the thing waits on the desk.
//!
//! The brain's own question is the device's question too (docs/plans/audio-interface-2.md, «К3»): `Kind::Talk` — an
//! answer of the brain that ended with a question; the phrase said to it is the brain's. The layer's rules and reader
//! do not read it (`open`), the closed window does (`open_any`). A question nobody answered in its time ends silent:
//! `on_silence` hears it — the layer marks the work's question and reminds of it once.
//!
//! The face's offer is kept beside the question, apart from it (stage 5 of docs/plans/agent-first-decisions.md,
//! decision 3): `Kind::Offer` — «Могу поручить агенту собрать план по дням» — with its task and a longer time,
//! `offer_for`. A bare yes answers it only while it is open; after its time it is a phrase like any other, and the
//! picture says nothing is open. An offer does not hold the device's window: phrases without the wake word are not
//! read as its answer. A phrase that cut the answer closes what was asked or offered before that answer
//! (`close_before`): it answers nothing said before the cut.
//!
//! A question raised on an agent's call (docs/plans/home-questions.md) is no device's: nobody said anything there, and
//! nobody would hear it. It is kept with the call (`begin_call`, `ask_from`), and whoever runs the call sees it
//! through: the person's own words answer it, or the person is asked (mcp/home_asks.rs).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// A phrase without the wake word belongs to the question this long after it was asked: the station listens some
/// five seconds after the line, and the line takes a few to say.
pub const ANSWER_FOR: Duration = super::windows::ANSWER_FOR;
/// On the computer the panel itself closes its window six seconds after it finished saying the question — and it may
/// say a long answer first: the gateway only lets go of a question forgotten.
pub const COMPUTER_ANSWER_FOR: Duration = super::windows::COMPUTER_ANSWER_FOR;

/// The face's offer waits this long for its yes on a speaker (stage 5 of docs/plans/agent-first-decisions.md).
pub const OFFER_FOR: Duration = super::windows::OFFER_FOR;
/// The same on the computer: the person reads the answer and thinks it over.
pub const COMPUTER_OFFER_FOR: Duration = super::windows::COMPUTER_OFFER_FOR;
/// An offer past its time is kept this long after it was made, for the picture's «no longer open».
pub const OFFER_KEPT: Duration = super::windows::OFFER_KEPT;

/// How long the face's offer on a device waits for its yes.
pub fn offer_for(device: &str) -> Duration {
    if device == super::origin::COMPUTER {
        COMPUTER_OFFER_FOR
    } else {
        OFFER_FOR
    }
}

/// How long a device's question waits for its answer.
pub fn answer_for(device: &str) -> Duration {
    if device == super::origin::COMPUTER {
        COMPUTER_ANSWER_FOR
    } else {
        ANSWER_FOR
    }
}

/// Who hears that a device's question ended without an answer: the device and the question.
pub type OnSilence = Arc<dyn Fn(&str, &Question) + Send + Sync>;

/// What the question was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// «На стол или примерить?»
    Ready,
    /// «Продолжить?»
    Unfinished,
    /// «Применить?»: a new version of a thing on the desk asks for more rights.
    Apply,
    /// «Удалить черновик?»
    Delete,
    /// «Поправить «Испанский» — или сделать новую?»: a wish like a thing of the last half hour.
    Similar,
    /// «…встроенное приложение, его не правят. Сделать свою копию?»
    Copy,
    /// «Какую: «Часы» или «Часы с будильником»?»: the action waits for the thing.
    Which,
    /// ««Испанский» больше нет — его убрали. Сделать заново?»: the thing's wish waits.
    Remake,
    /// The brain's own question: its answer ended with «?». The phrase said to it goes to the brain.
    Talk,
    /// «Запуск платный: … Запускать?»: a background tool's paid run waits for «да» (docs/plans/long-tools.md). The
    /// question's `work` is the run's key, not a work: there is no work until the answer.
    Run,
    /// «Рассказать подробнее?»: a background work's retelling was cut.
    More,
    /// «Лимит … кончился до …: подождать или остановить?»: a work in a folder waits for a plan's limit; silence waits
    /// too (docs/plans/router-and-works.md, 9).
    Wait,
    /// «Делаю: … Что-то ещё добавить?»: a new work asks for more words. «Нет, не надо» is «nothing to add» — the work
    /// goes on; only words of stopping stop it, anything else goes into the work (owner 20.11).
    Extra,
    /// «…у Mac, а он спит. Разбудить?»: a sleeping Турбо can be woken over the home network (docs/plans/turbo-devices.md,
    /// owner 20.11, 5). The question's `work` is empty and `pending.thing` the Турбо; the answer is read by its sense —
    /// «давай», «ага, буди», «не надо, я сам» —, not by a list of words.
    Wake,
    /// «…: бюджет $5 кончился, потрачено $5.10. Добавить ещё $5 или остановить?»: a work in a folder waits before its
    /// next run; silence waits too, and spends nothing (docs/plans/router-and-works.md, 5).
    Budget,
    /// «Могу поручить агенту собрать план по дням.»: the face offered to give a task to the home's agent (stage 5 of
    /// docs/plans/agent-first-decisions.md). Kept apart from the device's question (`Asked::offer`): `pending.question`
    /// is the offer as said, `pending.text` the task, `pending.thing` the work it would go on with. A bare yes answers
    /// it only within `offer_for`.
    Offer,
    /// «Claude Code спрашивает: …. Разрешить?»: a work system's question of rights (docs/plans/work-systems.md, stage
    /// 3); «да» allows, «нет» refuses, a dangerous one only by a tap (D3).
    Permission,
    /// «План для «…»: … Делаю?»: our system's way «с планом» (stage 6); «да» — the work goes on by the plan, «нет» —
    /// it stops; silence waits.
    Plan,
    /// «Папку «…» я нашла сама. Работать в ней?»: a project card found by itself, before its first work (step 2 of
    /// docs/plans/works-context.md). The question's `work` is empty; `pending.thing` is the folder, `pending.text` the
    /// task and `pending.act` the agent named. «Да» confirms the card and begins the work, «нет» hides the card.
    Project,
    /// «…: не получилось. Передать bb?»: a work that failed or was not finished offers another system
    /// (docs/plans/course-and-lessons.md, section 3). The work's question; its first offer is the system. «Да» hands
    /// the work over, «передай …» to the one named, «нет» leaves it.
    Hand,
    /// «В облако уйдут задача и изменения. Отдать работу …?»: before a handoff to a system that works in the cloud,
    /// when the folder was only ever worked on at home. `pending.text` is the system; the question's `work` the work.
    Cloud,
    /// «Агент спрашивает: Какой вариант меню оставляем?»: a work system's own question about its task — a choice of
    /// its options, words, or a plain yes or no (an agent's `ask_choice` and `ask_yes_no` with no sheet) —, not a
    /// request of rights (the hand check of 11.12, finding 24). It is the work's waiting state: it stays open with the
    /// person past the system's call, and its answer comes into the work as the person's words.
    Question,
    /// «Claude Code просит войти. Открыть вход?»: a work in a folder waits for its agent's own sign-in
    /// (docs/plans/agent-sessions.md, stage 2). «Да» opens it on the computer the work is at; silence and «нет» wait.
    Signin,
    /// «Это к «Отели на Пхукете»?»: words heard after a work was talked about, not surely the person's own
    /// (docs/plans/voices-apart.md): `pending.text` waits for a yes to go into the question's `work`.
    Meant,
    /// «Codex выключен. … Сделать без него?»: the program a phrase asked is turned off (turned_off.rs). The question's
    /// `work` is empty; `pending.text` is the phrase, `pending.thing` the program and `pending.act` the task it was said
    /// in. «Да» gives the phrase to the home's agent, «нет» leaves it.
    Off,
    /// «Бюджет задач DuoWave закончился. Он обновится 24 января. Докупить токены, работать на своём ключе OpenRouter
    /// или подождать?»: the home's account at DuoWave holds a work (docs/plans/cloud-subscription.md, stage 3). What
    /// the person can do is the question's offers: the cabinet's page, their own key, waiting. Silence waits.
    Account,
}

/// How a question of a kind is answered on a screen (the stage's hand check of 11.12, finding 9). It is the one place
/// a work's card reads its question's answers from, in the chat, «Сейчас», a work's page, the board, the desk and a
/// phone. The layer also reads here when a work's question takes a tap (`ready.rs`, `answer_work`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answers {
    /// A work keeps the question, and a tap answers it while the work is as `when` says. The taps stand in their
    /// order, and the first is the main one.
    Taps { taps: Vec<ByTap>, when: Held },
    /// Only a phrase answers it, said or typed into the chat. It is asked of a device and no work keeps it, so no card
    /// has buttons for it.
    Voice,
}

impl Answers {
    /// The words on the button that gives this answer.
    pub fn word_of(&self, answer: &super::ready::Answer) -> Option<String> {
        let Answers::Taps { taps, .. } = self else { return None };
        taps.iter().find_map(|tap| match tap {
            ByTap::Own(given, text) if given == answer => Some(text.clone()),
            _ => None,
        })
    }
}

/// One answer of a question by a tap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ByTap {
    /// An answer of the kind's own: what it gives the layer, and its button's words.
    Own(super::ready::Answer, String),
    /// What the question offers beyond its own answers (`works::Question::offers`): a button for each, in the room the
    /// kind's own answers leave (`offer_tap`).
    Offers,
}

/// While a work holds a question of a kind, so that a tap answers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// While the work goes: a system's permission, a limit, a budget, a plan.
    Going,
    /// Once it ended and nobody said yet what becomes of its thing.
    Awaiting,
    /// While it does not go: a hand-over offered after a failed or unfinished end.
    Idle,
    /// While the question waits, whatever the work does: a system's own question stays open with the person past the
    /// system's call and its turn, and its answer comes into the work, or into its follow-up after its end.
    Open,
}

impl Held {
    /// Whether the work is as this says.
    pub fn of(self, work: &super::works::Work) -> bool {
        match self {
            Held::Going => work.going(),
            Held::Awaiting => work.awaiting(),
            Held::Idle => !work.going(),
            Held::Open => true,
        }
    }
}

impl Answers {
    /// Whether a tap answers a question of this kind on this work now.
    pub fn taken_by(&self, work: &super::works::Work) -> bool {
        matches!(self, Answers::Taps { when, .. } if when.of(work))
    }
}

impl Kind {
    /// Every kind, in the order the enum names them. A test reads the enum's source and checks this against it.
    pub const ALL: &[Kind] = &[
        Kind::Ready,
        Kind::Unfinished,
        Kind::Apply,
        Kind::Delete,
        Kind::Similar,
        Kind::Copy,
        Kind::Which,
        Kind::Remake,
        Kind::Talk,
        Kind::Run,
        Kind::More,
        Kind::Wait,
        Kind::Extra,
        Kind::Wake,
        Kind::Budget,
        Kind::Offer,
        Kind::Permission,
        Kind::Plan,
        Kind::Project,
        Kind::Hand,
        Kind::Cloud,
        Kind::Question,
        Kind::Signin,
        Kind::Meant,
        Kind::Off,
        Kind::Account,
    ];

    /// How a question of this kind is answered on a screen, in the reader's language. `thing` is what the work makes,
    /// for the words of a yes that puts it in its place. The match has no arm for «the rest»: a new kind does not
    /// build until it says its answers here, or says that only a phrase answers it.
    pub fn answers(self, thing: Option<super::works::Face>) -> Answers {
        use super::ready::Answer;
        use super::works::Face;
        let own = |answer: Answer, text: String| ByTap::Own(answer, text);
        let taps = |taps: Vec<ByTap>, when: Held| Answers::Taps { taps, when };
        match self {
            Kind::Ready => {
                // The yes puts the thing where it lives: a widget or a game on the desk, an app switched on, a theme
                // applied.
                let yes = match thing {
                    Some(Face::Widget | Face::Game) | None => crate::tr!(works::to_desk),
                    Some(Face::Skill) => crate::tr!(works::turn_on),
                    Some(Face::Theme) => crate::tr!(works::apply),
                };
                taps(
                    vec![
                        own(Answer::Yes, yes),
                        own(Answer::Fit, crate::tr!(works::try_it_on)),
                        own(Answer::Park, crate::tr!(works::to_drafts)),
                        own(Answer::No, crate::tr!(works::not_now)),
                    ],
                    Held::Awaiting,
                )
            }
            Kind::Unfinished => taps(
                vec![
                    own(Answer::Yes, crate::tr!(works::continue_text)),
                    own(Answer::Details, crate::tr!(works::details)),
                    own(Answer::Park, crate::tr!(works::to_drafts)),
                    own(Answer::No, crate::tr!(works::not_now)),
                ],
                Held::Awaiting,
            ),
            Kind::Apply => taps(
                vec![own(Answer::Yes, crate::tr!(works::apply)), own(Answer::No, crate::tr!(works::not_now))],
                Held::Awaiting,
            ),
            Kind::More => taps(
                vec![own(Answer::Yes, crate::tr!(works::details)), own(Answer::No, crate::tr!(works::no_need))],
                Held::Awaiting,
            ),
            Kind::Wait => taps(
                vec![
                    own(Answer::Yes, crate::tr!(works::wait)),
                    ByTap::Offers,
                    own(Answer::No, crate::tr!(works::stop_2)),
                ],
                Held::Going,
            ),
            Kind::Budget => taps(
                vec![
                    own(Answer::Yes, crate::tr!(works::add_more)),
                    ByTap::Offers,
                    own(Answer::No, crate::tr!(works::stop_2)),
                ],
                Held::Going,
            ),
            // A system's question: its yes and no. One that expects a choice or words is answered by them, a
            // dangerous one names what it allows, and a sheet has its own words (the clients' cards).
            Kind::Permission => taps(
                vec![own(Answer::Yes, crate::tr!(works::yes)), own(Answer::No, crate::tr!(works::no))],
                Held::Going,
            ),
            Kind::Plan => taps(
                vec![own(Answer::Yes, crate::tr!(works::follow_plan)), own(Answer::No, crate::tr!(works::stop_2))],
                Held::Going,
            ),
            Kind::Signin => taps(
                vec![own(Answer::Yes, crate::tr!(works::open_signin)), own(Answer::No, crate::tr!(works::not_now))],
                Held::Going,
            ),
            // A system's own question: «Да» and «Нет» of a plain one; one that expects a choice or words is answered by
            // them (the clients' cards). It holds the work while it waits, past the system's call.
            Kind::Question => {
                taps(vec![own(Answer::Yes, crate::tr!(works::yes)), own(Answer::No, crate::tr!(works::no))], Held::Open)
            }
            // The account at DuoWave holds the work: what it offers (the cabinet's page, the person's own key,
            // waiting), then «Остановить».
            Kind::Account => taps(vec![ByTap::Offers, own(Answer::No, crate::tr!(works::stop_2))], Held::Going),
            // «Передать bb?»: the systems offered are its yes; «Подробнее» reads the agent's last words.
            Kind::Hand => taps(
                vec![
                    ByTap::Offers,
                    own(Answer::Details, crate::tr!(works::details)),
                    own(Answer::No, crate::tr!(works::keep)),
                ],
                Held::Idle,
            ),
            // Asked of a device, with what waits for the answer kept beside the question there (`Pending`), never on
            // a work: «Удалить черновик?» after «удали», «Поправить … или новую?», «Сделать свою копию?», «Какую?»,
            // «Сделать заново?», a paid run, «Что-то ещё добавить?», «Разбудить?», the face's offer, a project card
            // found, «Отдать работу в облако?» (its system waits in `pending`; the work's page asks it in its own
            // hand-over), «Это к «…»?», and «Сделать без него?» about a program turned off. The brain's own question
            // is answered by words.
            Kind::Delete
            | Kind::Similar
            | Kind::Copy
            | Kind::Which
            | Kind::Remake
            | Kind::Talk
            | Kind::Run
            | Kind::Extra
            | Kind::Wake
            | Kind::Offer
            | Kind::Project
            | Kind::Cloud
            | Kind::Meant
            | Kind::Off => Answers::Voice,
        }
    }
}

/// A button for one thing a question offers beyond its own answers: a cheaper set (`switch`), another system
/// (`hand`), and at a budget's end the person's own key (`own`) and waiting (`wait`). None for an offer of a kind no
/// tap answers: a page of DuoWave's cabinet is opened by the screen itself (`account_page`).
pub fn offer_tap(offer: &super::works::Offer) -> Option<(super::ready::Answer, String)> {
    use super::ready::Answer;
    match offer.kind.as_str() {
        "switch" => Some((Answer::Switch, crate::tr!(works::switch_to_title, title = offer.title))),
        "hand" => Some((Answer::HandTo { to: offer.id.clone() }, crate::tr!(works::hand_it_to, title = offer.title))),
        "own" => Some((Answer::OwnKey, crate::tr!(works::on_own_key))),
        "wait" => Some((Answer::Wait, crate::tr!(works::wait))),
        _ => None,
    }
}

/// An offer that is a place of the home's account at DuoWave, not an answer to the hub (stage 3 of
/// docs/plans/cloud-subscription.md): `topup` and `plans` are pages of the cabinet, `key` is where a key of the
/// person's own is chosen in «Мышление». The screen that can open it shows the offer's own words on its button.
pub fn account_page(offer: &super::works::Offer) -> Option<&'static str> {
    match offer.kind.as_str() {
        "topup" => Some("topup"),
        "plans" => Some("plans"),
        "key" => Some("key"),
        _ => None,
    }
}

/// What was asked for before the question, done once it is answered: the wish of «Поправить … или новую?», the change
/// of «Сделать свою копию?».
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pending {
    pub text: String,
    pub title: Option<String>,
    pub face: Option<super::works::Face>,
    pub thing: Option<String>,
    /// «Какую?»: the action that waits (`add`, `status`, `show`, `desk`, `details`, `stop`) and the works to choose
    /// from, in the order they were named.
    pub act: Option<String>,
    pub choices: Vec<String>,
    /// The names of `choices` as the question said them, in the same order.
    pub names: Vec<String>,
    /// The question as it was said, for the reader.
    pub question: Option<String>,
    /// «Добавить туда или начать новую?» of a work system: where the new work begins.
    pub in_system: Option<InSystem>,
}

/// Where a work of a system begins: the system, the work folder, and its name as said.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InSystem {
    pub system: String,
    pub folder: String,
    pub folder_name: String,
}

/// One device's question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The work it is about; empty for an app no work names (a built-in one's copy).
    pub work: String,
    pub kind: Kind,
    /// «Подробнее» says the details and asks again once.
    pub again: bool,
    /// What waits for the answer to be done.
    pub pending: Option<Pending>,
    asked: Instant,
}

impl Question {
    /// How long ago it was asked.
    pub fn age(&self) -> Duration {
        self.asked.elapsed()
    }
}

/// The face's offer on a device, and whether its end was told already.
#[derive(Debug, Clone)]
struct Offered {
    offer: Question,
    /// A reply past its time was written down once (`offer_reply`).
    late_told: bool,
}

/// The questions of every device.
#[derive(Default)]
pub struct Asked {
    open: Arc<Mutex<HashMap<String, Question>>>,
    silence: Arc<OnceLock<OnSilence>>,
    /// The face's last offer on each device (`Kind::Offer`), kept past its time for `OFFER_KEPT`.
    offers: Arc<Mutex<HashMap<String, Offered>>>,
    /// What each device's phrase being answered now is to what was said before it.
    marks: Arc<Mutex<HashMap<String, Mark>>>,
    /// The agents' calls that run now, each with the question the home raised on it and whose words it was raised on.
    calls: Mutex<HashMap<String, Option<(super::Origin, Question)>>>,
    /// The next call's number.
    next_call: std::sync::atomic::AtomicU64,
}

/// What a device's phrase being answered now is to what was said before it (stage 5 of
/// docs/plans/agent-first-decisions.md), as it came — before any step answered or let go of a question.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mark {
    /// The phrase.
    pub text: String,
    /// It was said over the answer before it and cut it.
    pub cut: bool,
    /// It is only a yes («угу», «да-да»), or only a no.
    pub yes: bool,
    pub no: bool,
    /// Something waited for an answer when it came: a question, an offer still open, a hand's «да».
    pub waited: bool,
}

impl Mark {
    /// A bare yes to nothing: it agrees to no offer and no question, and starts or adds nothing.
    pub fn agrees_to_nothing(&self) -> bool {
        self.yes && !self.waited
    }
}

/// The face's offer on a device as the picture and the turn read it: the offer, whether a yes still answers it, and
/// how long it has left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferNow {
    pub offer: Question,
    pub open: bool,
    pub left: Duration,
}

impl Asked {
    fn questions(&self) -> std::sync::MutexGuard<'_, HashMap<String, Question>> {
        self.open.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Who hears a question that ended without an answer.
    pub fn on_silence(&self, hear: OnSilence) {
        let _ = self.silence.set(hear);
    }

    /// The question waits its time: still the same and unanswered then — it ended silent.
    fn expire_later(&self, device: &str, asked: Instant) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        let (open, silence, device) = (self.open.clone(), self.silence.clone(), device.to_string());
        handle.spawn(async move {
            tokio::time::sleep(answer_for(&device)).await;
            let ended = {
                let mut questions = open.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                match questions.get(&device) {
                    Some(question) if question.asked == asked => questions.remove(&device),
                    _ => None,
                }
            };
            if let (Some(question), Some(hear)) = (ended, silence.get()) {
                hear(&device, &question);
            }
        });
    }

    fn put(&self, device: &str, question: Question) {
        self.put_unless(device, question, |_| false);
    }

    /// Puts the question unless one that is open somewhere in the home `stands`: looked at and put under one lock, so
    /// nothing is asked in between. Whether it was put.
    fn put_unless(&self, device: &str, question: Question, stands: impl Fn(&Question) -> bool) -> bool {
        let asked = question.asked;
        let mut questions = self.questions();
        if questions.values().any(stands) {
            return false;
        }
        // One window for the home (docs/plans/audio-interface-3.md, part Н, «Н3»): a window opened on one device
        // closes the others — a phrase without the word goes to the one spoken with last. A question so closed was
        // not answered: it ends silent, and its reminder comes after the next talk as for any other.
        let others: Vec<String> = questions.keys().filter(|other| other.as_str() != device).cloned().collect();
        let closed: Vec<(String, Question)> =
            others.into_iter().filter_map(|other| questions.remove(&other).map(|question| (other, question))).collect();
        questions.insert(device.to_string(), question);
        drop(questions);
        if let Some(hear) = self.silence.get() {
            for (other, question) in &closed {
                hear(other, question);
            }
        }
        self.expire_later(device, asked);
        true
    }

    /// The device was asked now: its earlier question, if any, is not awaited any more.
    pub fn ask(&self, device: &str, work: &str, kind: Kind, again: bool) {
        self.put(device, Question { work: work.to_string(), kind, again, pending: None, asked: Instant::now() });
    }

    /// The device was asked now about a wish or a change that waits for the answer.
    pub fn ask_with(&self, device: &str, work: &str, kind: Kind, pending: Pending) {
        self.put(
            device,
            Question { work: work.to_string(), kind, again: false, pending: Some(pending), asked: Instant::now() },
        );
    }

    fn calls(&self) -> std::sync::MutexGuard<'_, HashMap<String, Option<(super::Origin, Question)>>> {
        self.calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// An agent's call begins: what `Origin::call` carries while it runs. Whoever began it ends it (`end_call`).
    pub fn begin_call(&self) -> String {
        let id = format!("call-{}", self.next_call.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        self.calls().insert(id.clone(), None);
        id
    }

    /// The call is over: a question asked from here on in its name is the device's, as any other.
    pub fn end_call(&self, call: &str) {
        self.calls().remove(call);
    }

    /// The question the home raised on this call, and whose words it was raised on.
    pub fn of_call(&self, call: &str) -> Option<(super::Origin, Question)> {
        self.calls().get(call).cloned().flatten()
    }

    /// The home has a question about what `origin` asked for: whose it is depends on who asked. A person's phrase — its
    /// device's, which hears the answer. An agent's call that runs now — the call's.
    pub fn ask_from(&self, origin: &super::Origin, work: &str, kind: Kind, pending: Pending) {
        if let Some(call) = &origin.call {
            if let Some(asked) = self.calls().get_mut(call) {
                let question =
                    Question { work: work.into(), kind, again: false, pending: Some(pending), asked: Instant::now() };
                *asked = Some((origin.clone(), question));
                return;
            }
        }
        self.ask_with(&origin.device, work, kind, pending);
    }

    /// Takes the question of `origin` about this work, wherever it was raised: its call's, else its device's.
    pub fn take_from(&self, origin: &super::Origin, work: &str) -> Option<Question> {
        if let Some(call) = &origin.call {
            if let Some(asked) = self.calls().get_mut(call) {
                return asked.take_if(|(_, question)| question.work == work).map(|(_, question)| question);
            }
        }
        self.take_of(&origin.device, work)
    }

    /// The question said with a work's beginning («Что-то ещё добавить?»). The work goes on by itself meanwhile, and a
    /// quick one may have asked its own by now («На стол или примерить?»): that one is the later and stays, else a «да»
    /// would answer the wrong question. Whether it was asked.
    pub fn ask_begun(&self, device: &str, work: &str, kind: Kind, pending: Pending) -> bool {
        let question =
            Question { work: work.to_string(), kind, again: false, pending: Some(pending), asked: Instant::now() };
        self.put_unless(device, question, |open| open.work == work)
    }

    /// The device's question about this work is asked once more, with what waits for its answer: a yes to it did not
    /// count yet, and the person was told how to give it (talk/allow.rs).
    pub fn renew(&self, device: &str, work: &str) {
        let asked = Instant::now();
        let mut questions = self.questions();
        let Some(question) = questions.get_mut(device).filter(|question| question.work == work) else { return };
        question.asked = asked;
        drop(questions);
        self.expire_later(device, asked);
    }

    /// The answer came: the question, with what waited for it, is not awaited any more.
    pub fn take(&self, device: &str) -> Option<Question> {
        self.questions().remove(device)
    }

    /// Takes the device's question only when it is about this work: an answer given by a button on the page
    /// «Работы» leaves the device's question about another thing open.
    pub fn take_of(&self, device: &str, work: &str) -> Option<Question> {
        let mut questions = self.questions();
        match questions.get(device) {
            Some(question) if question.work == work => questions.remove(device),
            _ => None,
        }
    }

    /// The question of a work goes from every device: it was answered elsewhere.
    pub fn forget(&self, work: &str) {
        self.questions().retain(|_, question| question.work != work);
    }

    /// The device's question while its answer is awaited, whoever asked it — the layer or the brain.
    pub fn open_any(&self, device: &str) -> Option<Question> {
        let mut questions = self.questions();
        match questions.get(device) {
            Some(question) if question.asked.elapsed() < answer_for(device) => Some(question.clone()),
            Some(_) => {
                questions.remove(device);
                None
            }
            None => None,
        }
    }

    /// The layer's question of the device while its answer is awaited: the brain's own is the brain's to read.
    pub fn open(&self, device: &str) -> Option<Question> {
        self.open_any(device).filter(|question| question.kind != Kind::Talk)
    }

    /// The answer came: the question is not awaited any more.
    pub fn answered(&self, device: &str) {
        self.questions().remove(device);
    }

    fn offers(&self) -> std::sync::MutexGuard<'_, HashMap<String, Offered>> {
        self.offers.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The face offered on a device to give `task` to the home's agent, said as `text`; `continues` — the work it
    /// would go on with. It takes the place of the device's earlier offer.
    pub fn offer(&self, device: &str, text: &str, task: &str, continues: Option<&str>) {
        let pending = Pending {
            text: task.to_string(),
            question: Some(text.to_string()),
            thing: continues.map(str::to_string),
            ..Pending::default()
        };
        let offer = Question {
            work: String::new(),
            kind: Kind::Offer,
            again: false,
            pending: Some(pending),
            asked: Instant::now(),
        };
        self.offers().insert(device.to_string(), Offered { offer, late_told: false });
    }

    /// The device's offer while it is kept: open (a yes answers it) or past its time.
    pub fn offer_now(&self, device: &str) -> Option<OfferNow> {
        let mut offers = self.offers();
        let offered = offers.get(device)?;
        let age = offered.offer.age();
        if age >= OFFER_KEPT {
            offers.remove(device);
            return None;
        }
        let left = offer_for(device).saturating_sub(age);
        Some(OfferNow { offer: offered.offer.clone(), open: !left.is_zero(), left })
    }

    /// The device's offer while a yes answers it.
    pub fn offer_open(&self, device: &str) -> Option<Question> {
        self.offer_now(device).filter(|now| now.open).map(|now| now.offer)
    }

    /// A bare yes or no came on the device: its offer as it stands, once for one past its time — None when there is
    /// none, or its late reply was told already. A no takes an open offer away; a yes leaves it for the face, whose
    /// `work_start` takes it.
    pub fn offer_reply(&self, device: &str, yes: bool) -> Option<OfferNow> {
        let now = self.offer_now(device)?;
        let mut offers = self.offers();
        let offered = offers.get_mut(device)?;
        if !now.open {
            if offered.late_told {
                return None;
            }
            offered.late_told = true;
        } else if !yes {
            offers.remove(device);
        }
        Some(now)
    }

    /// The device's open offer is answered by what was done: taken away.
    pub fn take_offer(&self, device: &str) -> Option<Question> {
        let open = self.offer_open(device)?;
        self.offers().remove(device);
        Some(open)
    }

    /// A phrase cut the device's answer, which began at `since`: what was asked or offered there before it is
    /// closed — the phrase answers nothing said before the cut. What the cut answer itself asked or offered stays. A
    /// question so closed was not answered: it ends silent, and its reminder comes later as for any other.
    pub fn close_before(&self, device: &str, since: Instant) {
        let closed = {
            let mut questions = self.questions();
            match questions.get(device) {
                Some(question) if question.asked < since => questions.remove(device),
                _ => None,
            }
        };
        {
            let mut offers = self.offers();
            if offers.get(device).is_some_and(|offered| offered.offer.asked < since) {
                offers.remove(device);
            }
        }
        if let (Some(question), Some(hear)) = (closed, self.silence.get()) {
            hear(device, &question);
        }
    }

    /// What the device's phrase being answered now is (set as each phrase comes, before any step).
    pub fn mark(&self, device: &str, mark: Mark) {
        self.marks.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(device.to_string(), mark);
    }

    /// What the device's phrase `text` is, when it is the phrase marked last there; else nothing is known of it.
    pub fn mark_of(&self, device: &str, text: &str) -> Mark {
        let marks = self.marks.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        marks.get(device).filter(|mark| mark.text.trim() == text.trim()).cloned().unwrap_or_default()
    }

    /// Whether anything said on the device waits for its answer: a question, or an offer still open.
    pub fn waits(&self, device: &str) -> bool {
        self.open_any(device).is_some() || self.offer_open(device).is_some()
    }

    /// For a test: the device's offer was made this long ago.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_offer_age(&self, device: &str, age: Duration) {
        if let (Some(offered), Some(asked)) = (self.offers().get_mut(device), Instant::now().checked_sub(age)) {
            offered.offer.asked = asked;
        }
    }

    /// For a test: the device's question was asked this long ago.
    #[cfg(test)]
    pub fn set_age(&self, device: &str, age: Duration) {
        if let Some(question) = self.questions().get_mut(device) {
            question.asked = Instant::now() - age;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kinds as the enum names them, read from this file's source: a kind added there is checked below too.
    fn kinds_in_source() -> Vec<String> {
        let source = include_str!("asked.rs");
        let body = source.split("pub enum Kind {").nth(1).and_then(|rest| rest.split("\n}").next()).expect("the enum");
        body.lines()
            .map(str::trim)
            .filter(|line| !line.starts_with("//") && !line.starts_with('#'))
            .filter_map(|line| line.strip_suffix(','))
            .filter(|name| name.chars().next().is_some_and(char::is_uppercase))
            .map(str::to_string)
            .collect()
    }

    /// The stage's hand check of 11.12, finding 9: every kind of question says how it is answered on a screen, in one
    /// place. A kind a work keeps has its own answers, each one a tap carries and the layer reads back, and says when
    /// the work takes them; any other says that only a phrase answers it.
    #[test]
    fn every_kind_has_its_answers_or_says_only_a_phrase_answers_it() {
        let named: Vec<String> = Kind::ALL.iter().map(|kind| format!("{kind:?}")).collect();
        assert_eq!(named, kinds_in_source(), "Kind::ALL is every kind of the enum, in its order");
        let things = [None, Some(super::super::works::Face::Theme), Some(super::super::works::Face::Skill)];
        for kind in Kind::ALL {
            for thing in things {
                match kind.answers(thing) {
                    Answers::Voice => {}
                    Answers::Taps { taps, .. } => {
                        let own: Vec<_> = taps
                            .iter()
                            .filter_map(|tap| match tap {
                                ByTap::Own(answer, text) => Some((answer, text)),
                                ByTap::Offers => None,
                            })
                            .collect();
                        assert!(!own.is_empty() || taps.contains(&ByTap::Offers), "{kind:?}: no answers");
                        assert!(own.len() <= 4, "{kind:?}: more answers than a card has buttons");
                        assert!(taps.iter().filter(|tap| **tap == ByTap::Offers).count() <= 1, "{kind:?}");
                        for (answer, text) in own {
                            assert!(!text.trim().is_empty(), "{kind:?}: {answer:?} has no words");
                            let word = answer.word().unwrap_or_else(|| panic!("{kind:?}: {answer:?} no tap gives"));
                            assert_eq!(super::super::ready::Answer::of_word(word, None).as_ref(), Some(answer));
                        }
                    }
                }
            }
        }
        // A question a work keeps after «Готово», a limit's and a hand-over's: answered by taps.
        for kind in
            [Kind::Ready, Kind::Unfinished, Kind::Permission, Kind::Wait, Kind::Budget, Kind::Hand, Kind::Question]
        {
            assert!(matches!(kind.answers(None), Answers::Taps { .. }), "{kind:?}");
        }
    }

    #[test]
    fn a_device_has_one_question_for_a_short_while() {
        let asked = Asked::default();
        assert_eq!(asked.open("kitchen"), None);
        asked.ask("kitchen", "3", Kind::Ready, false);
        assert_eq!(
            asked.open("kitchen").map(|question| (question.work, question.kind)),
            Some(("3".into(), Kind::Ready))
        );
        assert_eq!(asked.open("hall"), None, "another device was not asked");
        asked.ask("kitchen", "3", Kind::Delete, false);
        assert_eq!(asked.open("kitchen").map(|question| question.kind), Some(Kind::Delete), "the newer question");
        asked.set_age("kitchen", ANSWER_FOR);
        assert_eq!(asked.open("kitchen"), None, "too late: the phrase is not its");
        asked.ask("kitchen", "4", Kind::Unfinished, false);
        asked.answered("kitchen");
        assert_eq!(asked.open("kitchen"), None);
    }

    /// The question of a work's beginning never takes the place of one the work asked since, on this device or another;
    /// a question about another work gives way, as to any newer one.
    #[test]
    fn the_question_of_the_beginning_gives_way_to_the_works_own() {
        let asked = Asked::default();
        let open = |device: &str| asked.open(device).map(|question| (question.work, question.kind));
        asked.ask("kitchen", "3", Kind::Ready, false);
        assert!(!asked.ask_begun("kitchen", "3", Kind::Extra, Pending::default()));
        assert_eq!(open("kitchen"), Some(("3".into(), Kind::Ready)));
        assert!(!asked.ask_begun("hall", "3", Kind::Extra, Pending::default()), "said in the kitchen meanwhile");
        assert_eq!((open("kitchen"), open("hall")), (Some(("3".into(), Kind::Ready)), None));
        assert!(asked.ask_begun("kitchen", "4", Kind::Extra, Pending::default()));
        assert_eq!(open("kitchen"), Some(("4".into(), Kind::Extra)));
    }

    #[test]
    fn the_brains_question_is_the_devices_but_not_the_layers_to_read() {
        let asked = Asked::default();
        asked.ask(crate::talk::COMPUTER, "", Kind::Talk, false);
        assert_eq!(asked.open(crate::talk::COMPUTER), None, "the layer's rules do not read the brain's question");
        assert_eq!(asked.open_any(crate::talk::COMPUTER).map(|question| question.kind), Some(Kind::Talk));
        asked.set_age(crate::talk::COMPUTER, ANSWER_FOR);
        assert!(asked.open_any(crate::talk::COMPUTER).is_some(), "the computer's question waits longer");
        asked.set_age(crate::talk::COMPUTER, COMPUTER_ANSWER_FOR);
        assert_eq!(asked.open_any(crate::talk::COMPUTER), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_question_nobody_answered_in_its_time_ends_silent_and_one_answered_does_not() {
        let asked = Asked::default();
        let silent: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let heard = silent.clone();
        asked.on_silence(Arc::new(move |device: &str, question: &Question| {
            heard.lock().unwrap().push((device.to_string(), question.work.clone()));
        }));
        asked.ask("kitchen", "3", Kind::Ready, false);
        asked.ask("hall", "4", Kind::Ready, false);
        asked.take("hall");
        tokio::time::sleep(ANSWER_FOR + Duration::from_millis(10)).await;
        tokio::task::yield_now().await;
        assert_eq!(*silent.lock().unwrap(), [("kitchen".to_string(), "3".to_string())]);
        assert_eq!(asked.open("kitchen"), None);
    }

    #[test]
    fn one_window_for_the_home_a_question_on_one_device_closes_the_others() {
        let asked = Asked::default();
        let silent: Arc<Mutex<Vec<String>>> = Arc::default();
        let heard = silent.clone();
        asked.on_silence(Arc::new(move |device: &str, _question: &Question| {
            heard.lock().unwrap().push(device.to_string())
        }));
        asked.ask("kitchen", "3", Kind::Ready, false);
        asked.ask(crate::talk::COMPUTER, "4", Kind::Extra, false);
        assert_eq!(asked.open("kitchen"), None, "the window went to the computer");
        assert_eq!(asked.open(crate::talk::COMPUTER).map(|question| question.work), Some("4".into()));
        assert_eq!(
            *silent.lock().unwrap(),
            ["kitchen"],
            "the station's question was not answered: it is reminded later"
        );
    }

    /// Stage 5 of docs/plans/agent-first-decisions.md: the face's offer waits two minutes on a speaker and ten on the
    /// computer, apart from the device's question; past its time a yes answers nothing and it is told once.
    #[test]
    fn an_offer_waits_its_own_time_apart_from_the_question_and_a_late_yes_is_told_once() {
        let asked = Asked::default();
        asked.offer("kitchen", "Могу поручить агенту собрать план по дням.", "собери план переезда по дням", None);
        assert_eq!(asked.open_any("kitchen"), None, "an offer holds no window");
        let open = asked.offer_open("kitchen").expect("open");
        assert_eq!(open.kind, Kind::Offer);
        assert_eq!(open.pending.as_ref().map(|pending| pending.text.as_str()), Some("собери план переезда по дням"));
        assert!(asked.waits("kitchen"));
        asked.set_offer_age("kitchen", OFFER_FOR);
        assert_eq!(asked.offer_open("kitchen"), None, "past its time on a speaker");
        assert!(!asked.waits("kitchen"));
        let late = asked.offer_reply("kitchen", true).expect("told once");
        assert!(!late.open);
        assert_eq!(asked.offer_reply("kitchen", true), None, "a late reply is told once");
        assert!(asked.offer_now("kitchen").is_some(), "kept for the picture's «no longer open»");

        asked.offer(crate::talk::COMPUTER, "Хотите, я поручу это агенту?", "сравни тарифы", Some("3"));
        asked.set_offer_age(crate::talk::COMPUTER, OFFER_FOR);
        assert!(asked.offer_open(crate::talk::COMPUTER).is_some(), "the computer's offer waits longer");
        assert!(asked.offer_reply(crate::talk::COMPUTER, false).is_some_and(|now| now.open));
        assert_eq!(asked.offer_now(crate::talk::COMPUTER), None, "a no takes it away");
        asked.offer(crate::talk::COMPUTER, "Поручить агенту?", "сравни тарифы", None);
        assert!(asked.take_offer(crate::talk::COMPUTER).is_some());
        assert_eq!(asked.offer_now(crate::talk::COMPUTER), None);
    }

    /// A phrase that cut the answer closes what was asked or offered before that answer; what the cut answer asked
    /// itself stays.
    #[test]
    fn a_cut_closes_what_was_asked_and_offered_before_the_cut_answer() {
        let asked = Asked::default();
        asked.offer(crate::talk::COMPUTER, "Могу поручить агенту.", "план", None);
        asked.ask(crate::talk::COMPUTER, "3", Kind::Ready, false);
        // The cut answer began after both.
        let began = Instant::now() + Duration::from_millis(1);
        asked.close_before(crate::talk::COMPUTER, began);
        assert_eq!(asked.offer_now(crate::talk::COMPUTER), None);
        assert_eq!(asked.open_any(crate::talk::COMPUTER), None);
        let began = Instant::now();
        asked.ask_with(crate::talk::COMPUTER, "", Kind::Talk, Pending::default());
        asked.offer(crate::talk::COMPUTER, "Поручить агенту?", "план", None);
        asked.close_before(crate::talk::COMPUTER, began);
        assert!(asked.open_any(crate::talk::COMPUTER).is_some() && asked.offer_open(crate::talk::COMPUTER).is_some());
        let mark = Mark { text: "Угу.".into(), cut: true, yes: true, ..Mark::default() };
        asked.mark(crate::talk::COMPUTER, mark.clone());
        assert!(!asked.mark_of("kitchen", "Угу.").cut, "another device's phrase");
        assert_eq!(asked.mark_of(crate::talk::COMPUTER, "Угу."), mark);
        assert!(mark.agrees_to_nothing());
        assert_eq!(asked.mark_of(crate::talk::COMPUTER, "Другая фраза"), Mark::default(), "not the phrase marked");
    }
}
