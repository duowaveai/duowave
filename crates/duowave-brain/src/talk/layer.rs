//! `TalkLayer` (docs/plans/audio-interface.md, «Слой разговора»): one service per gateway, its state per device —
//! the records of works, what the brain knows now. Executors report to it; the brain's request reads its block; the
//! panel reads its works. (`Talk` in this module is the answer on its way — the mic mode's name.)

use std::sync::{Arc, OnceLock, RwLock, Weak};

use super::executor::{Began, Executor, Presence, Report};
use super::now::{self, Sources};
use super::pack;
pub use super::works::{End, NewWork, Outcome, Work, WorkResult, WorkState, Works, APP};
use crate::core::events::{EventBus, GatewayEvent};
use crate::memory::text::Lang;
use crate::storage::Db;
use crate::utils::time::now_ms;

/// The apps that are on, for the block: their ids and titles — «Погода [weather]», so a thing is named by its id —,
/// and whether each runs on the home's Турбо.
pub type Desk = Arc<dyn Fn() -> Vec<DeskApp> + Send + Sync>;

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

/// Who keeps a device's conversation past its pause, until when (ms).
pub type Hold = Arc<dyn Fn(&str, u64) + Send + Sync>;

/// The house's Турбо as the talk wakes one («Разбудить?», src/home/turbo_devices.rs gives it — a floor above).
pub trait TurboWake: Send + Sync {
    /// A Турбо's name in the house.
    fn name_of(&self, helper: &str) -> Option<String>;
    /// Wakes it over the home network and waits as long as a station's answer can: whether it is on the line again.
    fn wake_for_voice<'a>(&'a self, helper: &'a str) -> futures::future::BoxFuture<'a, Result<bool, String>>;
}

pub struct TalkLayer {
    /// Itself, for what it does later: the queue moves on its own timer.
    me: Weak<TalkLayer>,
    /// The works, as the executors of every floor see them (the MCP's background tools: src/mcp/talk_work.rs).
    pub works: Works,
    /// One's own words for the actions on works, and where they are kept (talk/own_words.rs, stage 7).
    pub(super) own_words: RwLock<Vec<super::own_words::OwnWord>>,
    /// Each device's last phrase as heard: a work system named in it, when the model did not pass it on (the hand
    /// check of 27.11).
    pub(super) last_heard: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// Each device's files attached at the chat's line lately, the newest last (attach.rs): «Сейчас» names them, a
    /// work begun soon after gets their places.
    files: std::sync::Mutex<std::collections::HashMap<String, Vec<super::attach::ChatFile>>>,
    /// The gateway's settings, once they stand (`keep_words_in`): one's own words are kept there, and the admin's
    /// «Поручать агенту» for the household's voice is read there.
    pub(super) settings: OnceLock<Arc<crate::settings::SettingsService>>,
    /// The workshop's door of each device (door.rs).
    pub door: super::door::Door,
    /// The question each device was just asked (asked.rs).
    pub asked: super::asked::Asked,
    pub(crate) events: EventBus,
    executors: RwLock<Vec<Arc<dyn Executor>>>,
    pub(super) desk: OnceLock<Desk>,
    langs: OnceLock<Langs>,
    /// Where a station says «Готово» (ready.rs), once the session registry stands.
    pub(super) turns: RwLock<Option<Arc<dyn crate::ear::TurnStation>>>,
    /// A line a station did not say to its end: said once more after the device's next conversation.
    pub(super) unsaid: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// The last new version a device's voice put on the desk at once, for «верни как было»: the thing and when.
    pub(super) edits: std::sync::Mutex<std::collections::HashMap<String, (String, u64)>>,
    /// Phrases to keep ahead in our own voice (a work's «…: готово.»), once the voice stands.
    warm: OnceLock<Arc<dyn Fn(Vec<String>) + Send + Sync>>,
    /// Who keeps a device's conversation past its pause (the dialog), until when.
    hold: OnceLock<Hold>,
    /// The work a device's phrase began or added to last, and when: the panel's talk answers with it (`work`).
    touched: std::sync::Mutex<std::collections::HashMap<String, (String, u64)>>,
    /// The work a device's phrase acted on last (began, added to, asked about, put on the desk), and when: the history
    /// keeps its line in place of the layer's phrase (`fact_since`).
    acted: std::sync::Mutex<std::collections::HashMap<String, (String, u64)>>,
    /// Reads a phrase about the works before the talk (reader.rs), once the dialog stands.
    reader: OnceLock<Arc<super::reader::Reader>>,
    /// The works whose thing goes on the desk once it is ready: «на стол» was said while it was being made.
    pub(super) planned: std::sync::Mutex<std::collections::HashSet<String>>,
    /// The day (since the epoch) each device last heard how to add on the way.
    hinted: std::sync::Mutex<std::collections::HashMap<String, u64>>,
    /// What an executor said of a work as it began, until its «Делаю» takes it.
    notes: std::sync::Mutex<std::collections::HashMap<String, String>>,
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
    /// The outbox (docs/plans/always-on.md, section 5): a work's «Готово» on a station goes through rules A.
    pub(super) outbox: OnceLock<Weak<crate::outbox::Outbox>>,
    /// «Распределитель» at Thinking's `work_start` with no folder (docs/plans/always-on.md, R1).
    hand_off: OnceLock<HandOff>,
    /// What «Распределитель» did with a device's last phrase, once it decided (R3).
    beside: OnceLock<BesideOf>,
    /// «Распределитель» as the shapes' desk (shape.rs): its verdict, a shape named, the answer to «Делать?».
    pub(super) shapes: OnceLock<std::sync::Weak<dyn super::shape::ShapeDesk>>,
}

