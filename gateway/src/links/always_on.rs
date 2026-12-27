//! The always-on spine in the gateway (docs/plans/always-on.md): the inbox and its worker, the one clock, the outbox,
//! and the ways the outbox reaches a person here. The spine itself is on the brain floor (src/inbox, src/clock,
//! src/outbox); this file gives it the gateway's channels and executors.
//!
//! - **Aloud:** a contact's Telegram message as the calls skill says it (the stations here and those this computer
//!   helps); a work's «Готово» as its station says it, with its question; anything else by the skills' speaker on
//!   the device near the person, once nobody is with it (up to 10 minutes, as «Готово» waits).
//! - **The chat:** the item's thread, the person's general chat, or the home's, with no sound.
//! - **The phone:** the owner's alerts' ways, as the plugins' `host.notify` and the home line's `notify`.
//!
//! A turn whose system lives on a Турбо (`<system>@<entry>`) wakes that computer when it sleeps (`TurboSleeper`).
//!
//! The judge (`SenseJudge`, D8): «Чутьё»'s kind `speak` on an item rules A let through, with the wishes of the person
//! it goes to; «Чутьё»'s journal keeps its answer, what the outbox did, and «Это надо было сказать».

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use duowave_brain::sense::{Kind as SenseKind, Sense};

use crate::clock::{Clock, Timer, WatchSpend};
use crate::core::identity::principal::Principal;
use crate::core::origin::COMPUTER;
use crate::door::Urgency;
use crate::inbox::worker::{Sleeper, Turn, Worker};
use crate::inbox::Inbox;
use crate::outbox::{judge, sources, Channel, Channels, Context, Item, Judge, NewItem, Outbox, Verdict, Why};
use crate::plugins::schedule::OwnerNotice;
use crate::router::budgets::Budget;
use crate::skills::SkillsService;
use crate::storage::Db;
use crate::talk::background::WakeCard;
use crate::talk::chat::Chat;
use crate::talk::TalkLayer;
use crate::utils::time::now_ms;

/// How long an item waits for a busy device before it stays in the chat only.
const BUSY_WAIT: Duration = Duration::from_secs(10 * 60);
const BUSY_POLL: Duration = Duration::from_secs(2);

/// The spine's parts, made once at the build.
pub struct Spine {
    pub inbox: Arc<Inbox>,
    pub worker: Arc<Worker>,
    pub clock: Arc<Clock>,
    pub outbox: Arc<Outbox>,
}

/// The inbox, the worker, the clock and the outbox over this gateway's database. `leads`: this gateway is the home's
/// centre, the one whose clock ticks.
pub fn spine(
    db: &Arc<Db>,
    settings: &Arc<crate::settings::SettingsService>,
    station: bool,
    leads: Arc<dyn Fn() -> bool + Send + Sync>,
) -> Spine {
    let zone = Arc::new(crate::talk::chat::home_zone);
    let inbox = Inbox::new(db.clone(), station);
    let worker = Worker::new(inbox.clone(), station);
    let clock = Clock::new(db.clone(), inbox.clone(), zone.clone(), leads);
    let outbox = Outbox::new(
        db.clone(),
        settings.clone(),
        station,
        zone,
        Arc::new(crate::skills::own::do_not_disturb_skill::until),
    );
    // A turn's end moves its timers: their last run, their failures in a row.
    let ticking = Arc::downgrade(&clock);
    worker.set_settled(Arc::new(move |turn, ended| {
        if let Some(clock) = ticking.upgrade() {
            clock.settled(turn, ended);
        }
    }));
    // A line to the person about a timer: turned off by its failures, its day's budget spent. In its conversation,
    // with no sound: it is the person's own timer, so quiet hours keep it in the chat.
    let noting = Arc::downgrade(&outbox);
    clock.set_note(Arc::new(move |timer, line| {
        if let Some(outbox) = noting.upgrade() {
            let text = format!("{}: {line}", timer.title);
            let item = NewItem::new(&timer.key, sources::SYSTEM, Why::Asked, Urgency::Whenever, &text)
                .person(crate::talk::background::person_of(&timer.root));
            if let Err(outcome) = outbox.put(item) {
                tracing::debug!(target: "clock", "the note of {} not put: {outcome:?}", timer.id);
            }
        }
    }));
    // Messages given up after their last try: a line to the person with the message itself.
    let telling = Arc::downgrade(&outbox);
    worker.set_gave_up(Arc::new(move |events| {
        if let Some(outbox) = telling.upgrade() {
            crate::talk::messages::given_up(&outbox, events);
        }
    }));
    Spine { inbox, worker, clock, outbox }
}

