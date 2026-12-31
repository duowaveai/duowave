//! Thinking behind the door (docs/plans/thinking.md): `OurThinking`, our own implementation of the door's `Thinking`
//! (docs/plans/audio-thinking-contract.md). The audio side sends a phrase and news; Thinking answers with the door's
//! events and says its notices — whatever the device, which differs only in the phrase's data (`where`, `hands`,
//! `budget`). Nothing here is written for one device.
//!
//! A turn: the agent it is said to (§11), the fast route (fast.rs, §3), then the brain (turn.rs): the card (card.rs,
//! §4) and the rounds (rounds.rs, §8). Every part is a variant picked by the setting `thinking` (settings.rs): a change
//! later is a setting or a new variant, not a rebuild. Which Thinking stands behind the door is a setting too
//! (`implementation`): `switch.rs` picks ours or the talk layer's stand-in (`TalkThinking`) per phrase.
//!
//! - **`phrase`** opens a turn: `begun` comes first with the journal's request when the brain answers; then `say` for
//!   each phrase, `wait` while a tool works, `work` when the works layer touched one, `ask` for a question, and `end`.
//! - **`tell`**: `stop` cancels the turn; `delivered` marks a work's line said, or keeps it for the device's next turn;
//!   `no_answer` closes the question (the works layer reminds of it once, `on_silence`).
//! - **`notices`**: a work of the computer ready, or asking, while its last phrase was the computer's own ear's — a
//!   `notice`, with its question's `expects`; `withdraw` once it is decided, said or stopped elsewhere.

pub mod agent;
pub mod aim;
pub mod allow;
pub mod card;
pub mod catalog;
pub mod fast;
pub mod foreign;
pub mod hands;
pub mod line;
pub mod live;
pub mod more;
pub mod out;
pub mod panel;
pub mod receipts;
pub mod rounds;
pub mod routes;
pub mod sense;
pub mod settings;
pub mod shadow;
pub mod stats;
pub mod switch;
pub mod turn;
pub mod usual;
pub mod words;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures::channel::mpsc;
use futures::StreamExt;
use tokio_util::sync::CancellationToken;

use crate::core::events::GatewayEvent;
use crate::core::requests::RequestLines;
use crate::dialog::PersonaService;
use crate::door::{
    self, Delivery, Events, Expects, Hint, News, Notice, NoticeWhy, Notices, Outside, Phrase, Told, Unasked, Urgency,
};
use crate::settings::SettingsService;
use crate::talk::ready::DoorTold;
use crate::talk::thinking::{turn_of, People, SAID_ON, WITHDRAWN_ON};
use crate::talk::works::Work;
use crate::talk::{Parts, Why, COMPUTER};

pub use out::{Ended, Out};
pub use settings::{Settings, THINKING};
pub use switch::{Calls, OwnParts, Part, Planner, Switch};

/// A phrase this soon after a stop of the device's answer (`Told::Stop`: said over it, a new wake word, the key) is
/// the one that cut it (stage 5 of docs/plans/agent-first-decisions.md).
const CUT_FOR: Duration = Duration::from_secs(30);
/// A turn is remembered with its device and start this long: a stop told while its answer is still said finds it.
const TURN_KEPT: Duration = Duration::from_secs(15 * 60);

/// What Thinking works with: the talk's parts (the layer, the brain, the voice, the skills, MCP, the journal), the
/// characters, who speaks, and the setting `thinking`.
#[derive(Clone)]
pub struct Deps {
    pub parts: Parts,
    pub personas: Arc<PersonaService>,
    /// A person's id → who speaks.
    pub people: People,
    pub settings: Arc<SettingsService>,
    /// The home's devices and their hands, as the audio side tells them.
    pub devices: Option<Arc<dyn door::Devices>>,
    /// Where the turns' lines go: the journal (`requests.thinking`).
    pub lines: Option<Arc<dyn RequestLines>>,
    /// The apps' names for people, by their ids (the catalog's lines).
    pub titles: Option<catalog::AppTitles>,
    /// An installed character's title and persona text, by its id (the agent of a turn).
    pub characters: Option<agent::Characters>,
}

/// The last answered turn of a device, until what came next is known.
struct Last {
    request: String,
    line: line::Line,
    ended: Instant,
    text: String,
    asked: bool,
}

/// Our Thinking behind the door.
pub struct OurThinking {
    inner: Arc<Inner>,
}

struct Inner {
    deps: Deps,
    /// The turns going on: their stop, their device, and their answer as said so far.
    going: Mutex<HashMap<String, (CancellationToken, String, Out)>>,
    /// A device → the work whose line it did not say: said again after its next turn, once.
    unsaid: Mutex<HashMap<String, String>>,
    /// The works whose line was said once more: cut again, it is not said a third time (the owner's check 66 of
    /// 19.12: each «стоп» over it brought it back).
    reminded: Mutex<std::collections::HashSet<String>>,
    listeners: Mutex<Vec<mpsc::UnboundedSender<Outside>>>,
    following: OnceLock<()>,
    /// The turns stopped: how much of their answer was heard.
    cuts: Mutex<HashMap<String, Option<u64>>>,
    /// The turns of late, going or said: their device and when they began.
    turns: Mutex<HashMap<String, (String, Instant)>>,
    /// A device → when a person cut its answer (said over it, a new wake word, the key): its next phrase cut it.
    cut_on: Mutex<HashMap<String, Instant>>,
    /// The turns a person stopped before their first word, and when: a phrase said over one cut no answer of ours.
    silent: Mutex<HashMap<String, Instant>>,
    /// A device → its last turn whose line waits for what came next.
    last: Mutex<HashMap<String, Last>>,
    /// The hands' calls waiting for `hands_done`, and the risky ones waiting for their «да».
    calls: Arc<hands::Calls>,
    pending: Arc<hands::Pending>,
    /// The skills' own dialogs going on, by device, and their hooks for the end of the speech, by turn.
    dialogs: Arc<hands::Dialogs>,
    spoken: hands::Spoken,
    /// The models' expected round times from the lines, and when they were counted.
    expected: Mutex<Option<(Instant, rounds::Expected)>>,
    /// «Чутьё» with Thinking's words steps (sense.rs).
    sense: crate::sense::Sense,
    /// The agents that spoke last on each device: a reply in the window is theirs.
    talks: agent::Talks,
    /// A phrase came: the background turn of its conversation gives way (docs/plans/always-on.md, section 1).
    live: OnceLock<Live>,
    /// «Чутьё» beside the turn (docs/plans/agent-first.md, §3).
    beside: OnceLock<Beside>,
    /// The picture of the moment and «сам или агенту» as a reading planned at the door takes them (stage Б of
    /// docs/plans/sense-decision-models.md).
    at_door: OnceLock<AtDoor>,
}

/// What a phrase tells the background lane as it comes: its conversation's turn stops at its next step.
pub type Live = Arc<dyn Fn(&Phrase) + Send + Sync>;

/// «Чутьё» beside Thinking in the live lane (docs/plans/agent-first.md, §3): the phrase and who said it.
/// Some: «Чутьё» looks at the phrase, whose answer is given up once the token says so; None: it does not, and what it
/// decided on the phrase before is dropped.
pub type Beside = Arc<dyn Fn(&Phrase, &crate::core::identity::Principal, Option<CancellationToken>) + Send + Sync>;

