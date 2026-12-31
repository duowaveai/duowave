//! `TalkLayer` (docs/plans/audio-interface.md, «Слой разговора»): one service per gateway, its state per device —
//! the records of works, what the brain knows now. Executors report to it; the brain's request reads its block; the
//! panel reads its works. (`Talk` in this module is the answer on its way — the mic mode's name.)

use std::sync::{Arc, OnceLock, PoisonError, RwLock, Weak};

use super::executor::{Began, Executor, Presence, Report};
use super::now::{self, Sources};
use super::pack;
pub use super::works::{End, Kept, NewWork, Outcome, Work, WorkResult, WorkState, Works, APP};
use crate::core::events::{EventBus, GatewayEvent};
use crate::dialog::{ShortMemory, TalkOf};
use crate::memory::text::Lang;
use crate::storage::Db;
use crate::utils::time::now_ms;

/// The apps that are on, for the block: their ids and titles — «Погода [weather]», so a thing is named by its id —,
/// and whether each runs on the home's Турбо.
pub type Desk = Arc<dyn Fn() -> Vec<DeskApp> + Send + Sync>;
/// What the home lacks and how to get it, each a sentence for the model.
pub type Missing = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// An app that is on, as the block names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskApp {
    pub id: String,
    pub title: String,
    /// Its code runs on the home's Турбо (a face here, docs/plans/home-and-devices.md, stage 5б).
    pub turbo: bool,
    /// The names of its tools for the brain: the reader leaves a wish such an app does to the conversation.
    pub tools: Vec<String>,
}

/// The language a device's character speaks: its pack's words for the phrases and the block.
pub type Langs = Arc<dyn Fn(&str) -> Lang + Send + Sync>;

/// A countdown timer that runs: its name, its seconds in all and left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Countdown {
    pub name: Option<String>,
    pub seconds: u64,
    pub left: u64,
}

/// The countdown timers of a device now.
pub type Countdowns = Arc<dyn Fn(&str) -> Vec<Countdown> + Send + Sync>;

/// The house's Турбо as the talk wakes one («Разбудить?», src/home/turbo_devices.rs gives it — a floor above).
pub trait TurboWake: Send + Sync {
    /// A Турбо's name in the house.
    fn name_of(&self, helper: &str) -> Option<String>;
    /// Wakes it over the home network and waits as long as a station's answer can: whether it is on the line again.
    fn wake_for_voice<'a>(&'a self, helper: &'a str) -> futures::future::BoxFuture<'a, Result<bool, String>>;
}

/// Switches an agent's skill on or off by its name; why not, in words.
pub type SkillSwitch = Arc<dyn Fn(&str, bool) -> Result<(), String> + Send + Sync>;

/// What a card shows of a work beside its record (`TalkLayer::work_notes`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkNotes {
    /// Its task's name, as the person sees it in «Задачи»: a later run's own title is made of the words it was given.
    pub name: String,
    /// Where a going work is, in its executor's own words.
    pub step: Option<String>,
    /// The work system that shows it in its own window: its title (docs/plans/onboarding-computer.md, part I).
    pub opens: Option<String>,
    /// It can be stopped from here.
    pub stops: bool,
    /// What an ended one came to, or why it did not come out.
    pub came_to: Option<String>,
}

/// A kind of answer as the quick model is told of it: a skill's `metadata.answer` and `metadata.quick`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickAnswer {
    pub kind: String,
    pub words: String,
    pub on: bool,
}

/// The kinds the quick model shows itself (`show_in_chat`, `show_card`); the others an agent makes.
pub const MEDIA: &str = "media";
pub const CARD: &str = "card";

/// The phones' calls as the gateway keeps them (docs/plans/phone-ear.md, stage 2). A phone's ear lives only while its
/// call is open: what comes later is a card in the chat, never said (docs/plans/voiced-results.md, rule 3).
pub trait PhoneEars: Send + Sync {
    /// The phone's call is open now.
    fn open(&self, device: &str) -> bool;
    /// The phone the computer's person talks on now, their computer silent meanwhile. None: they are at the computer.
    fn computer_moved(&self) -> Option<String>;
}

pub type QuickAnswers = Arc<dyn Fn() -> Vec<QuickAnswer> + Send + Sync>;

pub struct TalkLayer {
    /// Itself, for what it does later: the queue moves on its own timer.
    pub(super) me: Weak<TalkLayer>,
    /// The works, as the executors of every floor see them (the MCP's background tools: src/mcp/talk_work.rs).
    pub works: Works,
    /// One's own words for the actions on works, and where they are kept (talk/own_words.rs, stage 7).
    pub(super) own_words: RwLock<Vec<super::own_words::OwnWord>>,
    /// Each device's last phrase as heard: a work system named in it, when the model did not pass it on (the hand
    /// check of 27.11).
    pub(super) last_heard: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// Where the person spoke last and when, and whether this computer has a voice of its own: where a question that
    /// waited is said aloud (aloud.rs).
    pub(super) spoke_last: std::sync::Mutex<Option<(String, u64)>>,
    pub(super) ear_here: std::sync::atomic::AtomicBool,
    /// Each device's files attached at the chat's line lately, the newest last (attach.rs): «Сейчас» names them.
    files: std::sync::Mutex<std::collections::HashMap<String, Vec<super::attach::ChatFile>>>,
    /// The files that go with a device's phrases to an agent, each by when its phrase was said.
    with: std::sync::Mutex<std::collections::HashMap<String, Vec<(u64, super::attach::ChatFile)>>>,
    /// What each talk is about now (subject.rs).
    pub(super) subjects: super::subject::Subjects,
    /// The gateway's settings, once they stand (`keep_words_in`): one's own words are kept there, and the admin's
    /// «Поручать агенту» for the household's voice is read there.
    pub(super) settings: OnceLock<Arc<crate::settings::SettingsService>>,
    /// The question each device was just asked (asked.rs).
    pub asked: super::asked::Asked,
    pub(crate) events: EventBus,
    executors: RwLock<Vec<Arc<dyn Executor>>>,
    pub(super) desk: OnceLock<Desk>,
    /// The countdown timers that run on a device (the reader's picture, reader.rs).
    pub(super) countdowns: OnceLock<Countdowns>,
    /// What the home lacks and how to get it, in sentences: an app waiting for its setting and no connection of its
    /// kind (docs/plans/connections.md, «Apps and connections of one kind»).
    missing: OnceLock<Missing>,
    /// The kinds of answers of this home in a few words each (`quick_answers`).
    quick_answers: OnceLock<QuickAnswers>,
    /// What lays an answer out as a card when nobody showed one (card_check.rs).
    cards: OnceLock<Arc<super::card_check::Cards>>,
    /// Where a station says «Готово» (ready.rs), once the session registry stands.
    pub(super) turns: RwLock<Option<Arc<dyn crate::ear::TurnStation>>>,
    /// The last new version a device's voice put on the desk at once, for «верни как было»: the thing and when.
    pub(super) edits: std::sync::Mutex<std::collections::HashMap<String, (String, u64)>>,
    /// Phrases to keep ahead in our own voice (a work's «…: готово.»), once the voice stands.
    warm: OnceLock<Arc<dyn Fn(Vec<String>) + Send + Sync>>,
    /// The short memory of the talks (the dialog's): kept past its pause while a work asked for in it goes, read for a
    /// task's doer (task_memory.rs).
    memory: OnceLock<Weak<dyn ShortMemory>>,
    /// The work a device's phrase began or added to last, and when: the panel's talk answers with it (`work`).
    touched: std::sync::Mutex<std::collections::HashMap<String, Vec<Touch>>>,
    /// The work a device's phrase acted on last (began, added to, asked about, put on the desk), and when: the history
    /// keeps its line in place of the layer's phrase (`fact_since`).
    acted: std::sync::Mutex<std::collections::HashMap<String, (String, u64)>>,
    /// What each device talked about and when: the focus's marks (talk/focus.rs).
    pub(super) talked_about: super::focus::TalkedAbout,
    /// Reads a phrase about the works before the talk (reader.rs), once the dialog stands.
    reader: OnceLock<Arc<super::reader::Reader>>,
    /// The works whose thing goes on the desk once it is ready: «на стол» was said while it was being made, and
    /// whether it was said at home.
    pub(super) planned: std::sync::Mutex<std::collections::HashMap<String, bool>>,
    /// The day (since the epoch) each device last heard how to add on the way.
    hinted: std::sync::Mutex<std::collections::HashMap<String, u64>>,
    /// What an executor said of a work as it began, until its «Делаю» takes it.
    notes: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// The works that wait for an agent (docs/plans/agent-first.md, §6): the work's id → the agent's system. Kept in
    /// memory: after a restart a queued work is interrupted like any.
    waiting_for: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// The person's words to a work that waits for its agent to go on (`pause.rs`), by the work's id. In memory: after a
    /// restart the work goes on without them, and its agent asks again.
    pub(super) words_to_go: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// The hub has settled after its start: works that wait may go on by themselves (`pause.rs`).
    pub(super) settled: std::sync::atomic::AtomicBool,
    /// The home's other computers had their time to come after the hub's start (`restarted`).
    pub(super) all_came: std::sync::atomic::AtomicBool,
    /// The works whose kept gate the person said yes to: their next try of that step goes through (`gates.rs`). In
    /// memory: the work goes on at once, and its agent tries again in a moment.
    pub(super) let_through: std::sync::Mutex<std::collections::HashMap<String, super::gates::Let>>,
    /// The hub stops (`close`): what its own stop cuts is no end of a work.
    closing: std::sync::atomic::AtomicBool,
    /// The home's devices: a sleeping Турбо is woken from here on a «да» (docs/plans/turbo-devices.md).
    house: OnceLock<Weak<dyn TurboWake>>,
    /// MagicPlace by voice (store.rs): its rule, its questions.
    pub(super) store: super::store::Store,
    /// The background tools' executor (tool_work.rs): a paid run's «да», «подробнее».
    background: OnceLock<Weak<dyn super::executor::Background>>,
    /// The works in folders' executor (folder.rs): «Новая работа».
    folders: OnceLock<Weak<super::folder::FolderExecutor>>,
    /// The executor of the work systems' works (talk/systems.rs), for a work given to a system.
    systems: OnceLock<Weak<super::systems::SystemExecutor>>,
    /// The chat (chat.rs): projects by voice, once it stands.
    chat: OnceLock<Weak<super::chat::Chat>>,
    /// The home's account at DuoWave, for the works a spent budget holds (talk/account.rs).
    pub(super) account: OnceLock<Weak<dyn super::account::AccountDesk>>,
    /// What tasks made and a person kept, with its versions (talk/results.rs).
    results: OnceLock<Arc<super::results::Results>>,
    /// The marks sent with messages (marks.rs).
    pub(super) marks: OnceLock<Arc<super::marks::Marks>>,
    /// The outbox (docs/plans/always-on.md, section 5): a work's «Готово» on a station goes through rules A.
    pub(super) outbox: OnceLock<Weak<crate::outbox::Outbox>>,
    /// «Чутьё»'s answer on a device's last phrase, waited for while it decides (docs/plans/agent-first.md, §3).
    beside: OnceLock<BesideOf>,
    /// Switches an agent's skill on or off by its name (src/agent_skills.rs): «да» to «Включить?» after a work that
    /// made one (stage 3 of docs/plans/agent-first-decisions.md).
    skills: OnceLock<SkillSwitch>,
    /// The hand-overs whose buttons stand, and the phrases given back (docs/plans/agent-first.md, §3).
    pub(super) handovers: super::handover::Handovers,
    /// The readings planned for the phrases at the door (talk/reading.rs; stage Б of
    /// docs/plans/sense-decision-models.md).
    pub(super) readings: Arc<super::reading::Readings>,
    /// The home's devices as Thinking knows them: the computer's picture says which speaker does what it cannot
    /// (stage 6 of docs/plans/agent-first-decisions.md).
    devices: OnceLock<Arc<dyn crate::door::Devices>>,
    /// The seat's checks, run as their kinds are first asked (`first::seat_checks`).
    seat_checks: OnceLock<crate::first::SeatChecks>,
    /// This gateway's «Чутьё» (`set_sense`).
    sense: RwLock<Option<Arc<crate::sense::Sense>>>,
    /// Where each device's last phrase went, and when (address.rs): a correction soon after that sends the words
    /// elsewhere is `pick.moved` (stage 7 of docs/plans/agent-first-decisions.md).
    pub(super) picks: std::sync::Mutex<std::collections::HashMap<String, super::address::Picked>>,
    /// The ends told, by the work's id: when it ended (`Work.ended_at`). A work ends once — the same end told again
    /// (two readers settling it at once, the hand check of 11.12, finding 27) is dropped, so its words are said once.
    ends: std::sync::Mutex<std::collections::HashMap<String, u64>>,
    /// When each going run was told of last, that it does something else now (doing.rs).
    pub(super) doing_told: super::doing::Told,
    /// The works whose question's answer is in the course already: its asking ended with the person's reply on it. The
    /// question taken off after that tells «answered» again, and that is no second answer (`course_event`).
    answered: std::sync::Mutex<std::collections::HashSet<String>>,
    /// What a yes to a dangerous question is judged by: what the screens show, whether it is quiet (talk/allow.rs).
    pub(super) moment_of_yes: super::allow::Moment,
    /// «Разговор» asked for in words on a device during its turn (docs/plans/continuous-talk-b.md, Б2): on or off, sent
    /// as the door's `talk` before the turn's end (`take_talk`).
    talks: std::sync::Mutex<std::collections::HashMap<String, bool>>,
    /// The devices whose talk session stands now (the door's `Told::Talk`, docs/plans/continuous-talk-b.md, Б3): a
    /// work's question is said there when it comes.
    talking: std::sync::Mutex<std::collections::HashSet<String>>,
    /// The phones' calls, once the gateway keeps them (`set_phones`).
    phones: OnceLock<Arc<dyn PhoneEars>>,
    /// The phrases «Чутьё»'s `aim` passed to the face (docs/plans/continuous-talk-b.md, Б5), by their lanes
    /// (`Origin::lane`), until their turns end: the turn's ref, and whether the face's work tools wrote what was done
    /// with it (`aim_acted`).
    aims: std::sync::Mutex<std::collections::HashMap<String, (String, bool)>>,
    /// Where «Сам или агенту» sent a phrase, by its lane, until its turn ends: the turn's ref, and what its row of `act`
    /// says then (`aim_given`).
    aim_given: super::lanes::Lanes<(String, String)>,
    /// The works that got a phrase passed by `aim` (`add`), with the phrase's ref and when: stopped within
    /// `STOPPED_SOON_MS`, the row's outcome is `stopped_soon`.
    aim_added: std::sync::Mutex<std::collections::HashMap<String, (String, u64)>>,
    /// The works' news by device (docs/plans/continuous-talk-b9.md, step 5).
    pub(super) news: super::news::News,
    /// The ready lines said last for words and wishes taken in (`taken.rs`).
    pub(super) lately: super::taken::Lately,
    /// One phrase, one act (М1 of docs/plans/continuous-talk-b9-fixes.md, fix 14): the turn each device's last act was
    /// done for, and by whom (`acts.rs`, `claim`).
    pub(super) claims: super::lanes::Lanes<(String, &'static str)>,
}

/// A work that got words and is stopped within this long: the words were likely not for it (Б5, `stopped_soon`;
/// `windows.rs`).
const STOPPED_SOON_MS: u64 = super::windows::STOPPED_SOON;

/// «Чутьё»'s answer on the phrase a device said last (docs/plans/agent-first.md, §3, «One gate»). Thinking's first
/// word and each tool of the face wait for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Beside {
    /// The face answers.
    Free,
    /// «Чутьё» said `think`: the face's round is dropped, and the turn starts again on the smart model.
    Think,
    /// The hand-over gave the phrase to the home's agent as this work: its line («Передаю агенту.») is the answer.
    Handed { work: String, said: String },
}