/// What a watch spent today against «Слежка» (router/budgets.rs): its own budget when it has one, else the general
/// one. The runs of DuoWave's own Thinking count, by the watch's key; an agent's watch runs on the agent, whose turns
/// count against «Агент».
pub fn watch_spend(router: &Arc<crate::router::Router>) -> WatchSpend {
    let router = Arc::downgrade(router);
    Arc::new(move |timer: &Timer| {
        let router = router.upgrade()?;
        let general = router.general().watch;
        let budget = match timer.budget_micro {
            Some(micro) => Budget { limit: micro as f64 / 1_000_000.0, ..general },
            None => general,
        };
        let since = crate::clock::day_start(now_ms(), crate::talk::chat::home_zone());
        let spent = router.spent_by_key(&crate::talk::background::timer_key(&timer.id), since);
        budget.step(&spent).map(|step| step.act)
    })
}

/// The outbox's ways to a person in this gateway.
/// A work's result is an event of its conversation (stage 3): when a work ends and its path told it («Готово», a
/// failure, «не доделано»), the inbox writes it down as done, under the work's conversation or the work itself.
pub fn record_results(events: &crate::core::events::EventBus, inbox: &Arc<Inbox>, talk: &Arc<TalkLayer>) {
    use crate::core::events::GatewayEvent;
    use crate::inbox::{keys, sources as from, EventKind, NewEvent, Put};
    let (inbox, talk) = (Arc::downgrade(inbox), Arc::downgrade(talk));
    events.on("inbox.results", move |event| {
        let GatewayEvent::WorkChanged { work, change, .. } = event.as_ref() else { return };
        if !matches!(change.as_str(), "done" | "ready" | "failed" | "unfinished" | "stopped" | "quiet") {
            return;
        }
        let (Some(inbox), Some(talk)) = (inbox.upgrade(), talk.upgrade()) else { return };
        let Some(work) = talk.works().get(work) else { return };
        let key = work.origin.thread.as_deref().map(keys::thread).unwrap_or_else(|| keys::work(&work.id));
        let root = work.origin.who.as_deref().map(|who| format!("person-{who}")).unwrap_or_else(|| "home".into());
        let line = work.result.as_ref().map(|result| result.line.clone()).unwrap_or_default();
        let body = serde_json::json!({ "work": work.id, "title": work.title, "state": change, "text": line });
        let record = NewEvent::message(&key, &from::work(&work.id), &root, "")
            .kind(EventKind::Result)
            .body(body)
            .idem(&format!("result:{}:{change}", work.id));
        if let Put::Dropped(why) = inbox.record(record, change) {
            tracing::debug!(target: "inbox", "the result of work {} not written: {why}", work.id);
        }
    });
}

/// How long a sleeping Турбо has to wake for a turn (docs/plans/always-on.md, section 12).
const WAKE_WAIT: Duration = Duration::from_secs(3 * 60);
/// A woken Турбо's systems are listed at the hub within a minute (helpers/remote_systems.rs): the turn waits for them.
const LISTED_WAIT: Duration = Duration::from_secs(90);
/// A Турбо that did not wake: its events wait this long before the next look.
const ASLEEP_WAIT_MS: u64 = 10 * 60_000;
/// Another turn wakes it already: this one looks again soon.
const WAKING_WAIT_MS: u64 = 60_000;

/// The computer of the home a turn's system lives on: the entry of `<system>@<entry>`, the system the events name
/// (an agent's, by its key, when the turn is an agent's).
pub fn entry_of(turn: &Turn) -> Option<String> {
    let family = turn.executor.split_once('-').map_or(turn.executor.as_str(), |(family, _)| family);
    let system = if family == crate::talk::agent_events::AGENT {
        crate::talk::agent_events::system_of(turn)?
    } else {
        turn.executor.clone()
    };
    system.split_once('@').map(|(_, entry)| entry.to_string()).filter(|entry| !entry.is_empty())
}

/// The Турбо a turn needs, woken when it sleeps (docs/plans/always-on.md, section 12): the computer of the work system
/// or the agent the events name. Only that one: a computer is never woken for a system it does not hold. Not awake
/// in 3 minutes, the events wait 10 minutes with no try counted, and the person reads once a day, in the chat with no
/// sound: «Компьютер спит. Сделаю, когда проснётся.»
pub struct TurboSleeper {
    house: Weak<crate::home::turbo_devices::HouseDevices>,
    talk: Weak<TalkLayer>,
    outbox: Weak<Outbox>,
}