/// A phrase at the door, for a reading planned there (stage Б1, Б2 of docs/plans/sense-decision-models.md): the
/// picture of the moment it is said in, and its question of «сам или агенту» when its turn will ask one (the first
/// flag), with whether it cut the answer before it (the second). None: nobody makes them here.
pub type AtDoor = Arc<
    dyn Fn(
            &Phrase,
            &crate::core::identity::Principal,
            bool,
            bool,
        ) -> Option<(crate::talk::reading::Picture, Option<crate::sense::Question>)>
        + Send
        + Sync,
>;

/// Why «Чутьё» does not look at a phrase beside the turn; None: it does. Not a window's — but in «Разговор», where the
/// person talks to us and a task said there goes to the agent as one said by the key (fix 2 of the recheck of 21.12)
/// —, not a tap's, not an answer to our own question, not without words.
fn not_beside(phrase: &Phrase, in_talk: bool) -> Option<&'static str> {
    match phrase.opened {
        door::Opened::Window if !in_talk => Some("a window's phrase"),
        // Somebody else in the room, or a TV: first whether it is said to us at all, which the window's reader reads.
        door::Opened::Window if phrase.who.voice == Some(door::Voice::Other) => Some("another's voice"),
        door::Opened::Tap => Some("a tap"),
        _ if phrase.context.answer_to.is_some() => Some("an answer to our question"),
        _ if phrase.text.trim().is_empty() => Some("no words"),
        _ => None,
    }
}