/// A work a phrase began or added to: which work, when (ms since the epoch), and the phrase's turn when it is known.
struct Touch {
    work: String,
    at: u64,
    turn: Option<String>,
}

/// The touches kept of each device, the newest first: as many written phrases may be answered side by side.
const TOUCHES: usize = 16;

/// The hook the agent-first way gives the layer: its answer on the last phrase of a lane (`Origin::lane`), waited for
/// while it decides.
pub type BesideOf = Arc<dyn Fn(&str) -> futures::future::BoxFuture<'static, Beside> + Send + Sync>;

/// A tool's answer when «Чутьё» said `think` (docs/plans/agent-first.md, §3): the turn starts again on the smart
/// model, so nothing begins now.
pub const AGAIN: &str = "Not done: the turn starts again on a smarter model. Say nothing.";

/// A tool's answer while the person is asked whether to give the phrase's task away: the model's words, never said.
pub const NOT_STARTED: &str = "Not started: the person is asked in the chat whether to give this task to the agent. \
                               Answer what you can now, briefly, and do not start it.";

/// How far a phrase reaches into an agent's work (docs/plans/improvements.md, item 1): a task with no folder (and words
/// to it, from its card or window), a work in a folder, an answer to an agent's question of rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentReach {
    NoFolder,
    Folder,
    Permission,
}

/// A device's conversation is remembered this long after its work last changed (`windows.rs`).
pub const REMEMBERED_MS: u64 = super::windows::REMEMBERED;

/// A work going in its record and untouched this long, its executor at nothing on it, is settled as interrupted: the
/// time a run takes to show itself after its work began, with room to spare.
pub const SETTLE_AFTER_MS: u64 = 60_000;

/// An end the hub's own stop makes (`TalkLayer::close`). A run that came to its result as the hub closed, or one the
/// person stopped, has ended.
fn cut_by_the_stop(state: WorkState) -> bool {
    matches!(state, WorkState::Failed | WorkState::Unfinished | WorkState::Interrupted)
}

/// The places only the systems' sessions were in: a folder of the home by any of its names is not one of them.
pub(super) fn places_beside(
    systems: &super::systems::SystemExecutor,
    folders: &[(String, Vec<String>)],
) -> Vec<String> {
    let named: Vec<String> = folders.iter().flat_map(|(_, names)| names).map(|name| name.to_lowercase()).collect();
    systems.places().into_iter().filter(|place| !named.contains(&place.to_lowercase())).collect()
}

impl TalkLayer {
    /// The layer over the works the table keeps: what went on when the gateway stopped is interrupted.
    pub fn new(db: Option<Arc<Db>>, events: EventBus) -> Arc<TalkLayer> {
        TalkLayer::keeping(db, events, Kept::Always)
    }

    /// The same, on a gateway that keeps the works that ended for `kept`.
    pub fn keeping(db: Option<Arc<Db>>, events: EventBus, kept: Kept) -> Arc<TalkLayer> {
        let layer = Arc::new_cyclic(|me| TalkLayer {
            me: me.clone(),
            works: Works::open_kept(db, kept),
            own_words: RwLock::new(Vec::new()),
            last_heard: std::sync::Mutex::new(std::collections::HashMap::new()),
            spoke_last: std::sync::Mutex::new(None),
            ear_here: std::sync::atomic::AtomicBool::new(false),
            files: std::sync::Mutex::new(std::collections::HashMap::new()),
            with: std::sync::Mutex::new(std::collections::HashMap::new()),
            subjects: super::subject::Subjects::default(),
            settings: OnceLock::new(),
            asked: super::asked::Asked::default(),
            store: super::store::Store::new(events.clone()),
            events,
            executors: RwLock::new(Vec::new()),
            desk: OnceLock::new(),
            countdowns: OnceLock::new(),
            missing: OnceLock::new(),
            quick_answers: OnceLock::new(),
            cards: OnceLock::new(),
            turns: RwLock::new(None),
            edits: std::sync::Mutex::new(std::collections::HashMap::new()),
            warm: OnceLock::new(),
            memory: OnceLock::new(),
            touched: std::sync::Mutex::new(std::collections::HashMap::new()),
            acted: std::sync::Mutex::new(std::collections::HashMap::new()),
            talked_about: std::sync::Mutex::new(std::collections::HashMap::new()),
            reader: OnceLock::new(),
            planned: std::sync::Mutex::new(std::collections::HashMap::new()),
            hinted: std::sync::Mutex::new(std::collections::HashMap::new()),
            notes: std::sync::Mutex::new(std::collections::HashMap::new()),
            waiting_for: std::sync::Mutex::new(std::collections::HashMap::new()),
            words_to_go: std::sync::Mutex::new(std::collections::HashMap::new()),
            settled: std::sync::atomic::AtomicBool::new(false),
            all_came: std::sync::atomic::AtomicBool::new(false),
            let_through: std::sync::Mutex::new(std::collections::HashMap::new()),
            closing: std::sync::atomic::AtomicBool::new(false),
            house: OnceLock::new(),
            background: OnceLock::new(),
            folders: OnceLock::new(),
            systems: OnceLock::new(),
            chat: OnceLock::new(),
            account: OnceLock::new(),
            results: OnceLock::new(),
            marks: OnceLock::new(),
            outbox: OnceLock::new(),
            beside: OnceLock::new(),
            skills: OnceLock::new(),
            handovers: super::handover::Handovers::default(),
            readings: Arc::default(),
            devices: OnceLock::new(),
            seat_checks: OnceLock::new(),
            sense: Default::default(),
            picks: std::sync::Mutex::new(std::collections::HashMap::new()),
            ends: std::sync::Mutex::new(std::collections::HashMap::new()),
            doing_told: super::doing::Told::default(),
            answered: std::sync::Mutex::new(std::collections::HashSet::new()),
            moment_of_yes: super::allow::Moment::default(),
            talks: std::sync::Mutex::new(std::collections::HashMap::new()),
            talking: std::sync::Mutex::new(std::collections::HashSet::new()),
            phones: OnceLock::new(),
            aims: std::sync::Mutex::new(std::collections::HashMap::new()),
            aim_given: Default::default(),
            aim_added: std::sync::Mutex::new(std::collections::HashMap::new()),
            news: super::news::News::default(),
            lately: Default::default(),
            claims: Default::default(),
        });
        // A question nobody answered in its time ends silent: the work's question says so, and waits.
        let me = Arc::downgrade(&layer);
        layer.asked.on_silence(Arc::new(move |device: &str, question: &super::asked::Question| {
            if let Some(layer) = me.upgrade() {
                layer.silent(device, question);
            }
        }));
        layer
    }

    /// The gateway's settings, once they stand (`keep_words_in`).
    pub fn settings(&self) -> Option<&Arc<crate::settings::SettingsService>> {
        self.settings.get()
    }

    pub(super) fn outbox(&self) -> Option<Arc<crate::outbox::Outbox>> {
        self.outbox.get().and_then(Weak::upgrade)
    }

    /// The outbox «Готово» goes through.
    pub fn set_outbox(&self, outbox: &Arc<crate::outbox::Outbox>) {
        let _ = self.outbox.set(Arc::downgrade(outbox));
    }

    /// A device's talk session began or ended (the door's `Told::Talk`, docs/plans/continuous-talk-b.md, Б3).
    pub fn talk_stands(&self, device: &str, on: bool) {
        let mut talking = self.talking.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if on {
            talking.insert(device.to_string());
        } else {
            talking.remove(device);
        }
    }

    /// A talk session stands on the device now: a work's question is said there when it comes.
    pub fn talks_on(&self, device: &str) -> bool {
        self.talking.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(device)
    }

    /// The phones' calls: what was asked on a phone, or on the computer whose person talks on a phone, is said there.
    pub fn set_phones(&self, phones: Arc<dyn PhoneEars>) {
        let _ = self.phones.set(phones);
    }

    /// The device whose ear says what was asked on `device`: itself; for the computer, the phone its person talks on
    /// now. One answer for every door, so a line is said by one of them.
    pub fn ear_for(&self, device: &str) -> String {
        let moved = self.phones.get().filter(|_| device == super::COMPUTER).and_then(|phones| phones.computer_moved());
        moved.unwrap_or_else(|| device.to_string())
    }

    /// The person is with the device's ear now: a talk session stands there, or it is a phone in a call.
    pub fn ear_open(&self, device: &str) -> bool {
        self.talks_on(device) || self.phones.get().is_some_and(|phones| phones.open(device))
    }

    /// Until when the person waits to hear on `device` what came of the work (docs/plans/voiced-results.md): they are in
    /// a talk there now, or their last words about it were said by voice `windows::WAITED` ago at most. It is said at
    /// night and under «Не беспокоить» too. None — nobody waits: typed, asked too long ago, or a timer's work.
    pub fn waits_until(&self, work: &Work, device: &str) -> Option<u64> {
        if super::agent_events::own_timer(&work.origin) {
            return None;
        }
        let now = now_ms();
        if self.ear_open(device) {
            return Some(now + super::windows::WAITED);
        }
        let (origin, at) = super::thinking::last_touch(work);
        let asked = origin.via == super::origin::Via::Voice && origin.timer.is_none();
        Some(at + super::windows::WAITED).filter(|until| asked && *until > now)
    }

    /// What became of a work's question as a notice (`ask:<work>`): both Thinkings tell it here.
    pub fn question_told(&self, id: &str, device: &str, outcome: crate::door::Delivery) {
        use crate::door::Delivery;
        match outcome {
            Delivery::Said => self.question_said_on(id, device),
            Delivery::Cut | Delivery::Later | Delivery::Shown | Delivery::Dropped => self.question_unsaid(id),
            // Stopped by hand: the person heard what they wanted of it.
            Delivery::Stopped | Delivery::Other => {}
        }
    }

    /// A work's question was said in full on a device as a notice (`ask:<work>`, Б3): it waits for its answer there,
    /// as a said «Готово»'s does. None — the work is gone, or asks nothing now.
    fn question_said_on(&self, id: &str, device: &str) {
        if let Some(work) = self.works.get(id).filter(|work| work.going() && work.question.is_some()) {
            self.ask_aloud(&work, device, false);
        }
    }

    /// A work's label as the face and «Чутьё» read it: «р3».
    pub fn label_of(&self, device: &str, work: &Work) -> String {
        format!("{}{}", pack::of(self.lang(device)).work.label, work.id)
    }