impl TurboSleeper {
    pub fn new(
        house: &Arc<crate::home::turbo_devices::HouseDevices>,
        talk: &Arc<TalkLayer>,
        outbox: &Arc<Outbox>,
    ) -> Arc<TurboSleeper> {
        Arc::new(TurboSleeper {
            house: Arc::downgrade(house),
            talk: Arc::downgrade(talk),
            outbox: Arc::downgrade(outbox),
        })
    }

    /// The turn's system is listed at the hub: the woken Турбо's systems come within a minute.
    async fn listed(&self, turn: &Turn) {
        let family = turn.executor.split_once('-').map_or(turn.executor.as_str(), |(family, _)| family);
        let system = if family == crate::talk::agent_events::AGENT {
            crate::talk::agent_events::system_of(turn)
        } else {
            Some(turn.executor.clone())
        };
        let Some(system) = system else { return };
        let began = Instant::now();
        while began.elapsed() < LISTED_WAIT {
            let here = self.talk.upgrade().and_then(|talk| talk.systems());
            if here.is_none_or(|systems| systems.registry().get(&system).is_some()) {
                return;
            }
            tokio::time::sleep(BUSY_POLL).await;
        }
    }

    /// «Компьютер спит. Сделаю, когда проснётся.»: once a day in the turn's conversation, with no sound.
    fn tell(&self, turn: &Turn) {
        let Some(outbox) = self.outbox.upgrade() else { return };
        let day = now_ms() / (24 * 60 * 60_000);
        let text = crate::tr!(always_on::computer_is_asleep);
        let item = NewItem::new(&turn.key, sources::SYSTEM, Why::Asked, Urgency::Whenever, &text)
            .person(crate::talk::background::person_of(&turn.root))
            .idem(&format!("asleep:{}:{day}", turn.key));
        if let Err(outcome) = outbox.put(item) {
            tracing::debug!(target: "inbox", "the sleeping computer's line for {} not put: {outcome:?}", turn.key);
        }
    }
}

#[async_trait]
impl Sleeper for TurboSleeper {
    async fn wake_for(&self, turn: &Turn) -> Option<u64> {
        let entry = entry_of(turn)?;
        let house = self.house.upgrade()?;
        if !house.sleeps(&entry) {
            return None;
        }
        tracing::info!(target: "inbox", "the turn of {} needs {entry}, which sleeps: waking it", turn.key);
        match house.wake(&entry, WAKE_WAIT).await {
            Ok(true) => {
                self.listed(turn).await;
                None
            }
            Ok(false) => {
                tracing::info!(target: "inbox", "{entry} did not wake: the turn of {} waits", turn.key);
                self.tell(turn);
                Some(now_ms() + ASLEEP_WAIT_MS)
            }
            Err(why) => {
                // Another turn wakes it already: a look again soon.
                tracing::info!(target: "inbox", "{entry} not woken for {}: {why}", turn.key);
                Some(now_ms() + WAKING_WAIT_MS)
            }
        }
    }
}

/// The wake card (docs/plans/always-on.md, section 9): what a background wake reads before its task, the stable parts
/// first for the cache. The wishes of the person at the chain's root and the home's, the timer's last run, «Сейчас»,
/// what memory knows of the task: at most `CARD_TOKENS`, what matters least cut first. Then the thread's tail, cut on
/// its own. Our Thinking gets it in its prompt; an agent of its own, under its task's words.
pub struct HomeWakeCard {
    memory: Weak<crate::memory::MemoryService>,
    clock: Weak<Clock>,
    talk: Weak<TalkLayer>,
    chat: Weak<Chat>,
}

/// The card at most this long without the thread's tail, in tokens.
const CARD_TOKENS: usize = 2000;
/// The thread's tail at most this long, in tokens, and in lines.
const TAIL_TOKENS: usize = 1200;
const TAIL_LINES: usize = 12;
/// What memory knows of the task: the best records the viewer sees.
const RECALLED: usize = 5;