/// How often the expected round times are counted again from the lines.
const EXPECTED_EVERY: Duration = Duration::from_secs(600);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl OurThinking {
    pub fn new(deps: Deps) -> OurThinking {
        let sense = sense::sense(&deps.parts.skills);
        OurThinking {
            inner: Arc::new(Inner {
                deps,
                sense,
                talks: agent::Talks::default(),
                going: Mutex::new(HashMap::new()),
                unsaid: Mutex::new(HashMap::new()),
                reminded: Mutex::new(std::collections::HashSet::new()),
                listeners: Mutex::new(Vec::new()),
                following: OnceLock::new(),
                cuts: Mutex::new(HashMap::new()),
                turns: Mutex::new(HashMap::new()),
                cut_on: Mutex::new(HashMap::new()),
                silent: Mutex::new(HashMap::new()),
                last: Mutex::new(HashMap::new()),
                calls: Arc::new(hands::Calls::default()),
                pending: Arc::new(hands::Pending::default()),
                dialogs: Arc::new(hands::Dialogs::default()),
                spoken: hands::Spoken::default(),
                expected: Mutex::new(None),
                live: OnceLock::new(),
                beside: OnceLock::new(),
                at_door: OnceLock::new(),
            }),
        }
    }

    /// The live lane's right of way over the background one.
    pub fn set_live(&self, live: Live) {
        let _ = self.inner.live.set(live);
    }

    /// «Чутьё» beside each turn.
    pub fn set_beside(&self, beside: Beside) {
        let _ = self.inner.beside.set(beside);
    }

    /// Who makes the picture of the moment and «сам или агенту» for a reading planned at the door.
    pub fn set_at_door(&self, at_door: AtDoor) {
        let _ = self.inner.at_door.set(at_door);
    }

    /// One reading for a phrase at the door (stage Б2 of docs/plans/sense-decision-models.md): the questions its turn
    /// will ask «Чутьё» — `screen` as the switch asks it, «сам или агенту», the act on the works —, each made now by
    /// the part that asks it, with the picture of the moment, so that a decision model is asked them in one request.
    /// Nothing is asked here: the request goes when the first of them reaches the model (dialog/sense_models.rs).
    /// Nothing is taken either: the phrase's marks are only looked at, and its turn reads them as before.
    ///
    /// `ours`: the phrase goes to this Thinking. With no decision model chosen, or for a phrase that goes elsewhere,
    /// nothing is planned, and every question is asked as before stage Б.
    pub fn plan(&self, phrase: &Phrase, ours: bool, screen: Option<&crate::sense::Question>) {
        let inner = &self.inner;
        let parts = &inner.deps.parts;
        let device = phrase.place.device.as_str();
        let turn = turn_of(phrase);
        let lane = turn.origin.lane();
        let readings = parts.talk.readings();
        let decides = crate::dialog::sense_models::SenseModels::of(&inner.deps.settings).decider().is_some();
        if !ours || !decides || phrase.text.trim().is_empty() {
            readings.drop_of(lane);
            return;
        }
        let mark = inner.mark_of(phrase, false);
        let principal = (inner.deps.people)(phrase.who.person.as_deref());
        let asked = inner.beside.get().is_some() && inner.not_asked(phrase, &mark).is_none();
        let made = inner.at_door.get().and_then(|at_door| at_door(phrase, &principal, asked, mark.cut));
        let Some((picture, agent)) = made else {
            readings.drop_of(lane);
            return;
        };
        let mut questions: Vec<crate::sense::Question> = screen.cloned().into_iter().collect();
        questions.extend(agent);
        questions.extend(aim::planned(parts, phrase, &turn, mark.cut));
        let beside = crate::dialog::sense_decisions::Beside {
            place: picture.place.clone(),
            modes: picture.modes.clone(),
            context: Some(picture.context()),
            open: picture.open.clone(),
            // The window is open, or «Разговор» goes: the phrase may be said to somebody else.
            listening: matches!(phrase.opened, door::Opened::Window) || parts.talk.talks_on(device),
            groups: catalog::lines(&self.reached_from(device)),
        };
        match crate::dialog::sense_decisions::reading(&questions, &beside) {
            Some(asking) => {
                readings.plan(crate::talk::reading::Planned {
                    turn: phrase.turn.clone(),
                    lane: lane.to_string(),
                    text: phrase.text.trim().to_string(),
                    questions,
                    asking,
                });
            }
            // No question a decision model takes: nothing to read.
            None => readings.drop_of(lane),
        }
    }

    /// The setting `thinking` as it stands now.
    pub fn settings(&self) -> Settings {
        Settings::of(&self.inner.deps.settings)
    }

    /// The turns going on now.
    pub fn going(&self) -> usize {
        lock(&self.inner.going).len()
    }

    /// The groups of hands a device declares, as the audio side tells them (the computer's `timers`).
    pub fn hands_of(&self, device: &str) -> Vec<String> {
        let devices = self.inner.deps.devices.as_ref().map(|devices| devices.devices()).unwrap_or_default();
        crate::talk::recent::own_of(&devices, device)
    }

    /// The groups of hands a phrase said on a device reaches: the device's own, and what the home's other devices may be
    /// told from it (skills/media/players.rs).
    fn reached_from(&self, device: &str) -> Vec<String> {
        let devices = self.inner.deps.devices.as_ref().map(|devices| devices.devices()).unwrap_or_default();
        let mut groups = crate::talk::recent::own_of(&devices, device);
        let away = hands::away_of(&groups, &devices);
        groups.extend(away.into_iter().map(|group| group.as_str().to_string()));
        groups
    }

    /// The turns' lines the journal keeps, oldest first, as the query asks.
    pub fn lines(&self, query: &stats::Query) -> Vec<line::Line> {
        let Some(lines) = &self.inner.deps.lines else { return Vec::new() };
        lines
            .lines(query.from.unwrap_or(0), query.device.as_deref(), 20_000)
            .into_iter()
            .filter(|row| query.to.is_none_or(|to| row.at <= to))
            .filter_map(|row| serde_json::from_value::<line::Line>(row.line).ok())
            .filter(|line| stats::counts(line, query))
            .collect()
    }

    /// The numbers of the turns' lines, as the query asks.
    pub fn stats(&self, query: &stats::Query) -> stats::Stats {
        stats::of(&self.lines(query))
    }

    /// The card of a live session for a phrase (live.rs): the agent's prompt with the memory's block and the card's
    /// instructions, the card's tools, and how a call runs — the hands and works it sends gathered for the door.
    pub fn live_card(&self, phrase: &Phrase) -> live::LiveCard {
        let inner = &self.inner;
        let parts = &inner.deps.parts;
        let settings = Settings::of(&inner.deps.settings);
        let principal = (inner.deps.people)(phrase.who.person.as_deref());
        let agent = agent::pick(
            phrase,
            &settings,
            &inner.deps.settings,
            &inner.deps.personas,
            inner.deps.characters.as_ref(),
            &inner.talks,
        );
        let speaker = agent.id.clone().or_else(|| home_speaker(&inner.deps.personas));
        let turn = turn_of(phrase);
        let (sender, receiver) = mpsc::unbounded();
        let out = Out::new(sender, &phrase.turn, speaker.clone(), CancellationToken::new());
        let brain = crate::talk::Brain::of(parts);
        let trip = (parts.journal)(crate::core::requests::RequestStart {
            device: phrase.place.device.clone(),
            session: None,
            kind: crate::core::requests::RequestKind::Voice,
            text: Some(phrase.text.clone()),
            parent: None,
        });
        let (tool_events, _ignored) = tokio::sync::mpsc::unbounded_channel();
        let devices: Vec<door::Device> =
            inner.deps.devices.as_ref().map(|devices| devices.devices()).unwrap_or_default();
        let place = inner.place(phrase, &devices, &principal, &out);
        let usual = usual::Usual::of(&inner.deps.settings);
        let device = phrase.place.device.clone();
        let lang = crate::talk::thinking::language_of(phrase);
        let made = card::maker(settings::CardVariant::Card).make(card::Input {
            parts,
            principal: &principal,
            text: &turn.text,
            origin: turn.origin.clone().of(&principal),
            trip,
            events: tool_events,
            brain,
            hands: &phrase.hands,
            settings: &settings,
            device: &device,
            lang: &lang,
            usual: usual.top(&device, settings.card.caps.usual),
            used: usual.counts(&device),
            titles: inner.deps.titles.clone(),
            place,
            opened: None,
            delivery: settings::Delivery::Append,
            provider: None,
            devices: &devices,
        });
        let channel = match phrase.place.kind {
            door::Kind::Station | door::Kind::Box => crate::dialog::Channel::Station,
            _ => crate::dialog::Channel::Computer,
        };
        let context = crate::dialog::DialogContext {
            spoken: true,
            phrase: Some(turn.origin.clone()),
            channel,
            language: Some(lang.clone()),
            device: matches!(phrase.place.kind, door::Kind::Station | door::Kind::Box).then(|| device.clone()),
            persona: agent.prompt.clone(),
            viewer: agent.own().then(|| agent.id.clone()).flatten(),
            // The device's time zone (a station's last request), else the home's.
            timezone: crate::dialog::llm::limits::zone_at(
                self.inner.deps.parts.skills.device_context(&device).timezone,
            ),
            // What stands in front of the person, as turn.rs says it.
            desk: {
                let titles = self.inner.deps.titles.as_deref().map(|titles| titles as &dyn Fn(&str) -> Option<String>);
                self.inner.deps.parts.talk.in_front(&turn.origin, titles)
            },
            ..crate::dialog::DialogContext::default()
        };
        let key = agent::history_key(parts.talk.key_of(&turn, &principal), &agent, &settings);
        let (tools, run, card_words) = match made.toolbox {
            Some(toolbox) => (toolbox.tools.clone(), toolbox.run.clone(), toolbox.instructions.clone()),
            None => (
                Vec::new(),
                Arc::new(|call: crate::dialog::llm::ToolCall, _| {
                    Box::pin(async move {
                        Ok(crate::dialog::ToolOutcome::error(format!("error: {} is not available", call.name)))
                    })
                        as futures::future::BoxFuture<'static, anyhow::Result<crate::dialog::ToolOutcome>>
                }) as crate::dialog::ToolRun,
                None,
            ),
        };
        let (system, tail) = parts.dialog.instructions(&key, &context, &tools, card_words.as_deref());
        live::LiveCard::new(format!("{system}\n\n{tail}"), tools, run, speaker, receiver)
    }

    /// What a live model and a person said to each other, into the chat and the history of the place: the pipeline goes on
    /// with it.
    pub fn remember_live(&self, phrase: &Phrase, said: &str) {
        let inner = &self.inner;
        let settings = Settings::of(&inner.deps.settings);
        let principal = (inner.deps.people)(phrase.who.person.as_deref());
        let agent = agent::pick(
            phrase,
            &settings,
            &inner.deps.settings,
            &inner.deps.personas,
            inner.deps.characters.as_ref(),
            &inner.talks,
        );
        let turn = turn_of(phrase);
        let key = agent::history_key(inner.deps.parts.talk.key_of(&turn, &principal), &agent, &settings);
        crate::talk::keep_aside(&inner.deps.parts, &principal, &turn, key, said);
    }

    /// The models' expected round times, counted from the lines at most every ten minutes.
    fn expected(&self, settings: &Settings) -> rounds::Expected {
        if let Some((at, expected)) =
            lock(&self.inner.expected).as_ref().filter(|(at, _)| at.elapsed() < EXPECTED_EVERY)
        {
            let _ = at;
            return expected.clone();
        }
        let days = settings.rounds.journal.days.max(1) as u64;
        let since = crate::utils::time::now_ms().saturating_sub(days * 86_400_000);
        let lines = self.lines(&stats::Query { from: Some(since), ..stats::Query::default() });
        let expected = rounds::Expected::of(&lines, settings.rounds.journal.rounds);
        *lock(&self.inner.expected) = Some((Instant::now(), expected.clone()));
        expected
    }
}

/// The agent speaking: the home's character (`<package>:<character>` or a card's id), as the panel chose it.
fn home_speaker(personas: &PersonaService) -> Option<String> {
    personas.chosen().and_then(|persona| persona.preset_id)
}

/// The last phrase of a work was the computer's own ear's, and its person is not on their phone now: its line is the
/// computer's channel's to say.
fn by_the_ear(talk: &crate::talk::TalkLayer, work: &Work) -> bool {
    crate::talk::thinking::heard_by(talk, crate::talk::thinking::last_origin(work), COMPUTER)
}

/// A work's «Готово» as a notice: its line, and the question it asks with what the question expects.
fn notice_of(work: &Work, speaker: Option<String>) -> Option<Notice> {
    let line = work.result.as_ref().map(|result| result.line.clone()).filter(|line| !line.is_empty())?;
    let asks = work.question.as_ref().is_some_and(|question| question.kind.is_some());
    Some(Notice {
        notice: format!("work:{}", work.id),
        text: line,
        speaker,
        why: if asks { NoticeWhy::WorkQuestion } else { NoticeWhy::WorkReady },
        work: Some(work.id.clone()),
        question: asks.then(|| Why::Ready.as_str().to_string()),
        urgency: Urgency::Now,
        to: Some(Hint { device: Some(COMPUTER.to_string()), ..Hint::default() }),
        until: None,
        expects: expects_of_question(work.question.as_ref()),
        waited: false,
    })
}