/// What «Распределитель» says of Thinking's `work_start` with no folder (docs/plans/always-on.md, R1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handed {
    /// The work it began beside the phrase: that one, never a second.
    Begun(String),
    /// The agent the home's own words give the task to («Всегда так»).
    To(String),
    /// The person is asked in the chat whether to give it away: nothing begins now.
    Asked,
}

/// The hook «Распределитель» gives the layer: the phrase's origin and the task.
pub type HandOff = Arc<dyn Fn(&super::Origin, &str) -> Option<Handed> + Send + Sync>;

/// What «Распределитель» did with the phrase a device said last (docs/plans/always-on.md, R3). Thinking's turn waits
/// for it before its first word, and the tools that begin something (a work, a timer, a watch) before they begin it:
/// one phrase gets one answer, never a question above and the model's advice below it (the hand check of 05.12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Beside {
    /// Nothing of its own: Thinking answers.
    Free,
    /// It gave the task to an agent as this work: the agent keeps it, its time too.
    Begun(String),
    /// It asks the person in the chat «Агент может заняться этим в фоне и написать, когда закончит. Поручить?» (these words): the question is the answer.
    Asked(String),
    /// A command no pattern took was done («Чутьё» `command`): these words are the answer, none for a panel's action.
    Took(String),
}

/// Who waits for «Распределитель» (docs/plans/widgets-apps.md, stage 3): Thinking's first word waits for the route
/// only, never for `shape`; what begins a thing (the reader, `work_start`) waits for `shape` too, at most its deadline;
/// a tool that sets a timer waits as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Word,
    Start,
    Tool,
}

/// The hook «Распределитель» gives the layer: what it did with a device's last phrase, waited for while it decides.
pub type BesideOf = Arc<dyn Fn(&str, Gate) -> futures::future::BoxFuture<'static, Beside> + Send + Sync>;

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

/// A device's conversation is remembered this long after its work last changed.
pub const REMEMBERED_MS: u64 = 30 * 60_000;

/// A work going in its record and untouched this long, its executor at nothing on it, is settled as interrupted: the
/// time a run takes to show itself after its work began, with room to spare.
pub const SETTLE_AFTER_MS: u64 = 60_000;

/// A work begun this long after files were attached on its device gets their places in its brief.
pub const FILES_FOR_WORK_MS: u64 = 30 * 60_000;