impl HomeWakeCard {
    pub fn new(
        memory: &Arc<crate::memory::MemoryService>,
        clock: &Arc<Clock>,
        talk: &Arc<TalkLayer>,
        chat: &Arc<Chat>,
    ) -> Arc<HomeWakeCard> {
        Arc::new(HomeWakeCard {
            memory: Arc::downgrade(memory),
            clock: Arc::downgrade(clock),
            talk: Arc::downgrade(talk),
            chat: Arc::downgrade(chat),
        })
    }

    /// The parts, in order: the stable ones first.
    fn parts(&self, turn: &Turn, principal: &Principal) -> Vec<String> {
        let mut parts = Vec::new();
        let memory = self.memory.upgrade();
        let viewer = memory.as_ref().map(|memory| memory.viewer_for(principal));
        if let (Some(memory), Some(viewer)) = (&memory, &viewer) {
            let wishes: Vec<String> = memory.wishes(viewer).into_iter().map(|view| view.fact.text).collect();
            if !wishes.is_empty() {
                parts.push(format!("The person's wishes, keep to them:\n{}", bullets(&wishes)));
            }
        }
        let timer = turn.events.iter().find_map(|event| event.source.strip_prefix("timer-"));
        let last = timer.and_then(|id| self.clock.upgrade()?.get(id)).and_then(|timer| timer.last);
        if let Some(last) = last.filter(|last| !last.trim().is_empty()) {
            parts.push(format!("Its last run: {}", crate::inbox::cut(&last, 400)));
        }
        if let Some(talk) = self.talk.upgrade() {
            let now = talk.now(COMPUTER, talk.lang(COMPUTER));
            if !now.trim().is_empty() {
                parts.push(now);
            }
        }
        if let (Some(memory), Some(viewer)) = (&memory, &viewer) {
            let found = memory.recall(&turn.merged(), viewer, RECALLED).unwrap_or_default();
            let found: Vec<String> = found
                .into_iter()
                .filter(|view| view.fact.kind != crate::memory::model::FactKind::Wish)
                .map(|view| view.fact.text)
                .collect();
            if !found.is_empty() {
                parts.push(format!("What memory knows of it:\n{}", bullets(&found)));
            }
        }
        parts
    }

    /// The conversation's last lines, when the turn is about a conversation: the newest kept.
    fn tail(&self, turn: &Turn) -> Option<String> {
        let chat = self.chat.upgrade()?;
        let thread = crate::inbox::keys::thread_of(&turn.key)?;
        let mut lines = chat.lines(&[thread.to_string()], None, TAIL_LINES).ok()?;
        lines.sort_by_key(|line| (line.at, line.id));
        let mut kept = Vec::new();
        let mut used = 0;
        for line in lines.iter().rev().filter(|line| !line.text.trim().is_empty()) {
            let text = format!("{}: {}", line.who.as_str(), crate::inbox::cut(line.text.trim(), 400));
            used += crate::talk::now::tokens(&text);
            if used > TAIL_TOKENS {
                break;
            }
            kept.push(text);
        }
        kept.reverse();
        (!kept.is_empty()).then(|| format!("The conversation's last lines:\n{}", kept.join("\n")))
    }
}

fn bullets(lines: &[String]) -> String {
    lines.iter().map(|line| format!("- {}", line.trim())).collect::<Vec<_>>().join("\n")
}

impl WakeCard for HomeWakeCard {
    fn card(&self, turn: &Turn, principal: &Principal) -> String {
        let mut card = String::new();
        for part in self.parts(turn, principal) {
            let room = CARD_TOKENS.saturating_sub(crate::talk::now::tokens(&card));
            if crate::talk::now::tokens(&part) + 1 > room {
                // A part that does not fit is cut to what is left, and nothing after it is read.
                let cut = crate::inbox::cut(&part, room.saturating_sub(1) * 3);
                if !cut.trim().is_empty() && room > 20 {
                    card.push_str(&cut);
                    card.push_str("\n\n");
                }
                break;
            }
            card.push_str(&part);
            card.push_str("\n\n");
        }
        if let Some(tail) = self.tail(turn) {
            card.push_str(&tail);
        }
        card.trim_end().to_string()
    }
}

pub struct HomeChannels {
    chat: Weak<Chat>,
    talk: Weak<TalkLayer>,
    skills: Weak<SkillsService>,
    phone: Arc<dyn OwnerNotice>,
    titles: std::sync::OnceLock<Titles>,
}

/// The name of what speaks for an item, as people see it.
pub type Titles = Arc<dyn Fn(&Item) -> Option<String> + Send + Sync>;