/// What a work's question expects (§14): the layer's questions know their shape.
pub fn expects_of(kind: Option<crate::talk::asked::Kind>) -> Expects {
    use crate::talk::asked::Kind;
    let choice =
        |options: &[&str]| Expects::Choice { options: options.iter().map(|option| option.to_string()).collect() };
    match kind {
        // «На стол или примерить?»
        Some(Kind::Ready) => choice(&["desk", "try"]),
        // «Поправить … — или сделать новую?»
        Some(Kind::Similar) => choice(&["edit", "new"]),
        // «…подождать или остановить?»
        Some(Kind::Wait) => choice(&["wait", "stop"]),
        // «Добавить ещё $5 или остановить?»
        Some(Kind::Budget) => choice(&["more", "stop"]),
        // «Докупить токены, работать на своём ключе или подождать?»: the answers are its offers, and a stop.
        Some(Kind::Account) => choice(&["stop"]),
        Some(
            Kind::Unfinished
            | Kind::Apply
            | Kind::Delete
            | Kind::Copy
            | Kind::Remake
            | Kind::Run
            | Kind::More
            | Kind::Wake
            // «Claude Code спрашивает: …» and «План для «…»: … Делаю?» (docs/plans/work-systems.md, stages 3 and 6);
            // an agent's own question (the hand check of 11.12, finding 24): a choice's options are on the work.
            | Kind::Permission
            | Kind::Question
            | Kind::Plan
            // «… просит войти. Открыть вход?» (docs/plans/agent-sessions.md, stage 2).
            | Kind::Signin
            | Kind::Project
            // «Передать bb?» after a failed end, «Отдать работу в облако?» (docs/plans/course-and-lessons.md).
            | Kind::Hand
            | Kind::Cloud
            // «Могу поручить агенту…» (stage 5 of docs/plans/agent-first-decisions.md).
            | Kind::Offer
            // «Это к «…»?» (docs/plans/voices-apart.md).
            | Kind::Meant
            // «Codex выключен. … Сделать без него?» (talk/turned_off.rs).
            | Kind::Off,
        ) => Expects::YesNo,
        Some(Kind::Which | Kind::Talk | Kind::Extra) | None => Expects::Free,
    }
}

/// What a work's question expects, with what a limit's question offers beyond its first answers (stage 5 of
/// docs/plans/work-systems.md): «…подождать, остановить, перейти на «Экономно» или передать bb?» expects those too.
pub fn expects_of_question(question: Option<&crate::talk::works::Question>) -> Expects {
    match (expects_of(question.and_then(|question| question.kind)), question) {
        (Expects::Choice { mut options }, Some(question)) => {
            options.extend(question.offers.iter().map(|offer| offer.kind.clone()));
            Expects::Choice { options }
        }
        (expects, _) => expects,
    }
}

impl Inner {
    /// What the phrase is to what was said before it, as it comes (`asked::Mark`): whether it cut the answer before it,
    /// whether it is only a yes or a no, and whether anything waited for an answer — before any step takes a question.
    fn mark(&self, phrase: &Phrase) -> crate::talk::asked::Mark {
        let mark = self.mark_of(phrase, true);
        self.deps.parts.talk.asked.mark(&phrase.place.device, mark.clone());
        mark
    }

    /// The same, read. `take`: the phrase itself came, and what it reads of the stops before it is taken with it;
    /// false — only looked at, for a reading planned at the door before the phrase comes (`OurThinking::plan`).
    fn mark_of(&self, phrase: &Phrase, take: bool) -> crate::talk::asked::Mark {
        let device = &phrase.place.device;
        let cut_at = {
            let mut cut_on = lock(&self.cut_on);
            if take {
                cut_on.remove(device)
            } else {
                cut_on.get(device).copied()
            }
        };
        let cut_before = cut_at.is_some_and(|at| at.elapsed() < CUT_FOR);
        // Said over a turn stopped before its first word (the ear's join, Б1; a second look): nothing of ours was cut.
        let silent = phrase.context.over.as_ref().is_some_and(|over| {
            let mut silent = lock(&self.silent);
            if take {
                silent.remove(over).is_some()
            } else {
                silent.contains_key(over)
            }
        });
        let cut = (phrase.context.over.is_some() && !silent) || cut_before;
        let bare = words::of_phrase(phrase.lang.as_deref(), &phrase.text).bare(&phrase.text);
        let parts = &self.deps.parts;
        let waited =
            parts.talk.asked.waits(device) || self.pending.waiting(device) || self.dialogs.of(device).is_some();
        crate::talk::asked::Mark {
            text: phrase.text.trim().to_string(),
            cut,
            yes: bare == Some(words::Reply::Yes),
            no: bare == Some(words::Reply::No),
            waited,
        }
    }