    /// A work stopped or asked after by «Чутьё»'s `aim` with no model (docs/plans/continuous-talk-b.md, Б4): the event
    /// `work.steered`.
    pub fn steered(&self, work: &Work, pick: &str, text: &str, origin: &crate::core::origin::Origin) {
        use crate::course::{self, kinds, Event, How};
        let Some(db) = self.works.db() else { return };
        let who = origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into());
        let event = Event::new(course::NONE, kinds::WORK_STEERED, who, How::Said)
            .text(text.to_string())
            .data(serde_json::json!({ "pick": pick, "by": "words", "device": origin.device }));
        let event =
            Event { course: work.course.clone().unwrap_or_else(|| course::NONE.into()), ..event }.work(work.id.clone());
        db.course().write(event);
    }

    /// «Чутьё»'s `act` (Б9; `aim` of Б5 before it) passed the lane's phrase of turn `about` to the face: what the face's
    /// work tools do with it goes to that row (`aim_acted`), and nothing — `home` (`aim_done`).
    pub fn aim_passed(&self, lane: &str, about: &str) {
        let mut aims = self.aims.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        aims.insert(lane.to_string(), (about.to_string(), false));
    }

    /// The words of `act` act on the phrase of turn `about` themselves (Б4, Б9): the lane's phrase is this one, and the
    /// work tool they call writes nothing more of it.
    pub fn aim_by_words(&self, lane: &str, about: &str) {
        let mut aims = self.aims.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        aims.insert(lane.to_string(), (about.to_string(), true));
    }

    /// What the face did with a phrase `act` passed it, by its work tools (Б5, Б9): `add`, `pause`, `resume`, `cancel`,
    /// `status` with the work's label, `new`. The first tool's stands. The phrase of this origin was not passed: nothing
    /// is written.
    pub fn aim_acted(&self, origin: &super::Origin, pick: &str, work: Option<&Work>) {
        let about = {
            let mut aims = self.aims.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some((about, acted)) = aims.get_mut(origin.lane()).filter(|(_, acted)| !*acted) else { return };
            *acted = true;
            about.clone()
        };
        let acted = match work {
            Some(work) => format!("{pick}:{}", self.label_of(&origin.device, work)),
            None => pick.to_string(),
        };
        if let Some(journal) = self.sense().journal() {
            journal.acted(crate::sense::Kind::Act, &about, &acted);
        }
        if let (Some(work), "add") = (work, pick) {
            let mut added = self.aim_added.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            added.retain(|_, (_, at)| now_ms().saturating_sub(*at) < STOPPED_SOON_MS);
            added.insert(work.id.clone(), (about, now_ms()));
        }
    }

    /// The face asked «какую?» of the lane's phrase `act` passed it (Б5): the row's outcome `asked`.
    pub fn aim_asked(&self, lane: &str) {
        let about =
            self.aims.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(lane).map(|(about, _)| about.clone());
        if let (Some(about), Some(journal)) = (about, self.sense().journal()) {
            journal.outcome(crate::sense::Kind::Act, &about, "asked");
        }
    }

    /// «Сам или агенту» sent a phrase away beside the act question that passed it (first.rs): a new task, or words for a
    /// work there is. Its row says so at the turn's end (`aim_done`), whichever of the two was first: a model asked
    /// `act` beside the one in use is compared with what was done, and `home` would call its right `new` a mistake.
    pub(super) fn aim_given(&self, origin: &super::Origin, pick: &super::address::Pick) {
        let (Some(turn), "sense" | "rules") = (origin.turn.as_ref(), pick.by) else { return };
        let acted = match pick.to.as_str() {
            "none" => return,
            "new" => "new".to_string(),
            work => match self.works.get(work) {
                Some(work) => format!("add:{}", self.label_of(&origin.device, &work)),
                None => return,
            },
        };
        self.aim_given.put(origin.lane(), (turn.clone(), acted));
    }

    /// The turn `about` of the lane is over (Б5): a phrase `act` passed that no work tool took went where «Сам или
    /// агенту» sent it (`aim_given`), or was the face's own — `home`. A newer phrase of the lane keeps its own.
    pub fn aim_done(&self, lane: &str, about: &str) {
        let passed = {
            let mut aims = self.aims.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match aims.get(lane) {
                Some((now, _)) if now == about => aims.remove(lane),
                _ => None,
            }
        };
        if let (Some((about, false)), Some(journal)) = (passed, self.sense().journal()) {
            let given = self.aim_given.get(lane).filter(|(turn, _)| *turn == about).map(|(_, acted)| acted);
            journal.acted(crate::sense::Kind::Act, &about, given.as_deref().unwrap_or("home"));
        }
    }

    /// A work stopped or held: one that got a phrase `act` passed within `STOPPED_SOON_MS` marks that phrase's row
    /// (Б5; a hold since Б9).
    fn aim_stopped(&self, work: &str) {
        let added = self.aim_added.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(work);
        let Some((about, _)) = added.filter(|(_, at)| now_ms().saturating_sub(*at) <= STOPPED_SOON_MS) else { return };
        if let Some(journal) = self.sense().journal() {
            journal.outcome(crate::sense::Kind::Act, &about, "stopped_soon");
        }
    }

    /// «Разговор» on the device asked for in words (the face's `talk_mode`, the words `talk.begin`): its turn's end
    /// sends it to the device (docs/plans/continuous-talk-b.md, Б2).
    pub fn want_talk(&self, device: &str, on: bool) {
        self.talks.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(device.to_string(), on);
    }

    /// The face's `talk_mode` (docs/plans/continuous-talk-b.md, Б2): «Разговор» on or off where a voice talk of ours is —
    /// the computer, a Турбо, a phone —, said by voice. Its line is the pack's.
    pub fn talk_mode(
        &self,
        origin: &crate::core::origin::Origin,
        on: bool,
    ) -> Result<String, super::work_tools::Refusal> {
        let device = origin.device.as_str();
        // A Турбо's device among the home's is `turbo:<entry>`.
        let ours = device == super::COMPUTER || crate::core::origin::is_phone(device) || device.starts_with("turbo:");
        if !ours || origin.via != crate::core::origin::Via::Voice {
            return Err(super::work_tools::Refusal::ForModel(super::work_tools::NO_TALK_HERE.to_string()));
        }
        self.want_talk(device, on);
        let words = super::pack::of(self.lang(device)).talk;
        Ok(if on { words.on } else { words.off }.to_string())
    }

    /// «Разговор» asked for on the device in this turn, taken: on, off, or nothing asked.
    pub fn take_talk(&self, device: &str) -> Option<bool> {
        self.talks.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(device)
    }

    /// The home's devices, once they are known: the computer's picture points to the speaker that can.
    pub fn set_devices(&self, devices: Arc<dyn crate::door::Devices>) {
        let _ = self.devices.set(devices);
    }

    /// This gateway's «Чутьё», once it is built.
    pub fn set_sense(&self, sense: Arc<crate::sense::Sense>) {
        *self.sense.write().unwrap_or_else(PoisonError::into_inner) = Some(sense);
    }

    /// «Чутьё» for everything the talk and Thinking ask: this gateway's own, with its models, its keys and its
    /// journal, never one of another gateway of the same program (the desktop app starts its gateway again inside
    /// itself). A layer that was given none, as in the tests, asks the program's (`sense::home`).
    pub fn sense(&self) -> Arc<crate::sense::Sense> {
        let own = self.sense.read().unwrap_or_else(PoisonError::into_inner).clone();
        own.unwrap_or_else(crate::sense::home)
    }

    /// The seat's checks, given by the gateway (`first::seat_checks`).
    pub fn set_seat_checks(&self, checks: crate::first::SeatChecks) {
        let _ = self.seat_checks.set(checks);
    }

    /// A kind of «Чутьё» is asked of the seat: its check of the seat's model runs if there is none (once).
    pub fn seat_check(&self, kind: crate::sense::Kind) {
        if let Some(checks) = self.seat_checks.get() {
            checks(kind);
        }
    }

    /// The home's devices as Thinking knows them; none known yet — none.
    pub fn home_devices(&self) -> Vec<crate::door::Device> {
        self.devices.get().map(|devices| devices.devices()).unwrap_or_default()
    }

    /// The agents' skills, once they stand: a skill a work made is switched on by the person's «да».
    pub fn set_skills(&self, switch: SkillSwitch) {
        let _ = self.skills.set(switch);
    }

    /// Switches an agent's skill on; why not, in words.
    pub(super) fn switch_skill(&self, name: &str) -> Result<(), String> {
        let switch = self.skills.get().ok_or_else(|| "no skills here".to_string())?;
        switch(name, true)
    }

    /// The works whose lines the outbox holds now (`Outbox::held_works`). None without an outbox.
    pub fn held_works(&self) -> std::collections::HashSet<String> {
        self.outbox.get().and_then(Weak::upgrade).map(|outbox| outbox.held_works()).unwrap_or_default()
    }

    /// Whether a move of the hub holds the home (`Db::held`): works wait to start, the systems are looked at after it.
    pub fn held(&self) -> bool {
        self.works.db().is_some_and(|db| db.held())
    }

    pub fn works(&self) -> &Works {
        &self.works
    }

    /// The background tools' executor joined (it added itself as an executor too).
    pub fn set_background(&self, executor: &Arc<dyn super::executor::Background>) {
        let _ = self.background.set(Arc::downgrade(executor));
    }

    pub(super) fn background(&self) -> Option<Arc<dyn super::executor::Background>> {
        self.background.get().and_then(Weak::upgrade)
    }

    /// The works in folders' executor joined (it added itself as an executor too).
    pub fn set_folders(&self, executor: &Arc<super::folder::FolderExecutor>) {
        let _ = self.folders.set(Arc::downgrade(executor));
    }

    pub fn folders(&self) -> Option<Arc<super::folder::FolderExecutor>> {
        self.folders.get().and_then(Weak::upgrade)
    }

    pub(super) fn set_systems(&self, executor: &Arc<super::systems::SystemExecutor>) {
        let _ = self.systems.set(Arc::downgrade(executor));
    }

    pub fn systems(&self) -> Option<Arc<super::systems::SystemExecutor>> {
        self.systems.get().and_then(Weak::upgrade)
    }

    /// An executor joins: from now on it reports here. One of the same name leaves: the works of a name have one doer.
    pub fn add_executor(self: &Arc<Self>, executor: Arc<dyn Executor>) {
        let me = Arc::downgrade(self);
        executor.listen(Arc::new(move |name: &'static str, report: Report| {
            if let Some(layer) = me.upgrade() {
                layer.heard(name, report);
            }
        }));
        let mut executors = self.executors.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        executors.retain(|known| known.name() != executor.name());
        executors.push(executor);
    }

    pub(super) fn executor(&self, name: &str) -> Option<Arc<dyn Executor>> {
        let executors = self.executors.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        executors.iter().find(|executor| executor.name() == name).cloned()
    }

    /// Who keeps a work's thing, and the work as that keeper reads it (stage 3 of docs/plans/agent-first-decisions.md:
    /// a result is shown by what it is, not by who made it). A work's own executor and target; an agent's work that
    /// made a draft at the bench — the Workshop, with that draft as the target and its face: the check, the try-on and
    /// «На стол?» are the draft's, whoever made it.
    pub(super) fn keeper(&self, work: &Work) -> Option<(Arc<dyn Executor>, Work)> {
        if let Some(draft) = work.bench_draft() {
            let workshop = self.executor(super::works::WORKSHOP)?;
            let mut view = work.clone();
            view.target = Some(draft.id.clone());
            view.face = super::works::made::face(&draft.kind).or(view.face);
            return Some((workshop, view));
        }
        Some((self.executor(&work.executor)?, work.clone()))
    }

    /// A thing a work made or changed (`Work.made`), told: the chat draws the work's card again with it.
    pub fn made(&self, work: &str, thing: super::works::Made) -> Option<Work> {
        let work = self.keep_made(work, thing)?;
        self.told(&work, "made");
        Some(work)
    }

    /// The work's record of a thing it made, and the result it is.
    fn keep_made(&self, work: &str, thing: super::works::Made) -> Option<Work> {
        let work = self.works.made(work, thing.clone())?;
        if let Some(results) = self.results() {
            results.made(&work, &thing);
        }
        Some(work)
    }

    /// A thing a connection's tool gave to the work of this target: a result of its task
    /// (docs/plans/show-in-chat.md, stage 2).
    pub fn gave(&self, executor: &str, target: &str, piece: &super::given::Piece) {
        let place = self.chat().and_then(|chat| chat.given().and_then(|given| given.file(piece)));
        let (Some(place), Some(results)) = (place, self.results()) else { return };
        if let Some(work) = self.works.of_target(executor, target) {
            results.gave(&work, piece, &place);
            self.told(&work, "made");
        }
    }

    /// The home's results, once the gateway has given them.
    pub fn results(&self) -> Option<&Arc<super::results::Results>> {
        self.results.get()
    }

    pub fn set_results(&self, results: Arc<super::results::Results>) {
        let _ = self.results.set(results);
    }

    /// What the works of an older version made is kept as results (`older.rs`), once the results can read the files.
    pub fn keep_older(&self) {
        let Some(results) = self.results() else { return };
        for work in self.works.take_older().iter().filter_map(|id| self.works.get(id)) {
            results.of_older(&work);
        }
    }

    /// The apps on the desk, once the plugins stand.
    pub fn set_desk(&self, desk: Desk) {
        let _ = self.desk.set(desk);
    }

    /// The countdown timers of a device, once the skills stand.
    pub fn set_countdowns(&self, countdowns: Countdowns) {
        let _ = self.countdowns.set(countdowns);
    }

    /// What the home lacks, once the plugins and the connections stand.
    pub fn set_missing(&self, missing: Missing) {
        let _ = self.missing.set(missing);
    }

    /// The kinds of answers for the quick model, once the home's skills stand.
    pub fn set_quick_answers(&self, answers: QuickAnswers) {
        let _ = self.quick_answers.set(answers);
    }

    /// What an answer may be beside words, those switched off too: one rule for the quick model and the agents
    /// (docs/plans/show-in-chat.md, section 7).
    pub fn quick_answers(&self) -> Vec<QuickAnswer> {
        self.quick_answers.get().map(|answers| answers()).unwrap_or_default()
    }

    /// What makes a card of an answer that came without one.
    pub fn set_cards(&self, cards: super::card_check::Cards) {
        let _ = self.cards.set(Arc::new(cards));
    }

    pub fn cards(&self) -> Option<Arc<super::card_check::Cards>> {
        self.cards.get().cloned()
    }

    /// MagicPlace by voice, once the catalog stands: what it installs from, the switch, whether a panel listens.
    pub fn set_store(
        &self,
        catalog: std::sync::Weak<dyn super::store::StoreCatalog>,
        settings: Arc<crate::settings::SettingsService>,
        panels: super::store::Panels,
    ) {
        self.store.attach(catalog, settings, panels);
    }

    /// Who keeps phrases ahead in our own voice (src/speech/tts/phrase_cache.rs).
    pub fn set_warm(&self, warm: Arc<dyn Fn(Vec<String>) + Send + Sync>) {
        let _ = self.warm.set(warm);
    }

    /// A work began: its «…: готово.» is synthesized ahead, so the line starts at once when it is ready.
    pub(super) fn warm_ready(&self, work: &Work) {
        if let Some(warm) = self.warm.get() {
            let pack = pack::of(self.lang_of_work(work));
            warm(vec![pack::fill(pack.work.say.ready_line, &[("title", &work.title)])]);
        }
    }

    /// The language of a device's character, once the personas stand.
    pub fn set_langs(&self, langs: Langs) {
        self.works.set_langs(langs);
    }

    /// The language the talk speaks on a device (docs/plans/multilingual-speech.md, «The language of a phrase»): its
    /// latest phrase's; none heard yet — its character's letters (the household's when they tell nothing), Russian
    /// until the personas are known.
    pub fn lang(&self, device: &str) -> &'static str {
        self.works.lang(device)
    }

    /// The language of the device's latest phrase, if one was heard.
    pub fn spoken(&self, device: &str) -> Option<&'static str> {
        self.works.spoken(device)
    }

    /// A phrase in this language on the device: the talk's words follow it.
    pub fn heard_in(&self, device: &str, language: &str) {
        self.works.heard_in(device, language);
    }

    /// A turn begins, in its phrase's language: one the microphone heard by itself is in doubt until the window decides
    /// (`window::decided`).
    pub fn turn_in(&self, origin: &super::Origin, language: &str) {
        if origin.activator == super::Activator::Answer {
            return self.works.heard_unsure(&origin.device, language);
        }
        self.works.taken(&origin.device);
        self.works.heard_in(&origin.device, language);
    }

    /// The language a work speaks in later, with no phrase behind it: its own (the one it was asked in), else the
    /// device's.
    ///
    /// A session begun by hand in its program was asked for in no talk with the home, so it is spoken of in the
    /// language the person talks with the home now, wherever they talked last.
    pub fn lang_of_work(&self, work: &Work) -> &'static str {
        if work.outside {
            return self.works.sure_lang(self.spoke_lately().as_deref().unwrap_or(work.device()));
        }
        match crate::locale::normalize(&work.language) {
            Some(code) => crate::locale::packs::intern(&code),
            None => self.lang(work.device()),
        }
    }

    /// The language a person is answered in: their phrase's (`Origin.language`), else the device's.
    pub fn lang_of_origin(&self, origin: &super::Origin) -> &'static str {
        match origin.language.as_deref().and_then(crate::locale::normalize) {
            Some(code) => crate::locale::packs::intern(&code),
            None => self.lang(&origin.device),
        }
    }

    /// Whether the phrase may reach an agent's work so far (docs/plans/improvements.md, item 1): the home's admin
    /// always; the household's voice — anyone in the room with a speaker — as the admin's «Поручать агенту» says;
    /// anyone else never. None: it may. Some: the words of the refusal; `admin_only` is the one for anyone else. A
    /// permission is asked about through `may_not_answer`.
    pub(super) fn agent_refused(&self, origin: &super::Origin, reach: AgentReach, admin_only: &str) -> Option<String> {
        use crate::settings::definitions::AgentByVoice;
        if origin.admin() {
            return None;
        }
        if !origin.household {
            return Some(admin_only.to_string());
        }
        let words = &pack::of(self.lang(&origin.device)).work.system;
        match (self.agent_by_voice(), reach) {
            (AgentByVoice::All, _) | (AgentByVoice::Safe, AgentReach::NoFolder) => None,
            (AgentByVoice::Safe, AgentReach::Folder) => Some(words.voice_no_folder.to_string()),
            (_, AgentReach::Permission) => Some(words.voice_no_permission.to_string()),
            (AgentByVoice::No, _) => Some(words.voice_no_agent.to_string()),
        }
    }

    /// How far an answer to a work's question reaches, by what the question is (the hand check of 11.12, R1): a
    /// question of rights, or one whose yes is dangerous, is a permission; the work's own question about its task — a
    /// choice, words, a plain yes or no — is words to the work, and reaches what a task by voice reaches: a task with
    /// no folder, or a work in a folder. `kind` is the kind the answer was taken for.
    pub(super) fn answer_reach(&self, work: &Work, kind: super::asked::Kind) -> AgentReach {
        let dangerous = work.question.as_ref().is_some_and(|question| question.dangerous);
        if kind != super::asked::Kind::Question || dangerous {
            return AgentReach::Permission;
        }
        if self.folder_of_work(work).is_some() {
            AgentReach::Folder
        } else {
            AgentReach::NoFolder
        }
    }

    /// Whether this origin may answer the work's question at all: the words of the refusal, None — it may. The home's
    /// admin may, and the household's voice as far as it reaches the work. To a permission the household's «нет» is
    /// always taken, and its yes to a dangerous one is judged by where it came from (talk/allow.rs); a permission
    /// with nothing dangerous in it takes its yes where «Поручать агенту» is «да», or where the speaker may allow
    /// anything at all.
    pub(super) fn may_not_answer(
        &self,
        origin: &super::Origin,
        work: &Work,
        kind: super::asked::Kind,
        agrees: bool,
    ) -> Option<String> {
        use crate::core::danger::Allows;
        let words = &pack::of(self.lang(&origin.device)).work.system;
        let reach = self.answer_reach(work, kind);
        let refused = self.agent_refused(origin, reach, words.admin_only)?;
        if !origin.household || reach != AgentReach::Permission {
            return Some(refused);
        }
        let dangerous = work.question.as_ref().is_some_and(|question| question.dangerous);
        (agrees && !dangerous && self.yes_from().speaker == Allows::None).then_some(refused)
    }

    /// Whether this origin may give an agent a task with no folder: «Распределитель» offers the agents only then.
    pub fn may_give_anywhere(&self, origin: &super::Origin) -> bool {
        self.agent_refused(origin, AgentReach::NoFolder, "").is_none()
    }

    /// Why this origin may not give one, in the person's words. None: it may.
    pub(super) fn may_not_give(&self, origin: &super::Origin) -> Option<String> {
        let words = &pack::of(self.lang_of_origin(origin)).work.system;
        self.agent_refused(origin, AgentReach::NoFolder, words.agent_admin_only)
    }

    /// The agents a task with no folder can go to, as «Распределитель»'s cards (talk/systems.rs).
    pub fn agents(&self) -> Vec<super::systems::AgentCard> {
        self.systems().map(|executor| executor.agents()).unwrap_or_default()
    }

    /// «Кто берёт задачи» (docs/plans/agent-first.md, §4), first first.
    pub fn listed_agents(&self) -> Vec<super::systems::ListedAgent> {
        self.systems().map(|executor| executor.listed_agents()).unwrap_or_default()
    }

    /// One of the home's agents by its id. None — a system of another kind, or an agent that is gone.
    pub fn agent_at_home(&self, id: &str) -> Option<super::systems::ListedAgent> {
        self.listed_agents().into_iter().find(|agent| agent.id == id)
    }

    /// The names people read for the systems and agents by their ids (`SystemExecutor::names`): «Шаги» name who did a
    /// step so.
    pub fn system_names(&self) -> std::collections::HashMap<String, String> {
        self.systems().map(|executor| executor.names()).unwrap_or_default()
    }

    /// «Кто берёт задачи» in a new order.
    pub fn set_agents_order(
        &self,
        order: &[String],
        actor: Option<crate::core::events::Actor>,
    ) -> Result<Vec<super::systems::ListedAgent>, String> {
        let executor = self.systems().ok_or("the agents are not ready")?;
        executor.set_order(order, actor)
    }

    /// «Чутьё» beside each phrase (docs/plans/agent-first.md, §3).
    pub fn set_beside(&self, beside: BesideOf) {
        let _ = self.beside.set(beside);
    }

    /// «Чутьё»'s answer on this phrase: waited for while it still decides, at most its cap. With none set, the face
    /// answers.
    pub async fn beside(&self, origin: &super::Origin) -> Beside {
        match self.beside.get() {
            Some(beside) => beside(origin.lane()).await,
            None => Beside::Free,
        }
    }

    /// The admin's «Поручать агенту» for the household's voice. A setting that cannot be read gives nothing: a
    /// database that fails must not widen anyone's rights.
    fn agent_by_voice(&self) -> crate::settings::definitions::AgentByVoice {
        use crate::settings::definitions::{AgentByVoice, HOUSEHOLD};
        let Some(settings) = self.settings.get() else { return AgentByVoice::No };
        match settings.try_entry(&HOUSEHOLD) {
            Ok(entry) => entry.map(|entry| entry.value.agent).unwrap_or_default(),
            Err(error) => {
                tracing::warn!(target: "talk", "the household's voice not read, it gives an agent nothing: {error}");
                AgentByVoice::No
            }
        }
    }

    /// The chat this layer's rules make projects in (chat.rs sets itself here).
    pub fn set_chat(&self, chat: Weak<super::chat::Chat>) {
        let _ = self.chat.set(chat);
    }

    /// The chat, once it stands.
    /// Someone is with the device or it rings: a line that wants to be said there waits.
    pub fn device_busy(&self, device: &str) -> bool {
        let turns = self.turns.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        turns.is_some_and(|turns| turns.busy(device))
    }

    pub fn chat(&self) -> Option<Arc<super::chat::Chat>> {
        self.chat.get().and_then(Weak::upgrade)
    }

    /// A skill's card (`Outcome::card`), for the line under the answer of the request now on this device: this
    /// gateway's chat keeps it. No card, or no chat yet: nothing.
    /// where the phrase was said, with its chat: two asked at once from one computer keep each its own.
    pub fn skill_card(&self, device: &str, thread: Option<&str>, card: Option<serde_json::Value>) {
        if let (Some(card), Some(chat)) = (card, self.chat()) {
            chat.note_skill_card(device, thread, card);
        }
    }

    /// The work this phrase began or added to since `since` (ms since the epoch), if any: never one another phrase is
    /// known to have touched meanwhile.
    pub fn touched_since(&self, origin: &super::Origin, since: u64) -> Option<String> {
        let touched = self.touched.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let its = |touch: &&Touch| touch.at >= since && origin.same_phrase(touch.turn.as_deref());
        touched.get(&origin.device)?.iter().find(its).map(|touch| touch.work.clone())
    }

    /// The work the phrase of a request in the journal began or added to. «Чутьё» may hand a task over a moment before
    /// the request is opened (`opened`, ms since the epoch): a touch that names the phrase's turn is the phrase's then too.
    pub fn touched_by_request(&self, origin: &super::Origin, opened: u64) -> Option<String> {
        let touched = self.touched.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let named = |touch: &Touch| touch.turn.is_some() && touch.turn == origin.turn;
        let its = |touch: &&Touch| named(touch) || (touch.at >= opened && origin.same_phrase(touch.turn.as_deref()));
        touched.get(&origin.device)?.iter().find(its).map(|touch| touch.work.clone())
    }

    /// A work begins on its executor now — at once, or out of the queue: the thing it makes, the panel told.
    pub fn launch(&self, work: Work) -> Result<Work, super::work_tools::Refusal> {
        use super::work_tools::Refusal;
        let executor = self.executor(&work.executor).ok_or_else(|| Refusal::Failed("its executor is gone".into()))?;
        // Going before the executor begins: its first report («a run began») must find this work, not make another
        // one for the same thing — a work out of the queue once got its «готово» taken by such a twin.
        let now = now_ms();
        let work = self
            .works
            .update(&work.id, |work| {
                work.state = WorkState::Working;
                work.started_at = now;
            })
            .unwrap_or(work);
        let started = match executor.start(&work) {
            Ok(started) => started,
            Err(why) => {
                self.works.update(&work.id, |work| work.state = WorkState::Failed);
                return Err(Refusal::Failed(why));
            }
        };
        let work = self
            .works
            .update(&work.id, |work| {
                // A work system's start wrote the address itself, and the run's own may be there already (systems.rs).
                if work.executor != super::systems::SYSTEM_EXECUTOR {
                    work.target = Some(started.target.clone());
                }
                work.title = started.title.clone();
            })
            .unwrap_or(work);
        let work = self.made_draft(work);
        // It began with the words added while it waited (`Work::brief_to_begin`): its doer has read them.
        let work = match work.unread().is_empty() {
            true => work,
            false => self.works.update(&work.id, |work| work.read_notes(now_ms())).unwrap_or(work),
        };
        if let Some(note) = started.note {
            self.notes.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(work.id.clone(), note);
        }
        self.told(&work, "started");
        self.warm_ready(&work);
        tracing::info!(target: "talk", "work {} on {}: {} {}", work.id, work.device(), work.executor, started.target);
        Ok(work)
    }

    /// The home's devices, for a wake on a «да».
    pub fn set_house(&self, house: &Arc<dyn TurboWake>) {
        let _ = self.house.set(Arc::downgrade(house));
    }

    /// «Разбудить Mac?» — the device's question when a sleeping Турбо can be woken (owner 20.11, 5): its words, to say
    /// after why the thing is not there. Its answer is read by sense (reader.rs), then `wake_answer`.
    pub fn offer_wake(&self, device: &str, helper: &str, name: &str) -> String {
        let question = crate::tr!(devices::wake_name, name = name);
        let pending = super::asked::Pending {
            thing: Some(helper.to_string()),
            question: Some(question.clone()),
            ..Default::default()
        };
        self.asked.ask_with(device, "", super::asked::Kind::Wake, pending);
        question
    }

    /// The answer to «Разбудить?»: on a «да» the Турбо is woken over the home network and waited for a few seconds — a
    /// station's answer cannot wait longer —, else the person wakes it.
    pub(super) async fn wake_answer(&self, helper: &str, yes: bool) -> String {
        let Some(house) = self.house.get().and_then(Weak::upgrade) else {
            return crate::tr!(devices::nothing_to_wake);
        };
        let name = house.name_of(helper).unwrap_or_else(|| crate::tr!(devices::computer));
        if !yes {
            return crate::tr!(devices::all_right_then, name = name);
        }
        match house.wake_for_voice(helper).await {
            Ok(true) => crate::tr!(devices::name_is_awake, name = name),
            Ok(false) => crate::tr!(devices::wake_signal_was, name = name),
            Err(why) => crate::tr!(devices::cannot_wake_it, why = why, name = name),
        }
    }

    /// What its executor said of a work as it began, once: where the thing's device is (src/talk/workshop.rs).
    pub(super) fn take_note(&self, work: &str) -> Option<String> {
        self.notes.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(work)
    }

    /// «Делаю: …» on a device: the first time a day with how to add on the way, then short — every time it is long.
    pub(super) fn started_words(&self, device: &str) -> &'static str {
        let say = &pack::of(self.lang(device)).work.say;
        let today = now_ms() / (24 * 60 * 60_000);
        let mut hinted = self.hinted.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if hinted.insert(device.to_string(), today) == Some(today) {
            say.started
        } else {
            say.started_first
        }
    }

    /// Which version of its thing a new work makes: the works of that thing so far, this one too — and one more when
    /// the thing was there before any of them (an app made before the works were kept, a built-in one's copy).
    pub(super) fn version_of(&self, work: &Work) -> usize {
        let mut made: Vec<Work> = self
            .works
            .all(None, None)
            .into_iter()
            .filter(|known| known.executor == work.executor && known.target.is_some() && known.target == work.target)
            .collect();
        made.sort_by_key(|known| (known.started_at, known.id.parse::<u64>().unwrap_or(0)));
        let before = made.first().is_some_and(|first| first.again);
        made.len().max(1) + usize::from(before)
    }

    /// A work waits for its turn (the limits held it): it starts by itself, in `wait` ms or when a place is free.
    pub fn enqueue(&self, work: &Work, wait: Option<u64>) {
        if let Some(work) = self.works.update(&work.id, |work| work.state = WorkState::Queued) {
            self.told(&work, "queued");
        }
        if let Some(wait) = wait {
            self.later(wait);
        }
        // A place may have freed between the limits' «no» and now: the end that moved the queue did not see this one.
        self.run_queue();
    }

    /// A work that waits for an agent (docs/plans/agent-first.md, §6): queued, its line «ждёт компьютер», started
    /// once that agent is ready again (`agent_ready`).
    pub fn wait_for_agent(&self, work: &Work, agent: &str) {
        self.waiting_for
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(work.id.clone(), agent.to_string());
        if let Some(work) = self.works.update(&work.id, |work| work.state = WorkState::Queued) {
            self.told(&work, "queued");
        }
    }

    /// The agent a queued work waits for; none — it waits for nothing but the limits.
    pub fn waits_for(&self, work: &str) -> Option<String> {
        self.waiting_for.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(work).cloned()
    }

    /// An agent is ready again: each work that waits for it starts, once.
    pub fn agent_ready(&self, agent: &str) {
        let ids: Vec<String> = {
            let mut waiting = self.waiting_for.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let ids: Vec<String> =
                waiting.iter().filter(|(_, waits)| waits.as_str() == agent).map(|(id, _)| id.clone()).collect();
            for id in &ids {
                waiting.remove(id);
            }
            ids
        };
        for id in ids {
            let Some(work) = self.works.get(&id).filter(|work| work.state == WorkState::Queued) else { continue };
            tracing::info!(target: "talk", "work {id} waited for {agent}: it starts");
            if let Err(refusal) = self.launch(work) {
                tracing::warn!(target: "talk", "work {id} could not start after its wait: {refusal:?}");
            }
        }
    }

    /// The run of an agent's task that goes now, before this one: a task has one at a time
    /// (docs/plans/task-threads.md, section 4). The things made (the Workshop, a folder) have their own turns.
    pub(super) fn run_before(&self, work: &Work) -> Option<Work> {
        let runs = self.works.held_in_task(&work.task);
        runs.into_iter().find(|run| run.id != work.id && run.going()).filter(|_| work.kind == super::works::SYSTEM)
    }

    /// The queue moves: each work waiting starts when the limits let it — when a work ends (two at once), or once
    /// its device's two minutes passed (a new one by voice).
    pub(super) fn run_queue(&self) {
        // The hub stops: what waits its turn begins at the next start.
        if self.closing() {
            return;
        }
        let mut waiting = self.works.all(None, Some(WorkState::Queued));
        waiting.sort_by_key(|work| (work.started_at, work.id.parse::<u64>().unwrap_or(0)));
        for work in waiting {
            // A work that waits for an agent starts when that agent is ready (`agent_ready`), not with the limits.
            if self.waits_for(&work.id).is_some() {
                continue;
            }
            // A work with a time starts by its own timer when due (due.rs), not with the limits.
            if work.due_at.is_some() {
                continue;
            }
            // The next run of a task waits for the end of the one that goes.
            if self.run_before(&work).is_some() {
                continue;
            }
            // A desk's widget after the first waits for the one before, and holds nothing back (shape.rs).
            let follows = super::shape::follows(&work.brief);
            if follows && self.waits_for_its_turn(&work) {
                continue;
            }
            match self.works.may_start_kind(&work.kind, &work.origin, work.again || follows, now_ms()) {
                Ok(()) => {
                    // A thing's build starts when the Workshop has a place (builds.rs).
                    if work.kind == APP && work.executor == super::works::WORKSHOP && !self.build_could_start() {
                        continue;
                    }
                    let id = work.id.clone();
                    if let Err(refusal) = self.launch(work) {
                        tracing::warn!(target: "talk", "work {id} could not leave the queue: {refusal:?}");
                    }
                }
                Err(super::works::Refused::TooSoon(wait)) => self.later(wait),
                // A work in a folder at a time: a work's end moves the queue.
                Err(_) => {}
            }
        }
    }

    /// The queue moves again in `wait` ms.
    fn later(&self, wait: u64) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        let me = self.me.clone();
        handle.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(wait + 50)).await;
            if let Some(layer) = me.upgrade() {
                layer.run_queue();
            }
        });
    }

    /// A thing changed where it lives — told by its id, never its name (an app removed, a draft deleted): its works
    /// learn what is left. On the desk — as they were; only its draft — taken off the desk; nothing — gone, and a work
    /// going on it stops. On 15.11 a deleted widget stayed «на столе» for the brain and was still found by its name.
    pub fn recheck(&self, target: &str) {
        let mut works: Vec<Work> =
            self.works.all(None, None).into_iter().filter(|work| work.target.as_deref() == Some(target)).collect();
        // An agent's work keeps the draft it made at the bench by its `made`: the Workshop tells where it is.
        let made = self.works.made_of(target);
        let executor = match works.first() {
            Some(work) => self.executor(&work.executor),
            None if !made.is_empty() => self.executor(super::works::WORKSHOP),
            None => None,
        };
        works.extend(made);
        let Some(executor) = executor else { return };
        let presence = executor.presence(target);
        for work in works {
            let end = match presence {
                Presence::Gone if !work.removed() => End::Removed,
                Presence::Draft if work.result.as_ref().is_some_and(|result| result.end == Some(End::Desk)) => {
                    End::Parked
                }
                _ => continue,
            };
            let now = now_ms();
            let changed = self.works.update(&work.id, |work| {
                let line = work.result.take().map(|result| result.line).unwrap_or_default();
                work.result = Some(WorkResult { line, end: Some(end), ..WorkResult::default() });
                work.question = None;
                if work.going() || work.state.queued() {
                    work.state = WorkState::Stopped;
                } else if matches!(work.state, WorkState::Ready | WorkState::Unfinished) {
                    work.state = WorkState::Done;
                }
                work.ended_at.get_or_insert(now);
            });
            if let Some(work) = changed {
                tracing::info!(target: "talk", "work {}: its thing {target} is {presence:?}", work.id);
                self.told(&work, if end == End::Removed { "removed" } else { "decided" });
            }
        }
    }

    /// The gateway tells what was removed, by the id: the works of that thing learn it (`recheck`).
    pub fn follow_removals(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        self.events.on("talk.removed", move |event| {
            let Some(layer) = me.upgrade() else { return };
            match event.as_ref() {
                GatewayEvent::WorkshopChanged { draft, change } if change == "deleted" => layer.recheck(draft),
                GatewayEvent::PackagesChanged { package_id, change, .. } if change == "removed" => {
                    layer.recheck(package_id)
                }
                _ => {}
            }
        });
    }

    /// At the gateway's start: what was removed while it was off, by the ids of the things the works remember.
    pub fn reconcile(&self) {
        let mut targets: Vec<String> = self
            .works
            .all(None, None)
            .into_iter()
            .filter(|work| !work.removed())
            .flat_map(|work| {
                let drafts = work.bench_draft().map(|draft| draft.id.clone());
                work.target.into_iter().chain(drafts)
            })
            .collect();
        targets.sort();
        targets.dedup();
        for target in targets {
            self.recheck(&target);
        }
    }

    /// The works going on in their records whose executor has been at nothing on their thing for a minute: their run
    /// ended and the end was lost on the way. They are interrupted now — a work that ended never stays «идёт» (19.11:
    /// «Bitcoin rate · начинает · идёт 21 мин» twenty minutes after its run). Read with the works, so what the page and
    /// «Ждёт вас» show is what is. An executor that cannot tell (`running` is None) is believed.
    pub fn settle(&self) {
        self.settle_at(now_ms());
    }

    pub fn settle_at(&self, now: u64) {
        // A hold not taken back ends by itself (talk/pause.rs).
        self.expire_held(now);
        for work in self.works.all(None, None) {
            if !work.going() || now.saturating_sub(work.updated_at) < SETTLE_AFTER_MS {
                continue;
            }
            let Some(executor) = self.executor(&work.executor) else { continue };
            if executor.running(&work) != Some(false) {
                continue;
            }
            // Still going as it is changed: another reader may have settled it a moment ago.
            let mut settled = false;
            let changed = self.works.update(&work.id, |work| {
                if work.going() {
                    work.state = WorkState::Interrupted;
                    settled = true;
                }
            });
            if let Some(work) = changed.filter(|_| settled) {
                tracing::warn!(target: "talk", "work {}: going in its record, its executor at nothing on it: interrupted", work.id);
                self.run_queue();
                self.told(&work, "interrupted");
            }
        }
    }

    /// The reader of the phrases about the works, once the dialog stands.
    pub fn set_reader(&self, reader: Arc<super::reader::Reader>) {
        let _ = self.reader.set(reader);
    }

    /// The reader, when there is one.
    pub fn reader(&self) -> Option<Arc<super::reader::Reader>> {
        self.reader.get().cloned()
    }

    /// A phrase went into a work now, as its words added go (`touched_since`): the answer to its question.
    pub(super) fn touch(&self, origin: &super::Origin, work: &str) {
        self.touched_by(&origin.device, work, origin.turn.clone());
        self.talked(&origin.device, work);
    }

    fn touched_by(&self, device: &str, work: &str, turn: Option<String>) {
        let mut touched = self.touched.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let kept = touched.entry(device.to_string()).or_default();
        kept.insert(0, Touch { work: work.to_string(), at: now_ms(), turn });
        kept.truncate(TOUCHES);
    }

    /// A device's phrase acted on a work now: the history keeps that work's line for the phrase (`fact_since`).
    pub(super) fn acted_on(&self, device: &str, work: &str) {
        let mut acted = self.acted.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        acted.insert(device.to_string(), (work.to_string(), now_ms()));
        drop(acted);
        self.talked(device, work);
    }

    /// What the history keeps of the layer's phrase said on a device since `since` (ms since the epoch): the line of the
    /// work it acted on, in brackets (now.rs, `fact`). None — the phrase acted on no work (a refusal, the door): the
    /// history keeps the phrase.
    pub fn fact_since(&self, device: &str, since: u64) -> Option<String> {
        let id = {
            let acted = self.acted.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            acted.get(device).filter(|(_, at)| *at >= since).map(|(work, _)| work.clone())
        }?;
        let work = self.works.get(&id)?;
        let doing = self.executor(&work.executor).and_then(|executor| executor.status(&work));
        Some(now::fact(pack::of(self.lang(device)), &work, now_ms(), doing))
    }

    /// The computer said a work's line to its end (the panel's voice, «Готово»): said, and its question is open for
    /// the answer the panel listens for.
    pub fn said_on(&self, id: &str, device: &str) -> Option<Work> {
        let work = self.works.update(id, |work| work.said_at = Some(now_ms()))?;
        self.ask_aloud(&work, device, false);
        self.told(&work, "said");
        self.works.get(id)
    }

    /// A work's question was said aloud on a device: it waits for its answer there, and its record says when.
    pub(super) fn ask_aloud(&self, work: &Work, device: &str, again: bool) {
        let Some(kind) = work.question.as_ref().and_then(|question| question.kind) else { return };
        self.asked.ask(device, &work.id, kind, again);
        // A yes to it may come in words the pack does not know: the model that would read them is checked by then.
        if self.risky_on(device).is_some() {
            self.seat_check(crate::sense::Kind::Allow);
        }
        self.works.update(&work.id, |work| {
            if let Some(question) = work.question.as_mut() {
                question.asked_at = Some(now_ms());
                question.outcome = None;
            }
        });
    }

    /// How the asking of a work's question ended: the record keeps it, the panel hears it.
    pub fn ended_asking(&self, id: &str, outcome: Outcome) {
        self.ended_answered(id, outcome, None);
    }

    /// The same with what the person answered (`Question::reply`): the course's `work.answer` carries it.
    pub fn ended_answered(&self, id: &str, outcome: Outcome, reply: Option<super::system::Reply>) {
        if id.is_empty() {
            return;
        }
        let Some(work) = self.works.update(id, |work| {
            if let Some(question) = work.question.as_mut() {
                question.outcome = Some(outcome);
                if reply.is_some() {
                    question.reply = reply.clone();
                }
            }
        }) else {
            return;
        };
        if work.question.is_some() {
            self.told(&work, outcome.as_str());
        }
    }

    /// A device's question ended without an answer: nothing is done — a work's question waits, to be asked once more.
    fn silent(&self, device: &str, question: &super::asked::Question) {
        tracing::info!(target: "talk", "the question on {device} ended silent: {:?} {}", question.kind, question.work);
        if !matches!(question.kind, super::asked::Kind::Talk | super::asked::Kind::Meant) {
            self.ended_asking(&question.work, Outcome::Silent);
        }
    }

    /// A sheet's question ended (docs/plans/landing-chat-tasks.md §7): the chat's line takes the hub's word, and the
    /// work's course gets `work.outcome` (rule 4).
    pub fn sheet_ended(&self, work: &str, ask: &str, word: super::sheet::Word, error: Option<&str>) {
        if let Some(chat) = self.chat() {
            chat.sheet_ended(work, ask, word, error);
        }
        let mut data = serde_json::json!({ "ask": ask, "word": word.as_str() });
        if let Some(error) = error {
            data["error"] = serde_json::Value::String(error.chars().take(200).collect());
        }
        self.outcome_event(work, crate::course::DUOWAVE.to_string(), crate::course::How::Seen, data);
    }

    /// The agent's tail of a sheet's outcome (`task_step`'s `outcome`): on the work's last answered sheet.
    pub fn sheet_tail(&self, work: &str, tail: &str) {
        let shown = self.chat().is_some_and(|chat| chat.sheet_tail(work, tail));
        if !shown {
            return;
        }
        let Some(found) = self.works.get(work) else { return };
        let who = crate::course::system(found.system.as_deref().unwrap_or(&found.executor));
        let tail: String = tail.trim().chars().take(super::sheet::TAIL_MAX).collect();
        self.outcome_event(work, who, crate::course::How::Told, serde_json::json!({ "tail": tail }));
    }

    fn outcome_event(&self, work: &str, who: String, how: crate::course::How, data: serde_json::Value) {
        use crate::course::{self, kinds, Event};
        let (Some(db), Some(found)) = (self.works.db(), self.works.get(work)) else { return };
        let mut event =
            Event::new(found.course.clone().unwrap_or_else(|| course::NONE.into()), kinds::WORK_OUTCOME, who, how)
                .work(found.id.clone())
                .data(data);
        if let Some(system) = &found.system {
            event = event.system(system.clone());
        }
        db.course().write(event);
    }

    /// The works whose question waits for the person, neither answered nor declined — «Ждёт вас». Whether a work
    /// holds its question now is its kind's to say (`asked::Kind::answers`, the one place, the same the cards and a
    /// tap read): «Готово»'s question once the work ended, a limit, a budget, a permission and a plan's yes while it
    /// goes, a hand-over while it does not go, a system's own question while it waits (the hand check of 11.12, finding
    /// 24 and the hub's leftover of finding 9: a hand-over on a failed work was left out).
    pub fn waiting(&self) -> Vec<Work> {
        self.works.all(None, None).into_iter().filter(TalkLayer::waits_for_person).collect()
    }

    /// Whether a work waits for the person's answer now («Ждёт вас»), going, held or ended.
    pub fn waits_for_person(work: &Work) -> bool {
        use super::asked::Kind;
        let question = work.question.as_ref().filter(|question| question.waits());
        // A gate put off (docs/plans/projects-board.md, §4) waits for the person while its work is paused; the gate
        // `publish` of an ended folder work waits too (§5).
        if work.state.paused() && question.is_some_and(super::works::Question::kept) {
            return true;
        }
        if TalkLayer::asks_publish(work) {
            return true;
        }
        let Some((question, kind)) = question.and_then(|question| Some((question, question.kind?))) else {
            return false;
        };
        if !kind.answers(work.face).taken_by(work) {
            return false;
        }
        // A question of rights and «Делаю?» of a plan are answered in their time, the asker's own (`gates.rs`, «The
        // wait»): after it, the asker asks in a place of its own or went on without the person.
        !matches!(kind, Kind::Permission | Kind::Plan) || question.until == 0 || question.until > now_ms()
    }

    /// After a device's talk: the question of its work that ended silent, asked once more — once ever. Its words, and
    /// it waits for the answer again.
    pub fn remind(&self, device: &str) -> Option<String> {
        let work = self.works.all(Some(device), None).into_iter().find(|work| {
            work.awaiting()
                && work
                    .question
                    .as_ref()
                    .is_some_and(|question| question.outcome == Some(Outcome::Silent) && !question.reminded)
        })?;
        let line = work.question.as_ref().map(|question| question.text.clone()).unwrap_or_default();
        let ask = line.rsplit_once(". ").map(|(_, ask)| ask.trim().to_string()).unwrap_or_default();
        if ask.is_empty() {
            return None;
        }
        let mut chars = ask.chars();
        let ask: String = chars.next().map(|first| first.to_lowercase().chain(chars).collect()).unwrap_or_default();
        let work = self.works.update(&work.id, |work| {
            if let Some(question) = work.question.as_mut() {
                question.reminded = true;
            }
        })?;
        self.ask_aloud(&work, device, false);
        self.told(&work, "reminded");
        let say = &pack::of(self.lang(device)).work.say;
        Some(pack::fill(say.remind, &[("title", &work.title), ("ask", &ask)]))
    }

    /// The short memory of the talks: the dialog's history.
    pub fn set_memory(&self, memory: &Arc<dyn ShortMemory>) {
        let _ = self.memory.set(Arc::downgrade(memory));
    }

    pub(super) fn short_memory(&self) -> Option<Arc<dyn ShortMemory>> {
        self.memory.get()?.upgrade()
    }

    /// A task's lines have words its short memory has not.
    pub(super) fn reread(&self, task: &str) {
        if let Some(memory) = self.short_memory() {
            memory.reread(&TalkOf::Task(task.to_string()));
        }
    }

    /// The panel hears a work change: `started`, `working`, `ready`, `failed`, `decided`… The talk it was asked for in
    /// is remembered while the work goes on and half an hour after its last change.
    pub(super) fn told(&self, work: &Work, change: &str) {
        if change == "stopped" || change == "paused" {
            self.aim_stopped(&work.id);
        }
        // A stop of «Ответить быстро», whichever way it came: the work ends given back, not stopped (finding 15).
        let given_back = (change == "stopped").then(|| self.end_given_back(work)).flatten();
        let work = given_back.as_ref().unwrap_or(work);
        if !self.first_end(work, change) {
            tracing::info!(target: "talk", "work {}: its end ({change}) was told already", work.id);
            return;
        }
        // A question and the end go first: the work's news not said yet is let go (step 5 of Б9).
        if change == "asks" || !work.going() {
            self.news_gone(&work.id);
        }
        if work.ended() {
            self.news.take_marks(&work.id);
        }
        if let Some(memory) = self.short_memory() {
            let until = if work.going() { u64::MAX } else { now_ms() + REMEMBERED_MS };
            memory.hold(&self.talk_of(&work.origin), until);
        }
        if let Some(results) = self.results().filter(|_| matches!(change, "started" | "queued" | "note")) {
            results.words_went(work);
        }
        if matches!(change, "started" | "note") {
            // The phrase that began it, or the one whose words were added last.
            let added = work.notes.last().filter(|_| change == "note").map(|note| &note.origin);
            self.touched_by(work.device(), &work.id, added.unwrap_or(&work.origin).turn.clone());
            self.acted_on(work.device(), &work.id);
        }
        self.redrawn(work, change);
        self.course_event(work, change);
    }

    /// The screens show a work anew: its record changed, and the work itself did nothing (another name, another chat).
    pub(super) fn redrawn(&self, work: &Work, change: &str) {
        self.events.emit(GatewayEvent::WorkChanged {
            work: work.id.clone(),
            device: work.device().to_string(),
            change: change.to_string(),
        });
        // The clients' feed «Сейчас» is made of the works (src/client): it changed with this one.
        self.events.emit(GatewayEvent::ClientNow { why: "work".into() });
    }

    /// A run did a step or does something else now: only its path is read again (`path.rs`), not the chat nor «Сейчас».
    pub fn path_moved(&self, work: &str) {
        self.events.emit(GatewayEvent::WorkPath { work: work.to_string() });
    }

    /// Whether a change is the work's end told for the first time, or no end at all. A work ends once: the end it
    /// was told with, by when it ended, is not told again — not to the screens, the chat, nor the course.
    fn first_end(&self, work: &Work, change: &str) -> bool {
        let end = matches!(change, "ready" | "unfinished" | "failed" | "stopped" | "interrupted" | "done");
        let Some(at) = work.ended_at.filter(|_| end && !work.going()) else { return true };
        let mut ends = self.ends.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if ends.get(&work.id) == Some(&at) {
            return false;
        }
        // Kept a day: a twin of an end comes at once, not later.
        ends.retain(|_, ended| at.saturating_sub(*ended) < 24 * 60 * 60_000);
        ends.insert(work.id.clone(), at);
        true
    }

    /// The work folder a work is in, by id: a folder work's, or the one a system's work was given in.
    pub fn folder_of_work(&self, work: &Work) -> Option<String> {
        match work.kind.as_str() {
            super::works::FOLDER => self.folders()?.port()?.folder_of(work.target.as_deref()?),
            _ => self.systems()?.folder_of(&work.id),
        }
    }

    /// A work's change as an event of its course (docs/plans/course-and-lessons.md, «Who writes what»): its start,
    /// its questions and the words added, its states and its end. What only the screens need (a card, a reminder, a
    /// note read) is not an event.
    fn course_event(&self, work: &Work, change: &str) {
        use crate::course::{self, kinds, Event, How};
        let Some(db) = self.works.db() else { return };
        let person = || work.origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into());
        let doer = || course::system(work.system.as_deref().unwrap_or(&work.executor));
        let state = work.state.as_str();
        let event = match change {
            "started" if work.outside => {
                Event::new(course::NONE, kinds::WORK_START, doer(), How::Seen).text(work.title.clone())
            }
            "started" => Event::new(course::NONE, kinds::WORK_START, person(), How::Said).text(work.title.clone()),
            "asks" => {
                // A new question: its answer is still to come.
                self.answered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&work.id);
                self.moment_of_yes.take_given(&work.id);
                let question = work.question.as_ref();
                let mut data = serde_json::json!({ "kind": question.and_then(|question| question.kind).map(|kind| format!("{kind:?}").to_lowercase()) });
                if let Some(sheet) = question.and_then(|question| question.sheet.as_ref()) {
                    if let (Some(data), serde_json::Value::Object(more)) =
                        (data.as_object_mut(), super::sheet::question_data(sheet))
                    {
                        data.extend(more);
                    }
                }
                // A gate of the plan (docs/plans/projects-board.md, §4): the entry it holds and its kind.
                if let (Some(data), Some(question)) = (data.as_object_mut(), question) {
                    if let Some(entry) = question.entry {
                        data.insert("entry".into(), entry.into());
                    }
                    if let Some(gate) = &question.gate {
                        data.insert("gate".into(), gate.clone().into());
                    }
                    // What was asked, without «ScreenWave asks:»: a run's path stands under that name already.
                    if let Some(bare) = &question.bare {
                        data.insert("bare".into(), bare.clone().into());
                    }
                }
                Event::new(course::NONE, kinds::WORK_QUESTION, doer(), How::Told)
                    .text(question.map(|question| question.text.clone()).unwrap_or_default())
                    .data(data)
            }
            // A question's answer, once (the hand check of 11.12, N40: one answer wrote two bare `work.answer`): where
            // its asking ended with the person's reply on it, with that reply; the question taken off afterwards
            // tells «answered» again, and that is no second answer. A «нет» declines as it answers. An answer with no
            // reply on it (a question taken off by the hub) is written as before, bare.
            "answered" | "declined" => {
                // To a dangerous question: from where, how and by whose reading (talk/allow.rs).
                let given = |mut data: serde_json::Value| {
                    if let (Some(data), Some(serde_json::Value::Object(more))) =
                        (data.as_object_mut(), self.moment_of_yes.take_given(&work.id))
                    {
                        data.extend(more);
                    }
                    data
                };
                let mut answered = self.answered.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let reply = work.question.as_ref().and_then(|question| {
                    question.reply.as_ref().map(|reply| answer_words(reply, question.expects.as_ref()))
                });
                match reply {
                    Some((said, data)) => {
                        if !answered.insert(work.id.clone()) {
                            return;
                        }
                        let event = Event::new(course::NONE, kinds::WORK_ANSWER, person(), How::Said).data(given(data));
                        match said {
                            Some(said) => event.text(said),
                            None => event,
                        }
                    }
                    None if change == "declined" => return,
                    None if work.question.is_none() && answered.remove(&work.id) => return,
                    None => Event::new(course::NONE, kinds::WORK_ANSWER, person(), How::Said)
                        .data(given(serde_json::json!({ "change": change }))),
                }
            }
            // Answered in the program that asked: seen, not said here (docs/plans/agent-sessions.md).
            super::aloud::ELSEWHERE => Event::new(course::NONE, kinds::WORK_ANSWER, person(), How::Seen)
                .data(serde_json::json!({ "change": change })),
            "later" => Event::new(course::NONE, kinds::WORK_ANSWER, person(), How::Said)
                .data(serde_json::json!({ "change": change })),
            "note" => Event::new(course::NONE, kinds::WORK_ANSWER, person(), How::Said)
                .text(work.notes.last().map(|note| note.text.clone()).unwrap_or_default()),
            "ready" | "unfinished" | "failed" | "stopped" | "interrupted" | "done" if !work.going() => {
                // The end before this stop has written its words already.
                let result = work.result.as_ref().filter(|_| !work.let_go());
                Event::new(course::NONE, kinds::WORK_END, doer(), How::Told)
                    .text(
                        result
                            .map(|result| result.summary.clone().unwrap_or_else(|| result.line.clone()))
                            .unwrap_or_default(),
                    )
                    .data({
                        let mut data = match result.and_then(|result| result.end) {
                            Some(end) => serde_json::json!({ "outcome": state, "end": end }),
                            None => serde_json::json!({ "outcome": state }),
                        };
                        // What became of the person's words on the way (step 4 of docs/plans/continuous-talk-b9.md).
                        if let Some(yours) = super::plans::yours_of(work) {
                            data["yours"] = yours;
                        }
                        data
                    })
            }
            // The work's plan, whole (docs/plans/projects-board.md, §2): the entry that became current in words.
            "plan" => {
                let Some(plan) = work.plan.as_ref() else { return };
                let how = match plan.from {
                    super::plans::PlanFrom::Native | super::plans::PlanFrom::Carried | super::plans::PlanFrom::Hub => {
                        How::Seen
                    }
                    super::plans::PlanFrom::Tool => How::Told,
                };
                let current =
                    plan.current().map(|(_, entry)| super::plans::clean(&entry.text, super::plans::EVENT_CHARS));
                Event::new(course::NONE, kinds::WORK_PLAN, doer(), how)
                    .text(current.unwrap_or_default())
                    .data(plan.event_data())
            }
            // A thing the work made (stage 3 of docs/plans/agent-first-decisions.md): the newest of its `made`.
            "made" => {
                let Some(thing) = work.made.iter().max_by_key(|thing| thing.at) else { return };
                Event::new(course::NONE, kinds::WORK_MADE, doer(), How::Seen)
                    .text(thing.title.clone())
                    .data(serde_json::json!({ "kind": thing.kind, "id": thing.id }))
            }
            "queued" | "working" | "closed" | "decided" | "interrupted" | "stopped" => {
                Event::new(course::NONE, kinds::WORK_STATE, doer(), How::Seen)
                    .data(serde_json::json!({ "to": state, "change": change }))
            }
            _ => return,
        };
        let mut event =
            Event { course: work.course.clone().unwrap_or_else(|| course::NONE.into()), ..event }.work(work.id.clone());
        if let Some(system) = &work.system {
            event = event.system(system.clone());
        }
        if change == "started" {
            event = event.data(serde_json::json!({
                "kind": work.kind,
                "executor": work.executor,
                "from_work": work.from_work,
                "outside": work.outside,
            }));
        }
        if let Some(folder) = self.folder_of_work(work) {
            event = event.folder(folder);
        }
        db.course().write(event);
    }

    /// A work named only by its task's words takes the short name its doer gives it, once (finding 53 of
    /// docs/plans/continuous-talk-b9-fixes.md: «На паузе: …» said the whole command for 7 s).
    pub fn name_work(&self, work: &str, name: &str) {
        let name = super::folder::cut_between_words(name.trim().trim_end_matches('.'), super::folder::TITLE_MAX);
        let words = |work: &Work| super::folder::titled_by_words(work) && work.title != name;
        if name.is_empty() || !self.works.get(work).is_some_and(|work| words(&work)) {
            return;
        }
        if let Some(work) = self.works.update(work, |work| work.title = name.clone()) {
            self.told(&work, "title");
        }
    }

    /// An agent's card of a work (docs/plans/own-agent/result-cards.md, «Where the card shows»): kept with the work and
    /// drawn under its card in the chat and «Сейчас»; each new one replaces the last. The work, or None when there is
    /// no such work.
    pub fn show_card(&self, work: &str, card: super::works::WorkCard) -> Option<Work> {
        // A work named only by its task's words takes the card's title as its name: the thing is called what its
        // maker named it (the hand check of 11.12, V3: «Найди три страшных фильма на вечер» showed a card «Три
        // страшных фильма на вечер»). A name given before stays.
        let named = card
            .title
            .as_deref()
            .map(|title| super::folder::cut_between_words(title, super::folder::TITLE_MAX))
            .filter(|title| !title.is_empty());
        let work = self.works.update(work, |work| {
            if let Some(named) = named.filter(|_| super::folder::titled_by_words(work)) {
                work.title = named;
            }
            work.card = Some(card);
        })?;
        // The card is a thing the work made: its own, by the work's id.
        let title = work.card.as_ref().and_then(|card| card.title.clone()).unwrap_or_else(|| work.title.clone());
        let card =
            super::works::Made { kind: super::works::made::CARD.into(), id: work.id.clone(), title, at: now_ms() };
        let work = self.works.made(&work.id, card).unwrap_or(work);
        if let Some(results) = self.results() {
            results.card(&work);
        }
        self.told(&work, "card");
        Some(work)
    }

    /// The work of a work system's own work, by the system's target of it (`agent-<key>/dw-…`): the newest record, going
    /// or ended.
    pub fn system_work(&self, target: &str) -> Option<Work> {
        self.works.of_target(super::systems::SYSTEM_EXECUTOR, target)
    }

    /// What a card shows of a work beside its record.
    pub fn work_notes(&self, work: &Work) -> WorkNotes {
        let executor = self.executor(&work.executor);
        WorkNotes {
            name: self.works.name_of_task(work),
            step: executor.as_ref().filter(|_| work.going()).and_then(|executor| executor.details(work)),
            opens: executor.as_ref().and_then(|executor| executor.opens(work)),
            stops: self.can_stop(work),
            came_to: self.came_to(work).filter(|_| work.ended()),
        }
    }

    /// The hub is about to stop, and takes away what its works run on: their agents' machine, their connections, its
    /// own doors. A run cut by that ends nothing: its work stays going in its record, the next start finds it cut
    /// (`Works::cut_at_start`) and goes on with it. On 23.12 a task that waited for a yes as the hub was started again
    /// ended «не получилось», with words about a lost connection.
    pub fn close(&self) {
        self.closing.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// The hub is stopping.
    pub(super) fn closing(&self) -> bool {
        self.closing.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// An executor's message.
    pub fn heard(self: &Arc<Self>, executor: &'static str, report: Report) {
        match report {
            Report::Ended { target, state, .. } if self.closing() && cut_by_the_stop(state) => {
                tracing::info!(target: "talk", "{executor}: the run on {target} is cut by the hub's stop ({})", state.as_str());
            }
            Report::Working(began) => self.began(executor, began),
            Report::Ended { target, state, line, title } => {
                // A thing has one run at a time: when it ends, no work on it goes on. The newest one going takes the
                // end; an older one still going on the same thing — its words went into this run, or its own end once
                // reached a newer record — ends with it, quietly. On 19.11 such a twin hung «идёт» for twenty minutes
                // after its run had ended, and «Остановить» could not end it.
                let going: Vec<Work> = self.works.of_thing(executor, &target).into_iter().filter(Work::going).collect();
                let Some((work, twins)) = going.split_first() else { return };
                for twin in twins {
                    let closed = self.works.update(&twin.id, |twin| {
                        twin.state = state;
                        if let Some(title) = &title {
                            twin.title = title.clone();
                        }
                    });
                    if let Some(twin) = closed {
                        tracing::info!(target: "talk", "work {}: its thing {target} ended its run with work {}", twin.id, work.id);
                        self.told(&twin, "closed");
                    }
                }
                // A build put on the desk at once (the full mode) is told in one line: «…: новая версия уже на столе.»
                let line = match line {
                    None if state == WorkState::Done && work.kind == super::works::APP => {
                        // «Верни как было» undoes it, as a version put on the desk after «Готово».
                        self.edited(work.device(), &target);
                        let title = title.clone().unwrap_or_else(|| work.title.clone());
                        Some(pack::fill(pack::of(self.lang_of_work(work)).work.build.updated, &[("title", &title)]))
                    }
                    // A draft made at the bench is said once it is checked (`finish_made`): until then no line,
                    // so «Готово» is not the agent's words before the draft's check (stage 3).
                    _ if work.bench_draft().is_some() && matches!(state, WorkState::Ready | WorkState::Unfinished) => {
                        None
                    }
                    line => line,
                };
                let changed = self.works.update(&work.id, |work| {
                    work.state = state;
                    if let Some(line) = line {
                        work.result = Some(WorkResult { line, end: None, ..WorkResult::default() });
                    }
                    // The thing is called what its maker named it.
                    if let Some(title) = title {
                        work.title = title;
                    }
                });
                let Some(work) = changed else { return };
                // A place is free: the queue moves.
                self.run_queue();
                // A run that ended with something to say: its line, its question, said where it was asked.
                if matches!(state, WorkState::Ready | WorkState::Unfinished | WorkState::Failed) {
                    self.finished(work);
                    return;
                }
                // The drafts an agent's work made at the bench end their runs with it (stage 3).
                self.settle_made(&work);
                if state == WorkState::Done && work.result.is_some() {
                    // Done by itself with its line (a new version put on the desk at once, the full mode): said,
                    // nothing asked.
                    self.told(&work, "done");
                    self.ready_aloud(&work);
                } else {
                    self.told(&work, state.as_str());
                }
            }
            Report::Read { target } => {
                let Some(work) = self.works.going_on(executor, &target) else { return };
                let now = now_ms();
                let unread = work.notes.iter().any(|note| note.read_at.is_none());
                let changed = self.works.update(&work.id, |work| work.read_notes(now));
                // Its doer took the person's words: what its next plan adds is theirs, and what that plan leaves out
                // the home puts at its end (step 4 of docs/plans/continuous-talk-b9.md; every executor since layer 3
                // of docs/plans/continuous-talk-b9-fixes.md, a folder work's alone before).
                if unread {
                    self.plan_taking(&work.id);
                }
                if let Some(work) = changed {
                    self.told(&work, "note-read");
                }
            }
            Report::Decided { target, end } => {
                // What became of the thing answers every work of it that waits: the newest one, and an older version
                // still asking «Доделать?» or «На стол?» — on 19.11 one such stayed «Ждёт вас · 1» after the thing
                // was on the desk, with nothing to show behind it.
                let mut works = self.works.of_thing(executor, &target);
                // An agent's work that made the draft at the bench waits for it too (stage 3).
                if executor == super::works::WORKSHOP {
                    works.extend(self.works.made_of(&target));
                    works.sort_by_key(|work| std::cmp::Reverse(work.started_at));
                }
                for (at, work) in works.iter().enumerate() {
                    if at > 0 && !work.awaiting() {
                        continue;
                    }
                    let changed = self.works.update(&work.id, |work| {
                        let line = work.result.take().map(|result| result.line).unwrap_or_default();
                        work.result = Some(WorkResult { line, end: Some(end), ..WorkResult::default() });
                        work.question = None;
                        if !work.going() {
                            work.state = WorkState::Done;
                        }
                    });
                    if let Some(work) = changed {
                        self.told(&work, "decided");
                    }
                }
            }
        }
    }

    /// A run began on a thing: the work the layer started for it, the one going on with it, or a new record — a
    /// run started elsewhere (the panel's workshop) is a work too.
    fn began(&self, executor: &'static str, began: Began) {
        // A thing an agent's work makes at the bench (a draft with the agent's work on its card): the work is the
        // agent's, its target stays the agent's task; the bench keeps the draft in the work's `made`.
        if began.work.as_deref().and_then(|id| self.works.get(id)).is_some_and(|work| work.executor != executor) {
            return;
        }
        let known = began
            .work
            .as_deref()
            .and_then(|id| self.works.get(id))
            .filter(|work| work.going())
            .or_else(|| self.works.going_on(executor, &began.target));
        if let Some(work) = known {
            let target = began.target.clone();
            if let Some(work) = self.works.update(&work.id, |work| {
                work.target = Some(target);
                if work.title.trim().is_empty() {
                    work.title = began.title.clone();
                }
            }) {
                let work = self.made_draft(work);
                self.told(&work, "working");
            }
            return;
        }
        let before = self.works.of_target(executor, &began.target);
        let again = before.is_some();
        // A work system's work (talk/systems.rs): its system by the target, begun outside when the layer did not ask.
        let system = (executor == super::systems::SYSTEM_EXECUTOR)
            .then(|| super::systems::system_of(&began.target).map(str::to_string))
            .flatten();
        let outside = system.is_some() && began.work.is_none();
        // A session run by hand is one work, however many turns it takes (the live check of 05.12: one session was in
        // «Работы» about 20 times): its next turn — or the same session seen again after a restart — opens it again.
        if let Some(before) = before.filter(|before| outside && before.outside && !before.removed()) {
            let title = began.title.clone();
            if let Some(work) = self.works.update(&before.id, |work| {
                work.state = WorkState::Working;
                work.ended_at = None;
                work.result = None;
                work.question = None;
                work.said_at = None;
                // This turn's start: it is new on top of «Работы», and «12 мин» counts this turn.
                work.started_at = now_ms();
                if !title.trim().is_empty() {
                    work.title = title;
                }
            }) {
                self.told(&work, "working");
            }
            return;
        }
        let kind = if system.is_some() { super::works::SYSTEM } else { APP };
        let new = NewWork {
            kind,
            face: began.face,
            executor: executor.to_string(),
            target: Some(began.target),
            title: began.title,
            brief: began.brief,
            origin: began.origin,
            again,
        };
        // Begun outside: a course of its own (finding 7 of the hand check of 09.12).
        let work = if outside { self.works.create_outside(new) } else { self.works.create(new) };
        let work = match system {
            Some(system) => self.works.update(&work.id, |work| work.system = Some(system)).unwrap_or(work),
            None => self.made_draft(work),
        };
        self.supersede(&work);
        self.told(&work, "started");
    }

    /// The Workshop's work on a draft: the draft is a thing it made (`Work.made`).
    fn made_draft(&self, work: Work) -> Work {
        let (Some(target), true) = (work.target.clone(), work.kind == APP && work.executor == super::works::WORKSHOP)
        else {
            return work;
        };
        let draft = super::works::Made {
            kind: super::works::made::DRAFT.into(),
            id: target,
            title: work.title.clone(),
            at: now_ms(),
        };
        self.keep_made(&work.id, draft).unwrap_or(work)
    }

    /// A new version of a thing began: the questions its older works still ask («Доделать?», «На стол или
    /// примерить?») are answered by it — they leave «Ждёт вас». On 19.11 «Доделать» began the new version, and the old
    /// «не доделано» kept asking with nothing behind it.
    pub(super) fn supersede(&self, newer: &Work) {
        let Some(target) = newer.target.as_deref() else { return };
        for older in self.works.of_thing(&newer.executor, target) {
            if older.id == newer.id || older.question.is_none() || !older.awaiting() {
                continue;
            }
            if let Some(older) = self.works.update(&older.id, |older| older.question = None) {
                self.told(&older, "answered");
            }
        }
    }

    /// A round of the model on an executor's thing (the workshop's agent on its draft): what it spent, summed into the
    /// work going on with it.
    pub fn spent(&self, executor: &str, target: &str, usage: &crate::dialog::llm::LlmUsage) {
        let Some(work) = self.works.going_on(executor, target) else { return };
        self.works.update(&work.id, |work| {
            work.tokens.input += usage.input;
            work.tokens.output += usage.output;
            work.tokens.cache_read += usage.cache_read.unwrap_or(0);
            work.tokens.cache_write += usage.cache_write.unwrap_or(0);
            work.tokens.rounds += 1;
        });
    }

    /// The task an agent connected by its address is on now, by its key's id (the model door's deals go by
    /// `agent:<id>`, mcp/agent_model.rs): the one work going on in its system `agent-<id>`. Two at once: none, and the
    /// deal stays the agent's alone.
    pub fn agent_work(&self, key_id: &str) -> Option<super::works::Work> {
        self.works.going_in_system(&format!("agent-{key_id}"))
    }

    /// The work of an executor's thing, whole: the simple agent's task by its id in the agent (`dw-<id>`).
    pub fn work_at(&self, executor: &str, target: &str) -> Option<super::works::Work> {
        self.works.of_target(executor, target)
    }

    /// The work of an executor's thing (the workshop's agent on its draft), going or just ended: what a deal belongs
    /// to — the run's answer may end after its work did.
    pub fn work_of(&self, executor: &str, target: &str) -> Option<String> {
        self.works.of_target(executor, target).map(|work| work.id)
    }

    /// When a work began: what its deals and its own budget are counted from (the router, src/router/budgets.rs).
    pub fn began_at(&self, id: &str) -> Option<u64> {
        self.works.get(id).map(|work| work.started_at)
    }

    /// Who does a work and where, as the block «Сейчас» says it: a system's work by the system's title, begun outside
    /// or here, and its folder; a work in a work folder by the folder's name. None: the work's own face.
    fn about_work(
        &self,
        systems: Option<&super::systems::SystemExecutor>,
        work: &Work,
        words: &super::pack::WorkWords,
    ) -> Option<String> {
        use super::pack::fill;
        if work.kind == super::works::SYSTEM {
            let (system, place) = systems?.about_work(work)?;
            let mut marks = Vec::new();
            if work.outside {
                marks.push(words.system.now_outside.to_string());
            }
            if let Some(place) = place {
                marks.push(fill(words.system.now_place, &[("place", &place)]));
            }
            if self.unheard(work) {
                marks.push(words.system.now_unheard.to_string());
            }
            return Some(if marks.is_empty() { system } else { format!("{system} ({})", marks.join(", ")) });
        }
        if work.kind == super::works::FOLDER {
            let port = self.folders().and_then(|executor| executor.giving())?;
            let id = port.folder_of(work.target.as_deref()?)?;
            let name = port.folders().into_iter().find(|(folder, _)| *folder == id).map(|(_, name)| name)?;
            return Some(fill(words.folder.face_in, &[("folder", &name)]));
        }
        None
    }

    /// The folders a work can begin in now, by id and name: this computer's, or a Турбо's for a hub with none of its
    /// own (`start_on_turbo`). What «Сейчас», the home's passport and a refused work name is read from here, so none of
    /// them offers a folder a work is then refused in (29.12: the agent was told of a project, tried it and was told
    /// there is none).
    pub fn work_folders(&self) -> Vec<(String, String)> {
        if let Some(port) = self.folders().and_then(|folders| folders.giving()) {
            return port.folders();
        }
        let remote = self.systems().map(|systems| systems.remote_folders()).unwrap_or_default();
        remote.into_iter().map(|kept| (kept.folder, kept.name)).collect()
    }

    /// The folders a work can begin in, each by its id with every name it is called by: its own first.
    pub(super) fn folders_called(&self) -> Vec<(String, Vec<String>)> {
        let port = self.folders().and_then(|folders| folders.giving());
        let others = port.map(|port| port.other_names()).unwrap_or_default();
        let folders = self.work_folders().into_iter();
        folders
            .map(|(id, name)| {
                let more = others.iter().filter(|(of, _)| *of == id).map(|(_, other)| other.clone());
                let names = std::iter::once(name).chain(more).collect();
                (id, names)
            })
            .collect()
    }

    /// The projects for the block «Сейчас», each once: the folders a work can begin in, and beside them the places only
    /// the sessions of the systems were in. At most `PROJECTS` in all.
    fn projects(&self, systems: Option<&super::systems::SystemExecutor>) -> (Vec<String>, Vec<String>) {
        const PROJECTS: usize = 10;
        // A project card's line (step 2 of docs/plans/works-context.md): its name and the other names it is called by.
        let folders = self.folders_called();
        let mut names: Vec<String> = folders.iter().map(|(_, names)| super::home_asks::called(names)).collect();
        let mut seen = systems.map(|systems| places_beside(systems, &folders)).unwrap_or_default();
        names.truncate(PROJECTS);
        seen.truncate(PROJECTS - names.len());
        (names, seen)
    }

    /// The block «Сейчас» for a device, in the language given (the character's).
    pub fn now(&self, device: &str, lang: impl pack::Language) -> String {
        let works = self.home_works(device);
        let doing = |work: &Work| self.executor(&work.executor).and_then(|executor| executor.status(work));
        let words = pack::of(lang).work;
        let desk: Vec<String> = self
            .desk
            .get()
            .map(|desk| desk())
            .unwrap_or_default()
            .into_iter()
            .map(|app| {
                let turbo = if app.turbo { words.turbo } else { "" };
                format!("{} [{}]{turbo}", app.title, app.id)
            })
            .collect();
        let now = now_ms();
        let written = self.outbox.get().and_then(Weak::upgrade).map(|outbox| outbox.now_lines(now)).unwrap_or_default();
        // Who does each work and where, and the projects: the registry's systems, whichever are connected — none,
        // one or several (docs/plans/works-context.md, the index).
        let systems = self.systems();
        let about = |work: &Work| self.about_work(systems.as_deref(), work, words);
        let (projects, seen) = self.projects(systems.as_deref());
        let sources = Sources {
            works: &works,
            doing: &doing,
            desk: &desk,
            written: &written,
            about: &about,
            projects: &projects,
            seen: &seen,
            now,
        };
        let block = now::block(pack::of(lang), &sources);
        // The chat's last files: their names stay known after the history starts over (docs/plans/chat-attach.md).
        let files = self.chat_files(device);
        let mut lines: Vec<String> = Vec::from_iter((!block.is_empty()).then_some(block));
        lines.extend(super::attach::recent_line(&files, pack::of(lang)));
        lines.extend(self.missing.get().map(|missing| missing()).unwrap_or_default());
        lines.join("\n")
    }

    /// The picture of a device for a model's decision (talk/recent.rs): «Чутьё»'s, or the face's and the window
    /// reader's with the hot result. The labels are «Сейчас»'s in the device's language.
    pub fn recent(&self, device: &str, reader: super::recent::Reader) -> String {
        self.recent_in(&TalkOf::Device(device.to_string()), device, reader)
    }

    /// The same for a phrase said in this talk: a project's and a task's own works come first (talk/place.rs).
    pub fn recent_in(&self, talk: &TalkOf, device: &str, reader: super::recent::Reader) -> String {
        self.recent_to(talk, device, None, reader)
    }

    /// The same for the answer to one phrase, by its origin: what «Чутьё» said of this very phrase stands in it, also
    /// when others are answered beside it.
    pub fn recent_to(
        &self,
        talk: &TalkOf,
        device: &str,
        said: Option<&super::Origin>,
        reader: super::recent::Reader,
    ) -> String {
        let works = self.pictured(talk);
        let ours = |work: &Work| self.shows(talk, work);
        let step = |work: &Work| self.executor(&work.executor).and_then(|executor| executor.details(work));
        let question = self.asked.open_any(device).map(|question| {
            let text = question.pending.as_ref().and_then(|pending| pending.question.clone()).or_else(|| {
                self.works.get(&question.work).and_then(|work| work.question.map(|question| question.text))
            });
            super::recent::Open {
                text,
                work: Some(question.work.clone()).filter(|work| !work.is_empty()),
                age_ms: question.age().as_millis() as u64,
            }
        });
        let phrases = self.works.phrases_on(device);
        let pack = pack::of(self.lang(device));
        let label = pack.work.label;
        let quick = self.quick_work(said.map_or(device, |said| said.lane())).map(|work| {
            let line = pack::fill(pack.work.system.quick, &[("label", &format!("[{label}{work}]"))]);
            (work, line)
        });
        // Only a computer's and a phone's lines name the home's speakers: what the device cannot do, a speaker of the
        // home can; what it can of the speaker's own (its timers); and what plays there, which is told from here.
        let far = device == super::origin::COMPUTER || crate::core::origin::is_phone(device);
        let home = if far { self.home_devices() } else { Vec::new() };
        let speaker = super::recent::speaker_of(&home, device, None);
        let own = super::recent::own_of(&home, device);
        let sources = super::recent::Sources {
            device,
            works: &works,
            step: &step,
            unheard: &|work| self.unheard(work),
            question,
            offer: self.offered_now(device),
            cut: self.mark_now(device).cut,
            phrases: &phrases,
            label,
            now: now_ms(),
            speaker,
            own,
            home,
            judged: self.judged_now(device, said),
            read: self.read_now(device, said),
            quick,
            ear: self.works.ear_now(device),
            agents: self
                .systems()
                .map(|systems| systems.listed_agents().into_iter().map(|agent| agent.title).collect())
                .unwrap_or_default(),
            talks: self.talked_on(device),
            within: talk.stays().then(|| super::recent::Within {
                head: self.head_of(talk, label, reader),
                ours: &ours,
                always: matches!(talk, TalkOf::Task(_)),
            }),
            inside: self.said_inside(talk, label),
        };
        // The modes on here and their acts (М2 of docs/plans/continuous-talk-b9-fixes.md): the face and «Чутьё» read
        // «можешь больше не слушать» by its sense and do the act, never say it done with nothing done.
        let mut text = super::recent::block(reader, &sources);
        text.push_str(&super::modes::told(&self.modes_on(device)));
        text.trim_start().to_string()
    }

    /// The works the device's picture names (`recent::ids`), for the course's `pick`.
    pub fn picture_ids(&self, talk: &TalkOf, device: &str) -> Vec<String> {
        let works = self.pictured(talk);
        let ours = |work: &Work| self.shows(talk, work);
        let question = self.asked.open_any(device).map(|question| super::recent::Open {
            text: None,
            work: Some(question.work.clone()).filter(|work| !work.is_empty()),
            age_ms: question.age().as_millis() as u64,
        });
        let sources = super::recent::Sources {
            device,
            works: &works,
            step: &|_| None,
            unheard: &|_| false,
            question,
            offer: None,
            cut: false,
            phrases: &[],
            label: "",
            now: now_ms(),
            speaker: None,
            own: Vec::new(),
            home: Vec::new(),
            judged: None,
            read: None,
            quick: None,
            ear: None,
            agents: Vec::new(),
            talks: self.talked_on(device),
            within: talk.stays().then_some(super::recent::Within {
                head: None,
                ours: &ours,
                always: matches!(talk, TalkOf::Task(_)),
            }),
            inside: Vec::new(),
        };
        super::recent::ids(&sources)
    }

    /// What the face is shown of the works in a talk, as their records have them now (`recent::shown`): taken before
    /// its turn, for the check of its words (thinking/receipts.rs).
    pub fn shown(&self, talk: &TalkOf, device: &str) -> String {
        let works = self.pictured(talk);
        let step = |work: &Work| self.executor(&work.executor).and_then(|executor| executor.details(work));
        super::recent::shown(&works, &self.picture_ids(talk, device), pack::of(self.lang(device)).work.label, step)
    }

    /// The work whose result was said last on a device, while it is hot.
    pub fn hot_on(&self, device: &str) -> Option<Work> {
        let works = self.works.all(None, None);
        super::recent::hot(&works, device, now_ms()).cloned()
    }

    /// A work whole for the face's `work_open`: by its id or its label («[р3]», «р3», «3»).
    pub fn work_whole(&self, device: &str, work: &str) -> Option<String> {
        let id: String = work.chars().filter(char::is_ascii_digit).collect();
        let work = self.works.get(&id)?;
        Some(super::recent::whole(&work, pack::of(self.lang(device)).work.label, super::recent::OPEN_CHARS))
    }

    /// Files attached at the chat's line with this phrase: kept for «Сейчас», and for a work given from it.
    pub fn attached(&self, origin: &super::Origin, files: &[super::attach::AttachedFile]) {
        let at = now_ms();
        let files: Vec<super::attach::ChatFile> =
            files.iter().map(|file| super::attach::ChatFile::of(file, at)).collect();
        {
            let mut kept = self.files.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let list = kept.entry(origin.device.clone()).or_default();
            list.retain(|known| files.iter().all(|file| file.path != known.path));
            list.extend(files.iter().cloned());
            let over = list.len().saturating_sub(super::attach::RECENT);
            list.drain(..over);
        }
        self.goes_with(origin, files);
    }

    /// The device's files attached lately, the newest last.
    pub fn chat_files(&self, device: &str) -> Vec<super::attach::ChatFile> {
        self.files.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(device).cloned().unwrap_or_default()
    }

    /// Whether a file of this address was attached lately, for the model to have.
    pub(super) fn sent_now(&self, address: &str) -> bool {
        let kept = self.files.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        kept.values().flatten().any(|file| file.open && file.address == address)
    }

    /// These files go with this phrase, wherever it is given: they came with it, or a model named them for its task.
    fn goes_with(&self, origin: &super::Origin, files: Vec<super::attach::ChatFile>) {
        let phrase = self.works.phrase_at(origin).unwrap_or_default();
        let mut with = self.with.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let kept = with.entry(origin.device.clone()).or_default();
        kept.retain(|(at, known)| *at != phrase || files.iter().all(|file| file.path != known.path));
        kept.extend(files.into_iter().map(|file| (phrase, file)));
        let over = kept.len().saturating_sub(super::attach::RECENT * 2);
        kept.drain(..over);
    }

    /// The files that go with this phrase to an agent. A film sent half an hour ago is not of a task about something
    /// else (the owner's check of 25.12: it went to «Найди фильмы на вечер»): it goes when the task names it.
    pub fn files_with(&self, origin: &super::Origin) -> Vec<super::attach::ChatFile> {
        let phrase = self.works.phrase_at(origin).unwrap_or_default();
        let with = self.with.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let kept = with.get(&origin.device).into_iter().flatten();
        kept.filter(|(at, _)| *at == phrase).map(|(_, file)| file.clone()).collect()
    }

    /// The files a task is about, by the names a model gave them: of the files sent here lately and of what the talk
    /// is about now. They go with the phrase from now on; the names nothing here has are given back.
    pub fn named_with(&self, origin: &super::Origin, names: &[String]) -> Vec<String> {
        let sent = self.chat_files(&origin.device);
        let about = self.about_now(&self.talk_of(origin));
        let (mut found, mut unknown) = (Vec::new(), Vec::new());
        for name in names.iter().map(|name| name.trim()).filter(|name| !name.is_empty()) {
            let known = sent.iter().rev().find(|file| file.called(name)).cloned();
            let known = known.or_else(|| about.iter().find(|thing| thing.called(name)).map(|thing| thing.to_file()));
            match known {
                Some(file) => found.push(file),
                None => unknown.push(name.to_string()),
            }
        }
        self.goes_with(origin, found);
        unknown
    }

    /// The task is about what this talk is about («Чутьё» said so): all of it goes with the phrase.
    pub fn about_goes_with(&self, origin: &super::Origin) {
        let about = self.about_now(&self.talk_of(origin));
        self.goes_with(origin, about.iter().map(super::subject::Thing::to_file).collect());
    }

    /// The works of the whole home, this device's first, each side the newest first (docs/plans/audio-interface-3.md,
    /// «Н2»): begun at the station, it goes on at the desk — «как там виджет?» at the computer reaches it.
    pub fn home_works(&self, device: &str) -> Vec<Work> {
        let mut works = self.works.all(None, None);
        works.sort_by_key(|work| work.device() != device);
        works
    }
}

/// A person's reply to a work's question as the course keeps it (`work.answer`): the words they gave — the option they
/// picked, their own words — and what it was (`reply`: yes, no, choice, words). Yes and no have no words: the panel
/// says them in its own language.
pub(super) fn answer_words(
    reply: &super::system::Reply,
    expects: Option<&super::system::Expects>,
) -> (Option<String>, serde_json::Value) {
    use super::system::{Expects, Reply};
    let (said, what) = match (reply, expects) {
        (Reply::Yes, _) => (None, "yes"),
        (Reply::No, _) => (None, "no"),
        (Reply::Choice(at), Some(Expects::Choice { options })) => (options.get(*at).cloned(), "choice"),
        (Reply::Choice(_), _) => (None, "choice"),
        (Reply::Free(words), _) => (Some(words.trim().to_string()).filter(|words| !words.is_empty()), "words"),
    };
    (said, serde_json::json!({ "change": "answered", "reply": what }))
}