impl HomeChannels {
    pub fn new(
        chat: &Arc<Chat>,
        talk: &Arc<TalkLayer>,
        skills: &Arc<SkillsService>,
        phone: Arc<dyn OwnerNotice>,
    ) -> Arc<HomeChannels> {
        Arc::new(HomeChannels {
            chat: Arc::downgrade(chat),
            talk: Arc::downgrade(talk),
            skills: Arc::downgrade(skills),
            phone,
            titles: std::sync::OnceLock::new(),
        })
    }

    /// The names of what speaks: once the agents' connections are made.
    pub fn set_titles(&self, titles: Titles) {
        let _ = self.titles.set(titles);
    }

    /// Waits while someone is with the device or it rings: whether it is free now.
    async fn free(&self, device: &str) -> bool {
        let began = Instant::now();
        loop {
            let busy = self.talk.upgrade().is_some_and(|talk| talk.device_busy(device));
            if !busy {
                return true;
            }
            if began.elapsed() > BUSY_WAIT {
                return false;
            }
            tokio::time::sleep(BUSY_POLL).await;
        }
    }
}

#[async_trait]
impl Channels for HomeChannels {
    async fn aloud(&self, item: &Item) -> Option<String> {
        let skills = self.skills.upgrade()?;
        let device = item.device.clone().unwrap_or_else(|| "*".to_string());
        if !self.free(&device).await {
            tracing::info!(target: "outbox", "{}: {device} was busy for 10 minutes, the chat keeps it", item.id);
            return None;
        }
        if let Some(message) = crate::talk::messages::of_item(item) {
            return skills.calls.tell(message).await.then(|| "speaker:*".to_string());
        }
        // A work's «Готово»: its station says it and opens its question, as it always did (talk/ready.rs).
        if let Some(work) = item.card.as_ref().and_then(|card| card.get("work")).and_then(|work| work.as_str()) {
            let talk = self.talk.upgrade()?;
            // A question of a work that waited long enough (talk/aloud.rs).
            if let Some(ask) = item.card.as_ref().and_then(|card| card.get("ask")).and_then(|ask| ask.as_str()) {
                return talk.ask_on_speaker(work, ask, &device).await.then(|| format!("speaker:{device}"));
            }
            // Said when it was heard, not when it was asked for (docs/plans/voiced-results.md, rule 4): else the chat has it.
            return talk.said_on_station(work.to_string(), true).await.then(|| format!("speaker:{device}"));
        }
        let speaker = skills.speaker()?;
        speaker.say(device.clone(), item.text.clone(), None).await.then(|| format!("speaker:{device}"))
    }

    async fn chat(&self, item: &Item, quiet: bool) -> bool {
        self.chat.upgrade().is_some_and(|chat| chat.outbox_line(item, quiet))
    }

    async fn phone(&self, item: &Item) -> bool {
        if self.phone.ready().is_err() {
            return false;
        }
        self.phone.tell(item.text.clone()).await;
        true
    }

    fn reacted(&self, item: &Item, reaction: &str) {
        if let Some(chat) = self.chat.upgrade() {
            chat.outbox_reacted(&item.id, reaction);
        }
    }

    fn title_of(&self, item: &Item) -> Option<String> {
        if let Some(work) = item.source.strip_prefix("work-").and_then(|id| self.talk.upgrade()?.works().get(id)) {
            return Some(work.title);
        }
        self.titles.get().and_then(|titles| titles(item))
    }
}

/// The names of the agents and of the watches, for `HomeChannels::title_of`: an agent by its connection as people
/// know it («Агент» for DuoWave's own), a watch's news by the watch's title.
pub fn titles(agents: &Arc<crate::mcp::agent_link::AgentLinks>, clock: &Arc<Clock>) -> Titles {
    let (agents, clock) = (Arc::downgrade(agents), Arc::downgrade(clock));
    Arc::new(move |item: &Item| {
        if let Some(id) = sources::agent_of(&item.source) {
            return agents.upgrade()?.views().into_iter().find(|view| view.id == id).map(|view| view.title);
        }
        let timer = item.key.strip_prefix("bg:timer-")?;
        clock.upgrade()?.get(timer).map(|timer| timer.title).filter(|title| !title.trim().is_empty())
    })
}