    /// Why «Чутьё» is not asked «сам или агенту» beside the phrase's turn; None: it is. `mark`: what the phrase is
    /// to what was said before it.
    fn not_asked(&self, phrase: &Phrase, mark: &crate::talk::asked::Mark) -> Option<&'static str> {
        let parts = &self.deps.parts;
        let cut_reply =
            (mark.cut && (mark.yes || mark.no) && !mark.waited).then_some("a bare reply over the cut answer");
        // The reflexes first (М1): an act the words read on the device's works, «какую?» of several, or a phrase let
        // go is decided by them alone, and «сам или агенту» is not asked of it (fixes 14 and 15).
        let reflex =
            || aim::reflex(parts, phrase, &turn_of(phrase), Some(mark.cut)).map(|_| "a reflex act on the works");
        // A yes or a no to the face's open offer answers it: the offer's own act runs, or it is let go (fix 3).
        let offer = || {
            ((mark.yes || mark.no) && parts.talk.asked.offer_open(&phrase.place.device).is_some())
                .then_some("the answer to an offer")
        };
        // A yes or a no to an app's question is the app's.
        let asked = || {
            ((mark.yes || mark.no) && self.dialogs.asked(&phrase.place.device).is_some())
                .then_some("the answer to an app's question")
        };
        // An answer to a dangerous question begins no work.
        let allows = || allow::takes(parts, &turn_of(phrase)).then_some("the answer to a dangerous question");
        let in_talk = parts.talk.talks_on(&phrase.place.device);
        not_beside(phrase, in_talk).or(cut_reply).or_else(offer).or_else(asked).or_else(allows).or_else(reflex)
    }

    /// The answer of `turn` was stopped. Its first stop tells whether a person cut it (`by_person`: said over it, a
    /// new wake word, the key): then what was asked or offered on its device before it began is closed, and the
    /// device's next phrase is the one that cut it. A later stop of the same turn cuts nothing — the switch's «one turn
    /// per device» tells one at the next phrase for a turn whose end it did not see. A turn stopped before it said a
    /// word (`spoke` false) cut no answer: what was asked stays open, and a phrase said over it is no reply over a cut
    /// answer — the ear reads the turn's phrase again with the new words (Б1).
    fn stopped(&self, turn: &str, by_person: bool, spoke: bool) {
        let known = lock(&self.turns).remove(turn);
        let Some((device, began)) = known.filter(|_| by_person) else { return };
        if !spoke {
            let mut silent = lock(&self.silent);
            silent.retain(|_, at| at.elapsed() < CUT_FOR);
            silent.insert(turn.to_string(), Instant::now());
            return;
        }
        self.deps.parts.talk.asked.close_before(&device, began);
        lock(&self.cut_on).insert(device, Instant::now());
    }

    fn send(&self, outside: Outside) {
        lock(&self.listeners).retain(|listener| listener.unbounded_send(outside.clone()).is_ok());
    }

    /// The works' changes become notices, once, for every listener.
    fn follow(self: &Arc<Self>) {
        if self.following.set(()).is_err() {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        // The works' news where the person listens on the computer (docs/plans/continuous-talk-b9.md, step 5), when
        // its ear heard the work's last phrase, as its «Готово».
        let me = Arc::downgrade(self);
        let mut news = self.deps.parts.talk.news_listen();
        handle.spawn(async move {
            use crate::talk::news::{line_notice, notice_id, notice_of, NewsOut};
            loop {
                let out = match news.recv().await {
                    Ok(out) => out,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                };
                let Some(inner) = me.upgrade() else { return };
                match out {
                    // Said by the computer's own ear when the phrase it answers was (fix 18: a receipt answers the
                    // words placed, not the work's last phrase).
                    NewsOut::Say { device, work, text, to } if device == COMPUTER => {
                        if inner.deps.parts.talk.works.get(&work).is_none() {
                            continue;
                        }
                        if crate::talk::thinking::heard_by(&inner.deps.parts.talk, &to, COMPUTER) {
                            let notice = notice_of(&device, &work, &text, home_speaker(&inner.deps.personas));
                            inner.send(Outside::new(Unasked::Notice(notice)));
                        }
                    }
                    NewsOut::Withdraw { device } if device == COMPUTER => {
                        inner.send(Outside::new(Unasked::Withdraw { notice: notice_id(&device) }));
                    }
                    NewsOut::Line { id, text, to }
                        if crate::talk::thinking::heard_by(&inner.deps.parts.talk, &to, COMPUTER) =>
                    {
                        let notice = line_notice(&id, COMPUTER, &text, home_speaker(&inner.deps.personas));
                        inner.send(Outside::new(Unasked::Notice(notice)));
                    }
                    _ => {}
                }
            }
        });
        let me = Arc::downgrade(self);
        let mut changes = self.deps.parts.talk.events.subscribe();
        handle.spawn(async move {
            loop {
                let event = match changes.recv().await {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                };
                let Some(inner) = me.upgrade() else { return };
                let GatewayEvent::WorkChanged { work, device, change } = event.as_ref() else { continue };
                // Begun on the computer, or last spoken to there.
                let talk = &inner.deps.parts.talk;
                let last = || talk.works.get(work).map(|work| crate::talk::thinking::last_device(&work).to_string());
                if device != COMPUTER && last().as_deref() != Some(COMPUTER) {
                    continue;
                }
                if crate::talk::thinking::QUESTION_GONE_ON.contains(&change.as_str()) {
                    inner.send(Outside::new(Unasked::Withdraw { notice: format!("ask:{work}") }));
                }
                // A question nobody answered in its program (docs/plans/agent-sessions.md): said now.
                if change == crate::talk::aloud::ALOUD {
                    if let Some(notice) = inner.waited_question(work) {
                        inner.send(Outside::new(Unasked::Notice(notice)));
                    }
                    continue;
                }
                // A work's question, while a talk stands on the computer (docs/plans/continuous-talk-b.md, Б3).
                if change == "asks" {
                    if let Some(notice) = inner.question_of(work) {
                        inner.send(Outside::new(Unasked::Notice(notice)));
                    }
                    continue;
                }
                if WITHDRAWN_ON.contains(&change.as_str()) {
                    inner.send(Outside::new(Unasked::Withdraw { notice: format!("work:{work}") }));
                    continue;
                }
                if !SAID_ON.contains(&change.as_str()) {
                    continue;
                }
                let Some(found) = talk.works.get(work) else { continue };
                if found.said_at.is_some() || !by_the_ear(talk, &found) {
                    continue;
                }
                if let Some(notice) = notice_of(&found, home_speaker(&inner.deps.personas)) {
                    // Through the outbox: its rules decide whether the window says it (always-on.md, section 5); kept on
                    // the work with its age, the station's (layer 5 of docs/plans/continuous-talk-b9-fixes.md).
                    if let Some(notice) = talk.door_line(&found, COMPUTER, notice) {
                        inner.send(Outside::new(Unasked::Notice(notice)));
                    }
                }
            }
        });
    }

    /// The question of a work that nobody answered in its program in time, as a notice for this computer.
    fn waited_question(&self, id: &str) -> Option<Notice> {
        let work = self.deps.parts.talk.works.get(id)?;
        let expects = expects_of_question(work.question.as_ref());
        crate::talk::thinking::question_notice(&work, COMPUTER, home_speaker(&self.deps.personas), expects)
    }

    /// A work's question as a notice, when its last phrase was the computer's ear's and a talk stands there (Б3). The
    /// person talks with it now: neither the outbox's quiet nor the night holds it back.
    /// ScreenWave's question is said with no talk too: its work stands still on the screen before the person until it is
    /// answered (finding 35 of docs/plans/continuous-talk-b9-fixes.md).
    fn question_of(&self, id: &str) -> Option<Notice> {
        let talk = &self.deps.parts.talk;
        let work = talk.works.get(id)?;
        if !by_the_ear(talk, &work) || !(talk.talks_on(COMPUTER) || work.kind == crate::talk::works::TOUCH) {
            return None;
        }
        let expects = expects_of_question(work.question.as_ref());
        crate::talk::thinking::question_notice(&work, COMPUTER, home_speaker(&self.deps.personas), expects)
    }

    /// A turn on a device ended: the line it did not say comes once more — not after a phrase that closes, such as
    /// «стоп» said over it: the person stopped that line.
    fn turn_ended(&self, device: &str, said: &str) {
        let pending = lock(&self.unsaid).remove(device);
        let Some(id) = pending else { return };
        if self.deps.parts.talk.sense().window(said, None) == crate::sense::Window::Close {
            return;
        }
        let talk = &self.deps.parts.talk;
        let Some(work) = talk.works.get(&id).filter(|work| work.said_at.is_none()) else { return };
        if talk.holds_back(&work, device) {
            return;
        }
        let Some(notice) = notice_of(&work, home_speaker(&self.deps.personas)) else { return };
        // Said once more while it is not too old (layer 5): counted from when it was first meant.
        let Some(notice) = talk.door_line(&work, device, notice) else { return };
        lock(&self.reminded).insert(id);
        self.send(Outside::new(Unasked::Notice(notice)));
    }

    /// One turn, from the phrase to `end`.
    #[allow(clippy::too_many_arguments)]
    async fn run(
        self: Arc<Self>,
        phrase: Phrase,
        settings: Settings,
        out: Out,
        cancel: CancellationToken,
        record: line::Record,
        agent: agent::Agent,
    ) -> Ended {
        let parts = &self.deps.parts;
        let principal = (self.deps.people)(phrase.who.person.as_deref());
        let turn = turn_of(&phrase);
        // «Разговор» asked for in a turn that never ended is not this one's.
        parts.talk.take_talk(&turn.origin.device);
        // The talk's words on this device follow the phrase (its language is in the turn's origin).
        if let Some(language) = &turn.origin.language {
            parts.talk.turn_in(&turn.origin, language);
        }
        // A work this phrase hands over keeps it as said (`Work.said`).
        parts.talk.works().phrase_said(&turn.origin, &turn.text);
        // Heard by ear, it is a recognition's result and may hold misheard words: the pictures say so (V2).
        parts.talk.works().heard_by(&turn.origin.device, &turn.text, crate::talk::ear_of(&turn));
        // Stage 5 of docs/plans/agent-first-decisions.md: a bare yes or no answers the face's offer — or comes too late
        // for it —, and a bare one that cut the answer, with nothing waiting, answers nothing: no word, no work.
        let mark = parts.talk.asked.mark_of(&turn.origin.device, &turn.text);
        let origin = turn.origin.clone().of(&principal);
        // Another's voice (docs/plans/voices-apart.md) answers nothing by a bare «да» or «нет»: what was asked or
        // offered here waits on for the person, and the words go the window's way, read for whether they are said to us.
        let another = phrase.who.voice == Some(door::Voice::Other);
        if !another && (mark.yes || mark.no) {
            parts.talk.offer_replied(&origin, &turn.text, mark.yes);
        }
        if mark.cut && (mark.yes || mark.no) && !mark.waited {
            tracing::info!(target: "thinking", "«{}» cut the answer on {} and answers nothing", turn.text, turn.origin.device);
            parts.talk.picked(&origin, &turn.text, crate::talk::address::Pick::nowhere("rules", "cut"));
            record.with(|line| line.fast = Some("cut".into()));
            out.end_said(door::Outcome::Dropped, None, String::new(), None);
            return Ended { outcome: door::Outcome::Dropped, said: String::new(), work: None, error: None };
        }
        let devices: Vec<door::Device> =
            self.deps.devices.as_ref().map(|devices| devices.devices()).unwrap_or_default();
        let mut ctx = fast::Ctx {
            parts,
            principal: &principal,
            turn: &turn,
            phrase: &phrase,
            normalized: crate::skills::text::normalize(&turn.text),
            devices: Some(&devices),
            pending: &self.pending,
            skill_dialog: self.dialogs.of(&phrase.place.device),
            sense: &|kind, text, data| self.ask(&record, kind, text, phrase.lang.as_deref(), data),
        };
        // Stage 6 of docs/plans/agent-first-decisions.md: «стоп», «хватит» while a timer the gateway keeps rings here
        // (the computer's) stop it, by the words a station's ringing timer takes, whatever steps the device runs.
        if let Some(quick) = hands::ringing_stop(&ctx) {
            tracing::info!(target: "thinking", "«{}» stops the timer ringing on {}", turn.text, phrase.place.device);
            record.with(|line| line.fast = Some("ringing".into()));
            let leaves = hands::Leaves { dialogs: &self.dialogs, spoken: &self.spoken };
            return hands::skill_turn(parts, &principal, &devices, &phrase, &turn, &out, &cancel, quick, leaves).await;
        }
        // An app asked here by its tool («Отправить Анне: …?», `ToolOutcome::asks`): a yes or a no is its answer on any
        // device, the computer and a phone too. Any other phrase lets the question go and is a phrase of its own.
        let asked = self.dialogs.asked(&phrase.place.device);
        if another && asked.is_some() {
            ctx.skill_dialog = None;
        }
        if let Some(yes) = asked.filter(|_| !another) {
            let answer = hands::reply_to_app(&ctx, &yes).and_then(|reply| hands::answer_to_app(&ctx, reply));
            self.dialogs.follow(&phrase.place.device, "", 0);
            if let Some(quick) = answer {
                tracing::info!(target: "thinking", "the answer to an app's question on {}", phrase.place.device);
                record.with(|line| line.fast = Some("asked".into()));
                fast::let_go_of_the_brain_s_question(parts, &turn.origin.device);
                let leaves = hands::Leaves { dialogs: &self.dialogs, spoken: &self.spoken };
                return hands::skill_turn(parts, &principal, &devices, &phrase, &turn, &out, &cancel, quick, leaves)
                    .await;
            }
            ctx.skill_dialog = None;
            out.send(door::What::Follow { capability: String::new(), ttl_ms: 0 });
        }
        if let Some((on, line)) = fast::talk_asked(&ctx) {
            let does = if on { "begins" } else { "ends" };
            tracing::info!(target: "thinking", "«{}» {does} «Разговор» on {}", turn.text, phrase.place.device);
            record.with(|line| line.fast = Some("talk".into()));
            out.say(&line);
            out.end(door::Outcome::Answered, None, None);
            return Ended { outcome: door::Outcome::Answered, said: line, work: None, error: None };
        }
        // A yes to the face's open offer runs it (fix 3 of the recheck of 21.12): the offer's act, in code.
        let key = agent::history_key(parts.talk.key_of(&turn, &principal), &agent, &settings);
        if !another {
            if let Some(ended) = aim::offer(&ctx, &out, &record, &key).await {
                return ended;
            }
        }
        // The answer to a dangerous question (docs/plans/dangerous-yes.md), before anyone else reads the phrase.
        if let Some(ended) = allow::turn(&ctx, &out, &record, &cancel).await {
            return ended;
        }
        // «Чутьё»'s `aim` (docs/plans/continuous-talk-b.md, Б4): works act here and no boundary took the phrase.
        if let Some(ended) = aim::turn(&ctx, &out, &record, &cancel).await {
            return ended;
        }
        if !settings.fast.runs("answer", phrase.place.kind) {
            fast::let_go_of_the_brain_s_question(parts, &turn.origin.device);
        }
        let mut window = false;
        for step in fast::steps(&settings, phrase.place.kind) {
            let Some(taken) = step.take(&ctx) else { continue };
            tracing::debug!(target: "thinking", "{} took «{}»", step.name(), phrase.turn);
            record.with(|line| line.fast = Some(step.name().to_string()));
            return match taken {
                // The window's reader runs in the brain's turn, before its request.
                fast::Taken::Window => {
                    window = true;
                    break;
                }
                fast::Taken::Talk(talk) => out::forward(parts, &phrase.place.device, talk, &out, &cancel).await,
                fast::Taken::Handoff(handed) => {
                    out.send(door::What::Handoff { capability: handed.capability, text: handed.text });
                    out.end(door::Outcome::HandedOff, None, None);
                    Ended { outcome: door::Outcome::HandedOff, said: String::new(), work: None, error: None }
                }
                fast::Taken::Skill(quick) => {
                    let leaves = hands::Leaves { dialogs: &self.dialogs, spoken: &self.spoken };
                    hands::skill_turn(parts, &principal, &devices, &phrase, &turn, &out, &cancel, quick, leaves).await
                }
                fast::Taken::Confirmed(pending) => {
                    self.confirmed(&phrase, &turn, &principal, &out, &cancel, pending).await
                }
                fast::Taken::Say(text) => {
                    out.say(&text);
                    out.end(door::Outcome::Answered, None, None);
                    Ended { outcome: door::Outcome::Answered, said: text, work: None, error: None }
                }
            };
        }
        turn::answer(turn::Brainwork {
            parts,
            principal: &principal,
            phrase: &phrase,
            turn: &turn,
            settings: &settings,
            out: &out,
            cancel: &cancel,
            record: &record,
            titles: self.deps.titles.clone(),
            usual: usual::Usual::of(&self.deps.settings),
            expected: OurThinking { inner: self.clone() }.expected(&settings),
            agent: &agent,
            window,
            dialogs: &self.dialogs,
            devices: &devices,
            place: self.place(&phrase, &devices, &principal, &out),
        })
        .await
    }

    /// The hands of a phrase's place: the device's own, and what it may tell the home's other devices. None: neither.
    fn place(
        &self,
        phrase: &Phrase,
        devices: &[door::Device],
        principal: &crate::core::identity::Principal,
        out: &Out,
    ) -> Option<Arc<hands::Place>> {
        let hands = hands::of_place(phrase, devices, principal);
        if phrase.hands.is_empty() && hands.is_empty() {
            return None;
        }
        Some(Arc::new(hands::Place {
            parts: self.deps.parts.clone(),
            principal: principal.clone(),
            hands,
            devices: devices.to_vec(),
            phrase: phrase.clone(),
            out: out.clone(),
            calls: self.calls.clone(),
            pending: self.pending.clone(),
            answer_ms: hands::ANSWER_MS,
            dialogs: self.dialogs.clone(),
        }))
    }

    /// A risky hand the person said «да» to: a group's through our skill, a named one through the door, and its words.
    async fn confirmed(
        &self,
        phrase: &Phrase,
        turn: &crate::talk::Turn,
        principal: &crate::core::identity::Principal,
        out: &Out,
        cancel: &CancellationToken,
        pending: hands::PendingHand,
    ) -> Ended {
        let parts = &self.deps.parts;
        let words = words::of_phrase(phrase.lang.as_deref(), &phrase.text);
        if let Ok(intent) = serde_json::from_value::<crate::skills::capabilities::Intent>(pending.args.clone()) {
            if let crate::skills::router::Resolution::Own(skill) =
                parts.skills.router.resolve(&intent, false, Some(principal))
            {
                let quick = hands::Quick { skill, intent, device: pending.device };
                let leaves = hands::Leaves { dialogs: &self.dialogs, spoken: &self.spoken };
                return hands::skill_turn(parts, principal, &[], phrase, turn, out, cancel, quick, leaves).await;
            }
        }
        let done = hands::send(out, &self.calls, &pending.device, &pending.hand, pending.args, hands::ANSWER_MS).await;
        let said = if done.ok { words.hands.done.clone() } else { words.hands.no_answer.clone() };
        out.say(&said);
        let outcome = if done.ok { door::Outcome::Answered } else { door::Outcome::Failed };
        out.end(outcome, (!done.ok).then_some(door::Failure::Error), done.error.clone());
        Ended { outcome, said, work: None, error: done.error }
    }

    /// A question of Thinking's kinds to «Чутьё», its answer kept in the turn's line.
    fn ask(
        &self,
        record: &line::Record,
        kind: crate::sense::Kind,
        text: &str,
        lang: Option<&str>,
        data: serde_json::Value,
    ) -> crate::sense::Answer {
        let answer = self.sense.ask(&sense::question(kind, text, lang, data));
        record.with(|line| line.sense.push(sense::sensed(kind, &answer)));
        answer
    }

    fn write(&self, request: &str, line: &line::Line) {
        if let (Some(lines), Ok(json)) = (&self.deps.lines, serde_json::to_value(line)) {
            lines.line(request, &json);
        }
    }

    /// A new phrase on a device: the line of the turn before it learns what came next.
    fn next_came(&self, phrase: &Phrase, settings: &Settings) {
        let earlier = lock(&self.last).remove(&phrase.place.device);
        let Some(mut earlier) = earlier else { return };
        let after_ms = earlier.ended.elapsed().as_millis() as u64;
        if after_ms > settings.line.next.watch_ms {
            earlier.line.next = Some(line::Next { after_ms, what: "quiet".into(), heard_chars: None });
        } else {
            let words = words::of_phrase(phrase.lang.as_deref(), &phrase.text);
            earlier.line.next = Some(line::next_of(
                after_ms,
                phrase,
                &earlier.text,
                earlier.asked,
                settings.line.next.repeated_ms,
                words,
            ));
        }
        self.write(&earlier.request, &earlier.line);
    }

    /// A turn ended: its line is written, and kept until what comes next is known (or a quiet minute).
    fn line_ended(self: &Arc<Self>, phrase: &Phrase, out: &Out, ended: &Ended, record: &line::Record, watch_ms: u64) {
        let Some(request) = out.request() else { return };
        // The words the turn put into works carry its request (docs/plans/continuous-talk-b9.md, step 5): the chat
        // marks their line by what became of them.
        let since = crate::utils::time::now_ms().saturating_sub(out.elapsed_ms());
        self.deps.parts.talk.notes_said_in(&phrase.place.device, since, &request);
        let cut = lock(&self.cuts).remove(&phrase.turn);
        // What the reading at the door said beside the questions somebody asked (stage Б5 of
        // docs/plans/sense-decision-models.md): written with the turn, acted on by nobody yet.
        let read = self.deps.parts.talk.readings().of_turn(&phrase.turn).and_then(|reading| {
            let read = reading.done()?;
            Some((read.model.clone()?, read.extra(), read.ms)).filter(|(_, extra, _)| !extra.is_empty())
        });
        record.with(|line| {
            if let Some((model, extra, ms)) = &read {
                let entry = shadow::reading(model, extra, *ms, line);
                line.shadow.push(entry);
            }
            line.first_word_ms = out.first_word_ms();
            line.waits = out
                .waits()
                .into_iter()
                .map(|(why, expect_ms, at_ms)| line::Wait { why: line::name_of(&why), expect_ms, at_ms })
                .collect();
            line.end = line::name_of(&ended.outcome);
            line.ms = out.elapsed_ms();
            if let Some(heard) = cut {
                line.next = Some(line::Next { after_ms: 0, what: "cut".into(), heard_chars: heard });
            }
        });
        let line = record.line();
        self.write(&request, &line);
        if line.next.is_some() {
            return;
        }
        let asked = ended.outcome == door::Outcome::Asked;
        let device = phrase.place.device.clone();
        lock(&self.last).insert(
            device.clone(),
            Last { request: request.clone(), line, ended: Instant::now(), text: phrase.text.clone(), asked },
        );
        // Nothing for a minute: quiet.
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(watch_ms)).await;
            let Some(inner) = me.upgrade() else { return };
            let waiting = {
                let mut last = lock(&inner.last);
                match last.get(&device) {
                    Some(earlier) if earlier.request == request => last.remove(&device),
                    _ => None,
                }
            };
            if let Some(mut earlier) = waiting {
                let after_ms = earlier.ended.elapsed().as_millis() as u64;
                earlier.line.next = Some(line::Next { after_ms, what: "quiet".into(), heard_chars: None });
                inner.write(&earlier.request, &earlier.line);
            }
        });
    }
}