impl TalkLayer {
    /// The layer over the works the table keeps: what went on when the gateway stopped is interrupted.
    pub fn new(db: Option<Arc<Db>>, events: EventBus) -> Arc<TalkLayer> {
        let layer = Arc::new_cyclic(|me| TalkLayer {
            me: me.clone(),
            works: Works::open(db),
            own_words: RwLock::new(Vec::new()),
            last_heard: std::sync::Mutex::new(std::collections::HashMap::new()),
            files: std::sync::Mutex::new(std::collections::HashMap::new()),
            settings: OnceLock::new(),
            door: super::door::Door::default(),
            asked: super::asked::Asked::default(),
            store: super::store::Store::new(events.clone()),
            events,
            executors: RwLock::new(Vec::new()),
            desk: OnceLock::new(),
            langs: OnceLock::new(),
            turns: RwLock::new(None),
            unsaid: std::sync::Mutex::new(std::collections::HashMap::new()),
            edits: std::sync::Mutex::new(std::collections::HashMap::new()),
            warm: OnceLock::new(),
            hold: OnceLock::new(),
            touched: std::sync::Mutex::new(std::collections::HashMap::new()),
            acted: std::sync::Mutex::new(std::collections::HashMap::new()),
            reader: OnceLock::new(),
            planned: std::sync::Mutex::new(std::collections::HashSet::new()),
            hinted: std::sync::Mutex::new(std::collections::HashMap::new()),
            notes: std::sync::Mutex::new(std::collections::HashMap::new()),
            house: OnceLock::new(),
            background: OnceLock::new(),
            folders: OnceLock::new(),
            systems: OnceLock::new(),
            chat: OnceLock::new(),
            outbox: OnceLock::new(),
            hand_off: OnceLock::new(),
            beside: OnceLock::new(),
            shapes: OnceLock::new(),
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

    /// The outbox «Готово» goes through.
    pub fn set_outbox(&self, outbox: &Arc<crate::outbox::Outbox>) {
        let _ = self.outbox.set(Arc::downgrade(outbox));
    }

    /// The works whose lines the outbox holds now (`Outbox::held_works`). None without an outbox.
    pub fn held_works(&self) -> std::collections::HashSet<String> {
        self.outbox.get().and_then(Weak::upgrade).map(|outbox| outbox.held_works()).unwrap_or_default()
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

    /// An executor joins: from now on it reports here.
    pub fn add_executor(self: &Arc<Self>, executor: Arc<dyn Executor>) {
        let me = Arc::downgrade(self);
        executor.listen(Arc::new(move |name: &'static str, report: Report| {
            if let Some(layer) = me.upgrade() {
                layer.heard(name, report);
            }
        }));
        self.executors.write().unwrap_or_else(|poisoned| poisoned.into_inner()).push(executor);
    }

    pub(super) fn executor(&self, name: &str) -> Option<Arc<dyn Executor>> {
        let executors = self.executors.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        executors.iter().find(|executor| executor.name() == name).cloned()
    }

    /// The apps on the desk, once the plugins stand.
    pub fn set_desk(&self, desk: Desk) {
        let _ = self.desk.set(desk);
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
        let _ = self.langs.set(langs);
    }

    /// The language the talk speaks on a device (docs/plans/multilingual-speech.md, «The language of a phrase»): its
    /// latest phrase's; none heard yet — its character's letters (the household's when they tell nothing), Russian
    /// until the personas are known.
    pub fn lang(&self, device: &str) -> &'static str {
        if let Some(spoken) = self.works.spoken(device) {
            return spoken;
        }
        let letters = self.langs.get().map(|langs| langs(device)).unwrap_or(Lang::Ru);
        crate::locale::packs::intern(&pack::Language::code(letters))
    }

    /// The language of the device's latest phrase, if one was heard.
    pub fn spoken(&self, device: &str) -> Option<&'static str> {
        self.works.spoken(device)
    }

    /// A phrase in this language on the device: the talk's words follow it.
    pub fn heard_in(&self, device: &str, language: &str) {
        self.works.heard_in(device, language);
    }

    /// The language a work speaks in later, with no phrase behind it: the one it was asked in, else the device's.
    pub fn lang_of_work(&self, work: &Work) -> &'static str {
        match work.origin.language.as_deref().and_then(crate::locale::normalize) {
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
    /// anyone else never. None: it may. Some: the words of the refusal; `admin_only` is the one for anyone else. An
    /// agent's dangerous permission is given by a tap only, whoever answers (`Question.dangerous`).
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

    /// Whether this origin may give an agent a task with no folder: «Распределитель» offers the agents only then.
    pub fn may_give_anywhere(&self, origin: &super::Origin) -> bool {
        self.agent_refused(origin, AgentReach::NoFolder, "").is_none()
    }

    /// The agents a task with no folder can go to, as «Распределитель»'s cards (talk/systems.rs).
    pub fn agents(&self) -> Vec<super::systems::AgentCard> {
        self.systems().map(|executor| executor.agents()).unwrap_or_default()
    }

    /// «Распределитель» at Thinking's `work_start` with no folder (R1).
    pub fn set_hand_off(&self, hand_off: HandOff) {
        let _ = self.hand_off.set(hand_off);
    }

    pub(super) fn handed(&self, origin: &super::Origin, task: &str) -> Option<Handed> {
        self.hand_off.get().and_then(|hand_off| hand_off(origin, task))
    }

    /// «Распределитель» beside each phrase (R3).
    pub fn set_beside(&self, beside: BesideOf) {
        let _ = self.beside.set(beside);
    }

    /// What «Распределитель» did with the device's last phrase: waited for while it still decides, at most its own
    /// deadline. With no «Распределитель», nothing.
    pub async fn beside(&self, device: &str, gate: Gate) -> Beside {
        match self.beside.get() {
            Some(beside) => beside(device, gate).await,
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

    /// The work a device's phrase began or added to since `since` (ms since the epoch), if any.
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

    pub fn touched_since(&self, device: &str, since: u64) -> Option<String> {
        let touched = self.touched.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        touched.get(device).filter(|(_, at)| *at >= since).map(|(work, _)| work.clone())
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
                work.target = Some(started.target.clone());
                work.title = started.title.clone();
            })
            .unwrap_or(work);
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
        let question = crate::tr!("Разбудить {name}?", name = name);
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
            return crate::tr!("Будить некого: Турбо в доме нет.");
        };
        let name = house.name_of(helper).unwrap_or_else(|| crate::tr!("компьютер"));
        if !yes {
            return crate::tr!("Хорошо. Тогда разбудите {name} сами и скажите ещё раз.", name = name);
        }
        match house.wake_for_voice(helper).await {
            Ok(true) => crate::tr!("{name} проснулся. Скажите ещё раз, что хотели.", name = name),
            Ok(false) => crate::tr!(
                "Сигнал пробуждения отправлен, но {name} ещё не на связи. Если он не проснётся через минуту, разбудите его сами.",
                name = name
            ),
            Err(why) => crate::tr!("Не разбудить: {why} Разбудите {name} сами.", why = why, name = name),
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

    /// The queue moves: each work waiting starts when the limits let it — when a work ends (two at once), or once
    /// its device's two minutes passed (a new one by voice).
    pub(super) fn run_queue(&self) {
        let mut waiting = self.works.all(None, Some(WorkState::Queued));
        waiting.sort_by_key(|work| (work.started_at, work.id.parse::<u64>().unwrap_or(0)));
        for work in waiting {
            // A desk's widget after the first waits for the one before, and holds nothing back (shape.rs).
            let follows = super::shape::follows(&work.brief);
            if follows && self.waits_for_its_turn(&work) {
                continue;
            }
            match self.works.may_start_kind(&work.kind, &work.origin, work.again || follows, now_ms()) {
                Ok(()) => {
                    // A thing's build starts when its builder is free, or the choice made again starts it
                    // (builds.rs).
                    let work = if work.kind == APP && work.executor == super::works::WORKSHOP {
                        match self.build_leaves_queue(&work) {
                            Some(work) => work,
                            None => continue,
                        }
                    } else {
                        work
                    };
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
        let works: Vec<Work> =
            self.works.all(None, None).into_iter().filter(|work| work.target.as_deref() == Some(target)).collect();
        let Some(executor) = works.first().and_then(|work| self.executor(&work.executor)) else { return };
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
            .filter_map(|work| work.target)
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
        for work in self.works.all(None, None) {
            if !work.going() || now.saturating_sub(work.updated_at) < SETTLE_AFTER_MS {
                continue;
            }
            let Some(executor) = self.executor(&work.executor) else { continue };
            if executor.running(&work) != Some(false) {
                continue;
            }
            if let Some(work) = self.works.update(&work.id, |work| work.state = WorkState::Interrupted) {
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

    /// A device's phrase acted on a work now: the history keeps that work's line for the phrase (`fact_since`).
    pub(super) fn acted_on(&self, device: &str, work: &str) {
        let mut acted = self.acted.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        acted.insert(device.to_string(), (work.to_string(), now_ms()));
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
        self.works.update(&work.id, |work| {
            if let Some(question) = work.question.as_mut() {
                question.asked_at = Some(now_ms());
                question.outcome = None;
            }
        });
    }

    /// How the asking of a work's question ended: the record keeps it, the panel hears it.
    pub fn ended_asking(&self, id: &str, outcome: Outcome) {
        if id.is_empty() {
            return;
        }
        let Some(work) = self.works.update(id, |work| {
            if let Some(question) = work.question.as_mut() {
                question.outcome = Some(outcome);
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
        if question.kind != super::asked::Kind::Talk {
            self.ended_asking(&question.work, Outcome::Silent);
        }
    }

    /// The works whose question waits for the person: ready or not finished, asked, neither answered nor declined —
    /// «Ждёт вас»; and a work in a folder going on that a plan's limit holds («подождать или остановить?») or its
    /// budget («добавить ещё или остановить?»).
    pub fn waiting(&self) -> Vec<Work> {
        let asks = |work: &Work| {
            let question = work.question.as_ref().filter(|question| question.waits());
            match question.and_then(|question| question.kind) {
                Some(super::asked::Kind::Wait | super::asked::Kind::Budget) => work.going(),
                // A system's question of rights and «Делаю?» of a plan hold a going work too (docs/plans/work-systems.md,
                // stages 3 and 6) — while they can be answered: the system asks in its own place after its time.
                Some(super::asked::Kind::Permission | super::asked::Kind::Plan) => {
                    work.going() && question.is_some_and(|question| question.until == 0 || question.until > now_ms())
                }
                Some(_) => work.awaiting(),
                None => false,
            }
        };
        self.works.all(None, None).into_iter().filter(asks).collect()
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

    /// Who keeps a device's conversation past its pause: the dialog's history.
    pub fn set_hold(&self, hold: Hold) {
        let _ = self.hold.set(hold);
    }

    /// The panel hears a work change: `started`, `working`, `ready`, `failed`, `decided`… The device's conversation is
    /// remembered while the work goes on and half an hour after its last change.
    pub(super) fn told(&self, work: &Work, change: &str) {
        if let Some(hold) = self.hold.get() {
            hold(work.device(), if work.going() { u64::MAX } else { now_ms() + REMEMBERED_MS });
        }
        if matches!(change, "started" | "note") {
            let mut touched = self.touched.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            touched.insert(work.device().to_string(), (work.id.clone(), now_ms()));
            drop(touched);
            self.acted_on(work.device(), &work.id);
        }
        self.events.emit(GatewayEvent::WorkChanged {
            work: work.id.clone(),
            device: work.device().to_string(),
            change: change.to_string(),
        });
        // The clients' feed «Сейчас» is made of the works (src/client): it changed with this one.
        self.events.emit(GatewayEvent::ClientNow { why: "work".into() });
        self.course_event(work, change);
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
                let question = work.question.as_ref();
                Event::new(course::NONE, kinds::WORK_QUESTION, doer(), How::Told)
                    .text(question.map(|question| question.text.clone()).unwrap_or_default())
                    .data(serde_json::json!({ "kind": question.and_then(|question| question.kind).map(|kind| format!("{kind:?}").to_lowercase()) }))
            }
            "answered" | "replied" => Event::new(course::NONE, kinds::WORK_ANSWER, person(), How::Said)
                .data(serde_json::json!({ "change": change })),
            "note" => Event::new(course::NONE, kinds::WORK_ANSWER, person(), How::Said)
                .text(work.notes.last().map(|note| note.text.clone()).unwrap_or_default()),
            "ready" | "unfinished" | "failed" | "stopped" | "interrupted" | "done" if !work.going() => {
                let result = work.result.as_ref();
                Event::new(course::NONE, kinds::WORK_END, doer(), How::Told)
                    .text(
                        result
                            .map(|result| result.summary.clone().unwrap_or_else(|| result.line.clone()))
                            .unwrap_or_default(),
                    )
                    .data(serde_json::json!({ "outcome": state }))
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

    /// An agent's card of a work (docs/plans/own-agent/result-cards.md, «Where the card shows»): kept with the work and
    /// drawn under its card in the chat and «Сейчас»; each new one replaces the last. The work, or None when there is
    /// no such work.
    pub fn show_card(&self, work: &str, card: super::works::WorkCard) -> Option<Work> {
        let work = self.works.update(work, |work| work.card = Some(card))?;
        self.told(&work, "card");
        Some(work)
    }

    /// The work of a work system's own work, by the system's target of it (`agent-<key>/dw-…`): the newest record, going
    /// or ended.
    pub fn system_work(&self, target: &str) -> Option<Work> {
        self.works.of_target(super::systems::SYSTEM_EXECUTOR, target)
    }

    /// What the clients' «Сейчас» shows of a work beside its record (docs/plans/onboarding-computer.md, part I): the
    /// executor's own words of where a going work is, and the work system that shows it in its own window (its title),
    /// when there is one.
    pub fn work_notes(&self, work: &Work) -> (Option<String>, Option<String>) {
        let executor = self.executor(&work.executor);
        let step = executor.as_ref().filter(|_| work.going()).and_then(|executor| executor.details(work));
        let opens = executor.as_ref().and_then(|executor| executor.opens(work));
        (step, opens)
    }

    /// An executor's message.
    pub fn heard(self: &Arc<Self>, executor: &'static str, report: Report) {
        match report {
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
                        let title = title.clone().unwrap_or_else(|| work.title.clone());
                        Some(pack::fill(pack::of(self.lang_of_work(work)).work.build.updated, &[("title", &title)]))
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
                } else if state == WorkState::Done && work.result.is_some() {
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
                let changed = self.works.update(&work.id, |work| {
                    for note in work.notes.iter_mut().filter(|note| note.read_at.is_none()) {
                        note.read_at = Some(now);
                    }
                });
                if let Some(work) = changed {
                    self.told(&work, "note-read");
                }
            }
            Report::Decided { target, end } => {
                // What became of the thing answers every work of it that waits: the newest one, and an older version
                // still asking «Доделать?» or «На стол?» — on 19.11 one such stayed «Ждёт вас · 1» after the thing
                // was on the desk, with nothing to show behind it.
                let works = self.works.of_thing(executor, &target);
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
        let work = self.works.create(NewWork {
            kind,
            face: began.face,
            executor: executor.to_string(),
            target: Some(began.target),
            title: began.title,
            brief: began.brief,
            origin: began.origin,
            again,
        });
        let work = match system {
            Some(system) => self
                .works
                .update(&work.id, |work| {
                    work.system = Some(system);
                    work.outside = outside;
                })
                .unwrap_or(work),
            None => work,
        };
        self.supersede(&work);
        self.told(&work, "started");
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

    /// The projects for the block «Сейчас»: the work folders and the places of the systems' works, each once, at most
    /// `PROJECTS`.
    fn projects(&self, systems: Option<&super::systems::SystemExecutor>) -> Vec<String> {
        const PROJECTS: usize = 10;
        let port = self.folders().and_then(|folders| folders.giving());
        let others = port.as_ref().map(|port| port.other_names()).unwrap_or_default();
        // A project card's line (step 2 of docs/plans/works-context.md): its name and the other names it is called by.
        let mut names: Vec<String> = port
            .map(|port| port.folders())
            .unwrap_or_default()
            .into_iter()
            .map(|(id, name)| {
                let other: Vec<&str> =
                    others.iter().filter(|(of, _)| of == &id).map(|(_, other)| other.as_str()).collect();
                if other.is_empty() {
                    name
                } else {
                    format!("{name} ({})", other.join(", "))
                }
            })
            .collect();
        for place in systems.map(|systems| systems.places()).unwrap_or_default() {
            let lower = place.to_lowercase();
            let named = |name: &String| {
                let name = name.to_lowercase();
                name == lower || name.starts_with(&format!("{lower} ("))
            };
            if !names.iter().any(named) {
                names.push(place);
            }
        }
        names.truncate(PROJECTS);
        names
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
        let door = self.door.is_open(device);
        let now = now_ms();
        let written = self.outbox.get().and_then(Weak::upgrade).map(|outbox| outbox.now_lines(now)).unwrap_or_default();
        // Who does each work and where, and the projects: the registry's systems, whichever are connected — none,
        // one or several (docs/plans/works-context.md, the index).
        let systems = self.systems();
        let about = |work: &Work| self.about_work(systems.as_deref(), work, words);
        let projects = self.projects(systems.as_deref());
        let sources = Sources {
            works: &works,
            doing: &doing,
            desk: &desk,
            door,
            written: &written,
            about: &about,
            projects: &projects,
            now,
        };
        let block = now::block(pack::of(lang), &sources);
        // The chat's last files: their names stay known after the history starts over (docs/plans/chat-attach.md).
        let files = self.chat_files(device);
        match super::attach::recent_line(&files, pack::of(lang)) {
            Some(line) if block.is_empty() => line,
            Some(line) => format!("{block}\n{line}"),
            None => block,
        }
    }

    /// Files attached at the chat's line on a device: kept for «Сейчас» and for a work begun soon after.
    pub fn attached(&self, device: &str, files: &[super::attach::AttachedFile]) {
        let at = now_ms();
        let mut kept = self.files.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let list = kept.entry(device.to_string()).or_default();
        list.retain(|known| files.iter().all(|file| file.path != known.path));
        list.extend(files.iter().map(|file| super::attach::ChatFile::of(file, at)));
        let over = list.len().saturating_sub(super::attach::RECENT);
        list.drain(..over);
    }

    /// The device's files attached lately, the newest last.
    pub fn chat_files(&self, device: &str) -> Vec<super::attach::ChatFile> {
        self.files.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(device).cloned().unwrap_or_default()
    }

    /// The files a work begun now on a device gets: those of the last message with files, when it was lately.
    pub fn files_for_work(&self, device: &str) -> Vec<super::attach::ChatFile> {
        let files = self.chat_files(device);
        let Some(last) = files.last().map(|file| file.at) else { return Vec::new() };
        if now_ms().saturating_sub(last) > FILES_FOR_WORK_MS {
            return Vec::new();
        }
        files.into_iter().filter(|file| file.at == last).collect()
    }

    /// The works of the whole home, this device's first, each side the newest first (docs/plans/audio-interface-3.md,
    /// «Н2»): begun at the station, it goes on at the desk — «как там виджет?» at the computer reaches it.
    pub fn home_works(&self, device: &str) -> Vec<Work> {
        let mut works = self.works.all(None, None);
        works.sort_by_key(|work| work.device() != device);
        works
    }
}