/// The judge (D8, docs/plans/always-on.md, section 5): «Чутьё»'s kind `speak` on an item rules A let through. It reads
/// the item as data, the wishes of the person it goes to (theirs and the home's), what was said to them today, what
/// this source said before and what waits to go together. «Чутьё» writes its answer to its journal; the judge adds
/// what the outbox did with it and what the person did next. With no model «Чутьё» has no pick, and rules A decide.
pub struct SenseJudge {
    sense: Arc<Sense>,
    memory: Weak<crate::memory::MemoryService>,
    people: crate::talk::thinking::People,
}

impl SenseJudge {
    pub fn new(
        sense: Arc<Sense>,
        memory: &Arc<crate::memory::MemoryService>,
        people: crate::talk::thinking::People,
    ) -> Arc<SenseJudge> {
        Arc::new(SenseJudge { sense, memory: Arc::downgrade(memory), people })
    }

    /// The wishes of the person an item goes to: their own and the home's.
    fn wishes(&self, item: &Item) -> Vec<String> {
        let Some(memory) = self.memory.upgrade() else { return Vec::new() };
        let viewer = memory.viewer_for(&(self.people)(item.person.as_deref()));
        memory.wishes(&viewer).into_iter().map(|view| view.fact.text).take(20).collect()
    }
}

#[async_trait]
impl Judge for SenseJudge {
    async fn judge(&self, item: &Item, decided: Channel, context: &Context) -> Option<(Verdict, String)> {
        let question = judge::question(item, decided, context, &self.wishes(item));
        let answer = self.sense.ask_async(&question).await;
        judge::verdict_of(&answer, context, crate::talk::chat::home_zone(), context.now)
    }

    fn acted(&self, item: &Item, acted: &str) {
        if let Some(journal) = self.sense.journal() {
            journal.acted(SenseKind::Speak, &item.id, acted);
        }
    }

    fn outcome(&self, item: &Item, outcome: &str) {
        if let Some(journal) = self.sense.journal() {
            journal.outcome(SenseKind::Speak, &item.id, outcome);
        }
    }
}

/// The admins' notices (`crate::core::notices::AdminNotices`): the relay and the sign-in from outside
/// (docs/plans/self-host-stage3.md, 2.1 and 2.5) tell every active admin through the outbox, on the phone and in the
/// chat, never aloud: a speaker in a room full of guests does not read out who signed in from where. Never judged
/// either: the admin turned the panel from outside on, and this comes with it. Both held weakly, as the gateway's
/// parts hold each other here: the access service holds this, and a strong hold back would keep it alive.
pub struct AdminLines {
    outbox: Weak<Outbox>,
    access: Weak<crate::access::AccessService>,
}

impl AdminLines {
    pub fn new(outbox: &Arc<Outbox>, access: &Arc<crate::access::AccessService>) -> Arc<AdminLines> {
        Arc::new(AdminLines { outbox: Arc::downgrade(outbox), access: Arc::downgrade(access) })
    }
}