/// The line a turn starts with: the settings and variants it runs with, the place, the agent, the budget.
fn line_of(phrase: &Phrase, settings: &Settings, speaker: Option<&str>) -> line::Line {
    let place = settings::Where::of(phrase.place.kind, phrase.budget.voice);
    line::Line {
        v: line::V,
        settings: settings.mark(),
        variants: line::Variants {
            thinking: "ours".into(),
            card: line::name_of(&settings.card_variant(place)),
            rounds: line::name_of(&settings.rounds_policy(place)),
            delivery: line::name_of(&settings.delivery(place)),
        },
        kind: settings::kind_name(phrase.place.kind).into(),
        voice: phrase.budget.voice,
        agent: line::Agent {
            to: phrase.to.agent.clone(),
            by: line::name_of(&phrase.to.by),
            speaker: speaker.map(str::to_string),
        },
        budget_ms: phrase.budget.first_word_ms,
        ..line::Line::default()
    }
}

impl door::Thinking for OurThinking {
    fn phrase(&self, phrase: Phrase) -> Events {
        let inner = self.inner.clone();
        let settings = Settings::of(&inner.deps.settings);
        // Who it is said to: its voice speaks every event of the turn (`as`).
        let agent = agent::pick(
            &phrase,
            &settings,
            &inner.deps.settings,
            &inner.deps.personas,
            inner.deps.characters.as_ref(),
            &inner.talks,
        );
        let speaker = agent.id.clone().or_else(|| home_speaker(&inner.deps.personas));
        // The live lane has the right of way: a background turn of the same conversation stops at its next step.
        if let Some(live) = inner.live.get() {
            live(&phrase);
        }
        // What the phrase is to what was said before it, before anyone reads it (stage 5).
        let mark = inner.mark(&phrase);
        // And which question its yes would answer: another may stand there once it is read (talk/allow.rs).
        inner.deps.parts.talk.phrase_came(&turn_of(&phrase).origin, phrase.context.over.is_some());
        {
            let mut turns = lock(&inner.turns);
            turns.retain(|_, (_, began)| began.elapsed() < TURN_KEPT);
            turns.insert(phrase.turn.clone(), (phrase.place.device.clone(), Instant::now()));
        }
        let cancel = CancellationToken::new();
        // «Чутьё» beside the turn (docs/plans/agent-first.md, §3): the same phrase at the same time; the turn's first
        // word and its tools wait for its answer at the talk layer's gate.
        if let Some(beside) = inner.beside.get() {
            let principal = (inner.deps.people)(phrase.who.person.as_deref());
            match inner.not_asked(&phrase, &mark) {
                None => beside(&phrase, &principal, Some(cancel.clone())),
                Some(why) => {
                    tracing::info!(target: "first", "{}: not decided, {why}", phrase.place.device);
                    beside(&phrase, &principal, None);
                }
            }
        }
        let (sender, receiver) = mpsc::unbounded();
        let out = Out::new(sender, &phrase.turn, speaker, cancel.clone())
            .before_end(out::talk_asked(&inner.deps.parts, &phrase.place.device));
        let (turn_id, device) = (phrase.turn.clone(), phrase.place.device.clone());
        let lane = turn_of(&phrase).origin.lane().to_string();
        lock(&inner.going).insert(turn_id.clone(), (cancel.clone(), device.clone(), out.clone()));
        inner.next_came(&phrase, &settings);
        let record = line::Record::new(line_of(&phrase, &settings, out.speaker()));
        record.with(|line| line.agent.by = agent.by.to_string());
        let watch_ms = settings.line.next.watch_ms;
        tokio::spawn(async move {
            let named = matches!(agent.by, "to" | "window");
            let ended =
                inner.clone().run(phrase.clone(), settings, out.clone(), cancel, record.clone(), agent.clone()).await;
            // A word's agent keeps the device's talk for its window; anyone else lets it go.
            if named {
                inner.talks.spoke(&device, &agent);
            }
            if !out.ended() {
                // A turn stopped or dropped: its end, for whoever still listens.
                out.end(ended.outcome, None, ended.error.clone());
            }
            lock(&inner.going).remove(&turn_id);
            // A phrase «Чутьё»'s `aim` passed and no work tool took: the face's own (Б5).
            inner.deps.parts.talk.aim_done(&lane, &turn_id);
            inner.line_ended(&phrase, &out, &ended, &record, watch_ms);
            inner.turn_ended(&device, &phrase.text);
        });
        receiver.boxed()
    }

    fn tell(&self, news: News) {
        let inner = &self.inner;
        match news.what {
            Told::Stop { turn, why, heard } => {
                let going = lock(&inner.going).remove(&turn);
                // A person cut it: what was asked before it is not what the next phrase answers (stage 5). A turn
                // stopped before its first word cut no answer (`stopped`): a bare «стоп… стоп» said into its second
                // look is a stop, not a reply over a cut answer.
                let spoke = going.as_ref().is_none_or(|(_, _, out)| !out.said().is_empty());
                let by_person = matches!(why, door::StopWhy::Over | door::StopWhy::New | door::StopWhy::Word);
                inner.stopped(&turn, by_person, spoke);
                if let Some((cancel, _, _)) = going {
                    tracing::info!(target: "thinking", "turn {turn} stopped: {why:?}");
                    lock(&inner.cuts).insert(turn, heard.and_then(|heard| heard.chars));
                    cancel.cancel();
                }
            }
            // A work's question said in full in a talk (Б3): it waits for its answer there.
            Told::Delivered { notice: Some(notice), outcome, device, .. } if notice.starts_with("ask:") => {
                inner.deps.parts.talk.question_told(&notice["ask:".len()..], &device, outcome);
            }
            // What became of the works' news there (`talk.news`, layer 4 of docs/plans/continuous-talk-b9-fixes.md).
            Told::Delivered { notice: Some(notice), outcome, device, .. } if notice.starts_with("news:") => {
                inner.deps.parts.talk.news_told(&device, outcome);
            }
            Told::Delivered { notice: Some(notice), outcome, device, .. } => {
                let Some(id) = notice.strip_prefix("work:") else { return };
                let talk = &inner.deps.parts.talk;
                match outcome {
                    Delivery::Said => {
                        lock(&inner.reminded).remove(id);
                        talk.door_told(id, &device, DoorTold::Said);
                        let _ = talk.said_on(id, &device);
                    }
                    Delivery::Cut | Delivery::Later | Delivery::Shown => {
                        talk.door_told(id, &device, DoorTold::Unsaid);
                        // Said once more and not heard again: it stays in the chat.
                        if !lock(&inner.reminded).remove(id) {
                            lock(&inner.unsaid).insert(device, id.to_string());
                        }
                    }
                    // Stopped by hand: the line is over, whatever was heard of it (finding 43).
                    Delivery::Stopped => {
                        lock(&inner.reminded).remove(id);
                        talk.door_told(id, &device, DoorTold::Said);
                    }
                    // It waited past its age (layer 5): let go, its words stay in the chat.
                    Delivery::Dropped => {
                        lock(&inner.reminded).remove(id);
                        talk.door_told(id, &device, DoorTold::Late);
                    }
                    Delivery::Other => {}
                }
            }
            Told::NoAnswer { question } => {
                tracing::debug!(target: "thinking", "the window for «{question}» closed with no answer");
            }
            Told::HandsDone { call, ok, note, error } => {
                if !inner.calls.done(&call, hands::Done { ok, note, error }) {
                    tracing::debug!(target: "thinking", "a hand's answer nobody waits for: {call}");
                }
            }
            Told::Talk { device, on } => inner.deps.parts.talk.talk_stands(&device, on),
            Told::Aside { phrase, said } => self.remember_live(&phrase, &said),
            Told::Said { turn, at } => {
                tracing::debug!(target: "thinking", "turn {turn} was heard to its end at {at:?}");
                // A skill's «after the speech» starts now (a game's turn timer).
                inner.spoken.said(&turn, at);
            }
            Told::Delivered { .. } | Told::Unknown => {}
        }
    }

    fn notices(&self) -> Notices {
        let (sender, receiver) = mpsc::unbounded();
        lock(&self.inner.listeners).push(sender);
        self.inner.follow();
        receiver.boxed()
    }
}