impl crate::core::notices::AdminNotices for AdminLines {
    fn tell_admins(&self, key: &str, idem: &str, text: &str) {
        let (Some(outbox), Some(access)) = (self.outbox.upgrade(), self.access.upgrade()) else { return };
        let Ok(people) = access.users.list() else { return };
        let admins = people.iter().filter(|person| {
            person.role == crate::core::identity::Role::Admin
                && person.status == crate::access::users_repository::UserStatus::Active
        });
        for admin in admins {
            let item = NewItem::new(key, sources::SYSTEM, Why::Asked, Urgency::Now, text)
                .channel(Channel::Phone)
                .person(Some(&admin.id))
                .idem(&format!("{key}:{idem}:{}", admin.id));
            let _ = outbox.put(item);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::inbox::{sources, Delivery, Event, EventKind, RowState};
    use crate::memory::model::{Origin as Said, Source};
    use crate::memory::{MemoryService, Remember};

    /// Stage 4 of docs/plans/always-on.md: a wish said by voice is in the next background turn's card, first, with
    /// what memory knows of the task; the card keeps to its tokens.
    #[tokio::test]
    async fn a_wish_said_by_voice_is_in_the_next_background_turns_card() {
        let config = crate::config::Config::for_tests(&crate::config::Env::default()).dialog;
        let db = Arc::new(Db::memory());
        let events = crate::core::events::EventBus::new();
        let settings = Arc::new(crate::settings::SettingsService::new(db.clone(), events.clone()));
        let personas = Arc::new(
            crate::dialog::PersonaService::new(&config, db.clone(), settings.clone(), events.clone()).unwrap(),
        );
        let memory = Arc::new(MemoryService::new(db.clone(), settings, events.clone(), personas));
        let talk = TalkLayer::new(Some(db.clone()), events.clone());
        let chat = Chat::new(db.clone(), events, talk.clone(), Some(memory.clone()));
        let clock =
            Clock::new(db.clone(), Inbox::new(db, false), Arc::new(crate::talk::chat::home_zone), Arc::new(|| true));
        let card = HomeWakeCard::new(&memory, &clock, &talk, &chat);
        let voice = Said::station_voice(Some("kitchen"), Some("alice"));
        let wish =
            Remember {
                fact: "Я хочу, чтобы ты писал только про важное".into(), wish: true, ..Remember::default()
            };
        memory.remember(wish, voice.clone(), Source::Voice, None).unwrap();
        let fact = Remember {
            fact: "Билеты в Казань берём только на утро".into(), ..Remember::default()
        };
        memory.remember(fact, voice, Source::Voice, None).unwrap();
        let event = Event {
            id: "e1".into(),
            key: "thread-t1".into(),
            source: sources::timer("t1"),
            kind: EventKind::Timer,
            executor: None,
            body: json!({"text": "Проверь билеты в Казань"}),
            root: "home".into(),
            hops: 0,
            idem: None,
            delivery: Delivery::AtLeastOnce,
            state: RowState::Taken,
            tries: 0,
            not_before: 0,
            reason: None,
            result: None,
            taken_at: None,
            done_at: None,
            created_at: 0,
            course: None,
        };
        let turn = Turn::of("thread-t1", vec![event]);
        let home =
            crate::core::identity::principal::household_principal(crate::core::identity::roles::Role::Member, None);
        let text = card.card(&turn, &home);
        assert!(text.starts_with("The person's wishes, keep to them:\n- "), "{text}");
        assert!(text.contains("только про важное") && text.contains("Билеты в Казань"), "{text}");
        assert!(crate::talk::now::tokens(&text) <= CARD_TOKENS, "{text}");
    }

    fn memory_of(db: &Arc<Db>) -> Arc<MemoryService> {
        let config = crate::config::Config::for_tests(&crate::config::Env::default()).dialog;
        let events = crate::core::events::EventBus::new();
        let settings = Arc::new(crate::settings::SettingsService::new(db.clone(), events.clone()));
        let personas = Arc::new(
            crate::dialog::PersonaService::new(&config, db.clone(), settings.clone(), events.clone()).unwrap(),
        );
        Arc::new(MemoryService::new(db.clone(), settings, events, personas))
    }

    /// Stage 8 of docs/plans/always-on.md: with the wish «по выходным не пиши про работу», a work's news on Saturday
    /// comes on Monday morning. The model here is a script that keeps to the wishes it is given: the test checks that
    /// the person's wish and the home's local day reach it as data, that the time it names in the home's zone is the
    /// time the item waits for, and that «Чутьё»'s journal is told what was done and what the person did next.
    #[tokio::test]
    async fn a_works_news_on_saturday_waits_for_monday_morning_by_the_wish() {
        use chrono::TimeZone;
        use duowave_brain::sense::{Answer, By, Journal, Missed, Mode, ModelStep, Question};

        struct Script;

        #[async_trait]
        impl ModelStep for Script {
            fn by(&self) -> By {
                By::Model
            }

            fn mode(&self, kind: SenseKind) -> Mode {
                if kind == SenseKind::Speak {
                    Mode::On
                } else {
                    Mode::Off
                }
            }

            async fn ask(&self, question: &Question) -> Result<Answer, Missed> {
                let data = &question.state.data;
                let wishes = data["wishes"].as_array().ok_or_else(Missed::not_asked)?;
                let weekend = wishes
                    .iter()
                    .filter_map(|wish| wish.as_str())
                    .any(|wish| wish.to_lowercase().contains("по выходным"));
                let saturday = data["now"].as_str().ok_or_else(Missed::not_asked)?.starts_with("Saturday 2026-12-05");
                let work = data["from"].as_str().ok_or_else(Missed::not_asked)?.starts_with("work-");
                let (pick, detail) = if weekend && saturday && work {
                    ("later", json!({"until": "2026-12-07 09:00", "why": "по выходным не про работу"}))
                } else {
                    ("say", json!({}))
                };
                Ok(Answer {
                    pick: Some(pick.into()),
                    p: vec![(pick.into(), 0.9)],
                    detail: Some(detail),
                    ..Answer::default()
                })
            }
        }

        let db = Arc::new(Db::memory());
        let memory = memory_of(&db);
        let wish = Remember {
            fact: "По выходным не пиши про работу".into(), wish: true, ..Remember::default()
        };
        memory.remember(wish, Said::station_voice(Some("kitchen"), Some("alice")), Source::Voice, None).unwrap();
        let journal = Arc::new(Journal::new(db.clone(), 50));
        let sense = Sense::new(Vec::new()).with_models(vec![Arc::new(Script)]).with_journal(journal.clone());
        let people: crate::talk::thinking::People = Arc::new(|_: Option<&str>| {
            crate::core::identity::principal::household_principal(crate::core::identity::roles::Role::Member, None)
        });
        let judge = SenseJudge::new(Arc::new(sense), &memory, people);
        let zone = crate::talk::chat::home_zone();
        let at =
            |day: u32, hour: u32| zone.with_ymd_and_hms(2026, 12, day, hour, 0, 0).unwrap().timestamp_millis() as u64;
        let news = |id: &str| Item {
            id: id.into(),
            key: "thread-t1".into(),
            source: "work-w1".into(),
            person: None,
            device: None,
            why: Why::News,
            urgency: Urgency::Now,
            text: "Работа «Отчёт по продажам» готова".into(),
            card: None,
            state: "sending".into(),
            chat: true,
            channel: None,
            reason: None,
            judge: None,
            deliver_at: None,
            sent_at: None,
            via: None,
            at_time: None,
            until: None,
            idem: None,
            fuse: None,
            reaction: None,
            merged_into: None,
            created_at: 0,
        };

        let saturday = Context {
            local: "Saturday 2026-12-05 11:00".into(),
            now: at(5, 11),
            morning: at(6, 8),
            ..Context::default()
        };
        let verdict = judge.judge(&news("o-1"), Channel::Aloud, &saturday).await;
        assert_eq!(verdict, Some((Verdict::Later { until: at(7, 9) }, "по выходным не про работу".to_string())));
        judge.acted(&news("o-1"), "held");
        judge.outcome(&news("o-1"), "should_have_said");
        let row = journal.rows(SenseKind::Speak, 1).remove(0);
        assert_eq!((row.about.as_deref(), row.pick.as_deref()), (Some("o-1"), Some("later")));
        assert_eq!((row.acted.as_deref(), row.outcome.as_deref()), (Some("held"), Some("should_have_said")));
        assert!(row.question["text"].as_str().unwrap().contains("Отчёт по продажам"), "{row:?}");

        let monday = Context {
            local: "Monday 2026-12-07 10:00".into(),
            now: at(7, 10),
            morning: at(8, 8),
            ..Context::default()
        };
        let verdict = judge.judge(&news("o-2"), Channel::Aloud, &monday).await;
        assert_eq!(verdict.map(|(verdict, _)| verdict), Some(Verdict::Say));
    }

    /// Section 12: the computer a turn needs is the entry of the system it names, an agent's by its key; a system of
    /// this gateway needs none.
    #[test]
    fn a_turn_needs_the_computer_its_system_lives_on() {
        let event = |key: &str, executor: Option<&str>| Event {
            id: "e1".into(),
            key: key.into(),
            source: sources::timer("t1"),
            kind: EventKind::Timer,
            executor: executor.map(str::to_string),
            body: json!({"text": "Проверь цену"}),
            root: "home".into(),
            hops: 0,
            idem: None,
            delivery: Delivery::AtLeastOnce,
            state: RowState::Taken,
            tries: 0,
            not_before: 0,
            reason: None,
            result: None,
            taken_at: None,
            done_at: None,
            created_at: 0,
            course: None,
        };
        let turn = |key: &str, named: Option<&str>, executor: &str| {
            let mut turn = Turn::of(key, vec![event(key, named)]);
            turn.executor = executor.to_string();
            turn
        };
        let agent = turn("agent-k1", Some("agent-k1@mac"), "agent-k1@mac");
        assert_eq!(entry_of(&agent).as_deref(), Some("mac"), "an agent on the Mac");
        assert_eq!(entry_of(&turn("thread-t1", Some("bb@mac"), "bb@mac")).as_deref(), Some("mac"), "a work system");
        assert_eq!(entry_of(&turn("agent-k1", None, "agent")), None, "an agent of this gateway");
        assert_eq!(entry_of(&turn("thread-t1", None, "thinking")), None, "our Thinking");
    }
}
