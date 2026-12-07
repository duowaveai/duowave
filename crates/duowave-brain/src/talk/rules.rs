//! The layer's rules (docs/plans/audio-interface.md, «Правила работы и пакет языка»): what they catch never reaches
//! the model and costs no tokens. Their words are the language pack's; the frame knows none. Without a pack's word the
//! same way goes through the brain with the works' tools, in any language.
//!
//! | Rule | What it does |
//! |---|---|
//! | the door («мастерская», «выйти из мастерской») | opens and closes it |
//! | one's own words («запомни: «глянь» значит «как там»») | the action the home taught |
//! | projects, MagicPlace | chat.rs, store.rs |
//! | start (the old template «сделай виджет: …») | a new work without the model |
//!
//! Steering a work — how it goes, «и ещё…», show, the desk, details, stop, watch — has no fixed words since 05.12
//! (docs/plans/works-context.md): the reader reads such a phrase on the seat «Чутьё» (reader.rs), in any words. The
//! pack's patterns for them only tell what a taught meaning names (`action_named`).
//!
//! They know the device and its state: the router asks them with the request's input (`ExtraRules::matched_with`), and
//! they read the layer of that device. They come first among the extra rules, in place of the voice workshop's; the
//! open door comes before the built-in rules too, the station's controls apart (`ExtraRules::first`).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, Weak};

use futures::future::BoxFuture;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::layer::TalkLayer;
use super::origin::Origin;
use super::pack::{self, Pack};
use super::work_tools::{Begin, Found};
use super::works::{Face, Focus};
use crate::memory::text::Lang;
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::quick_commands::QuickMatch;
use crate::skills::router::{ExtraRules, RouteInput, EXECUTOR};
use crate::skills::skill::{ExecutionContext, Outcome};
use crate::utils::time::now_ms;

/// The rule's name in the journal.
const RULE: &str = "talk:works";
/// The intent's action: what was heard rides in its `heard`.
pub const ACTION: &str = "talk";

/// What a rule heard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Heard {
    Status {
        thing: Option<String>,
    },
    Add {
        text: String,
        /// The thing named (the reader names it); None — the thing in focus.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thing: Option<String>,
    },
    Show {
        thing: Option<String>,
    },
    Desk {
        thing: Option<String>,
    },
    Details,
    Stop {
        thing: Option<String>,
    },
    /// «Следи за этой»: a work begun outside is said aloud like ours (docs/plans/work-systems.md, D1).
    Watch {
        thing: Option<String>,
    },
    /// «Не следи»: quiet again.
    Unwatch {
        thing: Option<String>,
    },
    /// «Запомни: «глянь» значит «как там»»: one's own words for an action on works (stage 7).
    Learn {
        words: String,
        meaning: String,
    },
    DoorOpen,
    DoorClose,
    Start {
        face: Option<Face>,
        ask: String,
        /// Its short name, when the reader gave one («Курс доллара»); else the face's word until the agent names it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    /// A work for an agent in a work folder (docs/plans/router-and-works.md, stage 5): the task, the folder and the agent
    /// as they were said — none: the only folder (or asked which), the folder's agent.
    Folder {
        ask: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
    },
    /// A phrase through the open door: a request, or an addition to the thing in work or waiting.
    Door {
        text: String,
    },
    /// A work's line on its station (the station calls back for it, ready.rs): its question opens.
    Ready {
        work: String,
    },
    /// A scrap of speech or a word that says nothing to do («Ос»): asked again, not made into a work.
    Noise,
    /// The answer to the device's question about a work (ready.rs).
    Answer {
        work: String,
        question: super::asked::Kind,
        again: bool,
        answer: super::ready::Answer,
    },
    /// MagicPlace by voice (store.rs): open it, install, the updates, the new — and the answer to its question.
    Store {
        heard: super::store::StoreHeard,
    },
    /// «Заведи проект „Переезд“» (chat.rs): a project of whoever said it; none — the name is missing.
    ProjectNew {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// «Что в проекте „Переезд“?» (chat.rs): what waits and what goes on in it.
    ProjectWhat {
        name: String,
    },
    /// «Что там у меня?» (chat.rs): the top row of «Сейчас» aloud, its question open for «да» or «нет».
    Now,
    /// «Открой проекты» (chat.rs): the open panels go to a place — `chat`, `projects` or `desk`.
    Place {
        place: String,
    },
    /// «Открой стол кофейни» (chat.rs): the open panels go to a project's desk; only a project there is.
    ProjectDesk {
        name: String,
    },
    /// «Передай эту работу Codex», «пусть дальше Claude» (`to`), «продолжи вчерашнюю работу» (none: its own system):
    /// a handoff any time (docs/plans/course-and-lessons.md, section 3).
    Hand {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
    },
}

/// A pack's rules, compiled once.
struct Compiled {
    status: Vec<Regex>,
    details: Vec<Regex>,
    stop: Vec<Regex>,
    watch: Vec<Regex>,
    unwatch: Vec<Regex>,
    learn: Vec<Regex>,
    door_open: Vec<Regex>,
    door_close: Vec<Regex>,
    start: Vec<Regex>,
    hand_work: Vec<Regex>,
    go_on: Vec<Regex>,
}

fn compile(patterns: &[&str]) -> Vec<Regex> {
    patterns.iter().map(|pattern| Regex::new(pattern).expect("a valid pattern of a pack")).collect()
}

impl Compiled {
    fn of(pack: &Pack) -> Compiled {
        let rules = &pack.work.rules;
        Compiled {
            status: compile(rules.status),
            details: compile(rules.details),
            stop: compile(rules.stop),
            watch: compile(rules.watch),
            unwatch: compile(rules.unwatch),
            learn: compile(rules.learn),
            door_open: compile(rules.door_open),
            door_close: compile(rules.door_close),
            start: compile(rules.start),
            hand_work: compile(rules.hand_work),
            go_on: compile(rules.go_on),
        }
    }
}

/// A pack's rules compiled, once for each pack: a newer pack from the server is another one.
fn compiled(language: impl pack::Language) -> &'static Compiled {
    static COMPILED: LazyLock<Mutex<HashMap<usize, &'static Compiled>>> = LazyLock::new(Default::default);
    let pack = pack::of(language);
    let mut compiled = COMPILED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    compiled.entry(pack as *const Pack as usize).or_insert_with(|| Box::leak(Box::new(Compiled::of(pack))))
}

/// The words as the rules read them: a colon that only separates («сделай виджет: часы») gone, a time («в 10:30») keeps
/// its own.
fn words_of(normalized: &str) -> String {
    normalized.replace(": ", " ").trim().trim_end_matches(':').trim().to_string()
}

/// The first rule of a list that takes the whole phrase, and its named group, if any.
fn first<'a>(rules: &[Regex], text: &'a str, group: &str) -> Option<Option<&'a str>> {
    rules.iter().find_map(|rule| {
        let found = rule.captures(text)?;
        Some(found.name(group).map(|value| value.as_str().trim()).filter(|value| !value.is_empty()))
    })
}

/// The face a word of things names: «виджет» → a widget.
fn face_of(pack: &Pack, word: &str) -> Option<Face> {
    let index = pack.work.rules.things.iter().find(|(thing, _)| *thing == word).map(|(_, index)| *index)?;
    [Face::Widget, Face::Skill, Face::Game, Face::Theme].get(index).copied()
}

/// Whether «напиши <word> …» is about a thing and not a message to someone: the word is a thing's, or «мне»/«нам»
/// with a thing's word after it (src/skills/quick_commands.rs, the rule `message`). Every pack's words count.
pub fn names_a_thing(word: &str, rest: &str) -> bool {
    [pack::of(Lang::Ru), pack::of(Lang::En)].iter().any(|pack| {
        let rules = &pack.work.rules;
        let thing = |word: &str| rules.things.iter().any(|(thing, _)| *thing == word);
        thing(word) || (rules.for_us.contains(&word) && rest.split_whitespace().next().is_some_and(thing))
    })
}

/// «Следи» and «не следи» are about a work still going on: a work that ended has nothing left to watch, and the words
/// go on to Thinking, where they are about the home's watches (the hand check of 05.12: «хватит следить» unwatched a
/// finished work of the agent and left the chat's watch on).
fn watchable(layer: &TalkLayer, device: &str, thing: Option<&str>) -> bool {
    let live = |work: &super::works::Work| work.going() || work.state.queued() || work.awaiting();
    match layer.find(device, thing) {
        Found::One(work) => live(&work),
        Found::Many(works) => works.iter().any(live),
        Found::Gone(_) | Found::Thing(..) | Found::None => false,
    }
}

/// The layer's rules over the layer.
pub struct TalkRules {
    layer: Weak<TalkLayer>,
}

impl TalkRules {
    pub fn new(layer: &Arc<TalkLayer>) -> Arc<TalkRules> {
        Arc::new(TalkRules { layer: Arc::downgrade(layer) })
    }

    /// Whether a thing a rule names is the layer's: a word of things (the thing in focus), or a work of the layer that
    /// is in play — by its id (the name only leads to it): being made, in the queue, waiting for an answer, talked
    /// about in the last half hour, or gone lately. An app on the desk no such work is about is not: «останови
    /// музыку», «поставь радио», «покажи новости» are the apps' own words, and the layer once took them (15.11). The
    /// rest the reader reads. None — the words are not about a thing of ours: the rule lets them go.
    fn ours(&self, layer: &TalkLayer, pack: &Pack, device: &str, thing: Option<&str>) -> Option<Option<String>> {
        let Some(thing) = thing else { return Some(None) };
        let words: Vec<&str> = thing.split_whitespace().collect();
        if words.iter().all(|word| face_of(pack, word).is_some() || pack.work.rules.for_us.contains(word)) {
            return Some(None);
        }
        let now = now_ms();
        let in_play = |work: &super::works::Work| {
            work.going()
                || work.state.queued()
                || work.awaiting()
                || now.saturating_sub(work.updated_at) < super::works::FOCUS_MS
        };
        let ours = match layer.find(device, Some(thing)) {
            Found::One(work) | Found::Gone(work) => in_play(&work),
            Found::Many(works) => works.iter().any(in_play),
            Found::Thing(..) | Found::None => false,
        };
        ours.then(|| Some(thing.to_string()))
    }

    /// Which of the works' actions the pack's words name: «как там» — `status`, «стоп» — `stop`; a meaning taught by
    /// «запомни». None — none of them.
    pub fn action_named(lang: impl pack::Language, meaning: &str) -> Option<&'static str> {
        let rules = compiled(lang);
        let words = words_of(&crate::memory::text::normalize(meaning));
        let text = words.as_str();
        if first(&rules.unwatch, text, "thing").is_some() {
            return Some("unwatch");
        }
        if first(&rules.watch, text, "thing").is_some() {
            return Some("watch");
        }
        if first(&rules.stop, text, "thing").is_some() {
            return Some("stop");
        }
        if first(&rules.details, text, "").is_some() {
            return Some("details");
        }
        first(&rules.status, text, "thing").map(|_| "status")
    }

    /// The fast path of a new thing alone («сделай виджет курса доллара»): the face its words name, with none of
    /// `hear`'s side effects. None: the pack's `start` rule does not take the phrase; Some(None): it does with an empty
    /// wish (the workshop's door).
    pub fn start_of(&self, normalized: &str, device: &str) -> Option<Option<Face>> {
        let layer = self.layer.upgrade()?;
        let lang = layer.lang(device);
        let words = words_of(normalized);
        let found = compiled(lang).start.iter().find_map(|rule| rule.captures(&words))?;
        let ask = found.name("ask").map(|ask| ask.as_str().trim()).unwrap_or_default();
        if ask.is_empty() {
            return Some(None);
        }
        Some(Some(found.name("what").and_then(|what| face_of(pack::of(lang), what.as_str())).unwrap_or(Face::Widget)))
    }

    /// What the layer's rules hear in a phrase (normalized) on a device; None — not the layer's.
    pub fn hear(&self, normalized: &str, device: &str) -> Option<Heard> {
        let layer = self.layer.upgrade()?;
        let lang = layer.lang(device);
        let pack = pack::of(lang);
        let rules = compiled(lang);
        let words = words_of(normalized);
        let text = words.as_str();
        layer
            .last_heard
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(device.to_string(), text.to_string());
        // The exit before the entry: «выйди из мастерской» has the workshop's word too.
        let words = &pack.work.rules;
        if first(&rules.door_close, text, "").is_some() || words.door_close_any.matches(text) {
            return Some(Heard::DoorClose);
        }
        if first(&rules.door_open, text, "").is_some() || words.door_open_any.matches(text) {
            return Some(Heard::DoorOpen);
        }
        // One's own words for an action on works (stage 7 of docs/plans/work-systems.md): taught first, heard before
        // the pack's patterns — the words step of «Чутьё»'s kind `work`.
        if let Some(found) = rules.learn.iter().find_map(|rule| rule.captures(text)) {
            let (Some(learned), Some(meaning)) = (found.name("words"), found.name("what")) else { return None };
            return Some(Heard::Learn { words: learned.as_str().to_string(), meaning: meaning.as_str().to_string() });
        }
        if let Some((action, rest)) = super::own_words::heard(&layer.own_words(), text) {
            let thing = self.ours(&layer, pack, device, rest.as_deref()).flatten();
            // Watching is about a work still going on: with none, one's words go on to Thinking, where they are about
            // the home's watches (the hand check of 05.12).
            if matches!(action.as_str(), "watch" | "unwatch") && !watchable(&layer, device, thing.as_deref()) {
                return None;
            }
            return Some(match action.as_str() {
                "stop" => Heard::Stop { thing },
                "details" => Heard::Details,
                "watch" => Heard::Watch { thing },
                "unwatch" => Heard::Unwatch { thing },
                _ => Heard::Status { thing },
            });
        }
        // A handoff any time (docs/plans/course-and-lessons.md, section 3): «продолжи вчерашнюю работу», «передай эту
        // работу Codex». A name that is no system or agent of ours is not ours: the phrase goes on.
        if first(&rules.go_on, text, "").is_some() {
            return Some(Heard::Hand { to: None });
        }
        if let Some(Some(to)) = first(&rules.hand_work, text, "to") {
            if layer.taker_named(to).is_some() {
                return Some(Heard::Hand { to: Some(to.to_string()) });
            }
        }
        // Projects (chat.rs): «заведи проект …», «что в проекте …» — before the works' «сделай …» and «как там …».
        if let Some(heard) = layer.chat().and_then(|chat| chat.hear(pack, text)) {
            return Some(heard);
        }
        // MagicPlace before «покажи …» and «поставь …» of the works: those let go of what is not theirs, and «покажи
        // магазин», «поставь ленту» would end there. A thing of the layer in play named after «поставь» stays the
        // desk's.
        if let Some(store) = layer.store.hear(lang, text) {
            let desk = match &store {
                super::store::StoreHeard::Install { name, .. } => {
                    matches!(self.ours(&layer, pack, device, Some(name.as_str())), Some(Some(_)))
                }
                _ => false,
            };
            if !desk {
                return Some(Heard::Store { heard: store });
            }
        }
        if let Some(found) = rules.start.iter().find_map(|rule| rule.captures(text)) {
            let face = found.name("what").and_then(|what| face_of(pack, what.as_str()));
            let ask = found.name("ask").map(|ask| ask.as_str().trim().to_string()).unwrap_or_default();
            let title = super::work_tools::short_name(&ask);
            return Some(if ask.is_empty() { Heard::DoorOpen } else { Heard::Start { face, ask, title } });
        }
        // How a work goes, «и ещё …», «подробнее», «покажи», «на стол», «стоп», «следи»: no fixed words of ours any more
        // (docs/plans/works-context.md, 05.12). The reader reads them on the seat «Чутьё» (reader.rs), in any words;
        // the home's own words above stay.
        None
    }

    /// The open door takes the phrase, before the built-in rules: the layer's own words stay its commands (how it
    /// goes, the desk, the exit). With a reader (talk/reader.rs) that is all it takes: the rest goes on, and the reader
    /// tells a wish from an addition, a question, a scrap of speech or the exit in other words — taking everything as a
    /// wish made «Ос» and «выйди из режима мастерской» into works (live 14.11). Without one, anything else is a
    /// request or an addition, as before.
    pub fn through_door(&self, normalized: &str, device: &str) -> Option<Heard> {
        let layer = self.layer.upgrade()?;
        if !layer.door.is_open(device) {
            return None;
        }
        let words = words_of(normalized);
        let text = words.as_str();
        if text.is_empty() {
            return None;
        }
        layer.door.touch(device);
        // The layer's own words stay what they are inside the door — how it goes, try it on, the desk, the exit; the
        // rest is a wish or an addition, the template's words too.
        let busy = match layer.works.focus(device, now_ms()) {
            Focus::One(work) => work.going() || work.awaiting(),
            Focus::Many(_) => true,
            Focus::None => false,
        };
        let reads = layer.reader().is_some_and(|reader| reader.ready());
        match self.hear(text, device) {
            Some(Heard::Start { .. }) | None if reads => None,
            // No fixed words steer a work since 05.12, but «как там», «стоп» are never a wish or an addition either:
            // without a reader they are not the door's (the pack's patterns only guard here).
            None if Self::action_named(layer.lang(device), text).is_some() => None,
            // With a thing in work, the template's words add to it too.
            Some(Heard::Start { .. }) if busy => Some(Heard::Door { text: text.to_string() }),
            None => Some(Heard::Door { text: text.to_string() }),
            heard => heard,
        }
    }

    /// A phrase said without the wake word to the device's question (asked.rs): the pack reads its answer; what it
    /// cannot read is not the question's.
    pub fn through_question(&self, normalized: &str, input: &RouteInput) -> Option<Heard> {
        if input.wake_word {
            return None;
        }
        self.answer_on(normalized, &input.device_tag)
    }

    /// The answer to the device's question, as the pack reads it; None when nothing is asked or it is not an answer.
    /// A work's question first; else MagicPlace's («Поставить «Ленту»?»).
    pub fn answer_on(&self, normalized: &str, device: &str) -> Option<Heard> {
        let layer = self.layer.upgrade()?;
        let pack = pack::of(layer.lang(device));
        let Some(question) = layer.asked.open(device) else {
            let heard = layer.store.answer_of(device, pack, &words_of(normalized))?;
            return Some(Heard::Store { heard });
        };
        let words = words_of(normalized);
        if question.kind == super::asked::Kind::Extra {
            // «Что-то ещё добавить?»: «и ещё…», «как там», «покажи» stay what they are; «нет, не надо» lets the work go
            // on, words of stopping stop it, a lone «да» asks what (owner 20.11).
            // A phrase that steers the work («как там», «подробнее») is not an answer: the reader reads it, as it reads
            // «и ещё …» (no fixed words for steering since 05.12, docs/plans/works-context.md). The pack's patterns
            // only keep it from being taken for «нет» — «как там» is all words of «оставь как есть». Words of stopping
            // fall through: «стоп» stops the work, as before.
            if matches!(Self::action_named(layer.lang(device), &words), Some("status" | "details")) {
                return None;
            }
            // Other words — a wish or talk in the room — are the reader's to tell apart, as before the question.
            let answer = super::ready::extra_answer(pack, &words)
                .filter(|answer| !matches!(answer, super::ready::Answer::Redo { .. }))?;
            return Some(Heard::Answer { work: question.work, question: question.kind, again: false, answer });
        }
        let answer = super::ready::answer_of(pack, &words)?;
        // «Подожди» answers only a work's «подождать или остановить?», «добавь» only its «бюджет кончился: добавить ещё
        // или остановить?», «стоп» — either: to another question they are not its.
        use super::{asked::Kind, ready::Answer};
        let its = match answer {
            Answer::Wait => question.kind == Kind::Wait,
            Answer::Stop => matches!(question.kind, Kind::Wait | Kind::Budget),
            Answer::Raise => question.kind == Kind::Budget,
            _ => true,
        };
        if !its {
            return None;
        }
        Some(Heard::Answer { work: question.work, question: question.kind, again: question.again, answer })
    }

    /// Acts on what was heard: the phrase to say, and whether it asks (the station listens after it).
    pub async fn act(&self, heard: Heard, origin: Origin) -> Option<String> {
        let layer = self.layer.upgrade()?;
        let device = origin.device.clone();
        let pack = pack::of(layer.lang(&device));
        let said = match heard {
            Heard::Ready { work } => return layer.ready_said(&work, &device),
            Heard::Answer { work, question, again, answer } => {
                return Some(layer.answer(origin, &work, question, again, answer).await);
            }
            Heard::Store { heard } => {
                let (said, asks) = layer.store.act(heard, &device, layer.lang(&device)).await;
                // The store's question is the device's newest: a work's earlier one is not awaited any more.
                if asks {
                    layer.asked.answered(&device);
                }
                return Some(said);
            }
            Heard::ProjectNew { name } => {
                return Some(match layer.chat() {
                    Some(chat) => chat.create_by_voice(&origin, name.as_deref(), pack),
                    None => pack.chat.say.failed.to_string(),
                });
            }
            Heard::ProjectWhat { name } => {
                return Some(match layer.chat() {
                    Some(chat) => chat.what_in(&name, pack),
                    None => pack::fill(pack.chat.say.unknown, &[("title", &name)]),
                });
            }
            Heard::Now => {
                return Some(match layer.chat() {
                    Some(chat) => chat.what_now(&device, pack),
                    None => pack.chat.say.nothing.to_string(),
                });
            }
            Heard::Place { place } => {
                return Some(match layer.chat() {
                    Some(chat) => chat.open_place(&device, &place, pack),
                    None => pack.chat.say.no_panel.to_string(),
                });
            }
            Heard::ProjectDesk { name } => {
                return Some(match layer.chat() {
                    Some(chat) => chat.open_desk(&origin, &name, pack),
                    None => pack.chat.say.no_panel.to_string(),
                });
            }
            Heard::Status { thing } => layer.act(&origin, "status", thing.as_deref()).await,
            Heard::Add { text, thing } => layer.add(origin, &text, thing.as_deref(), false).await,
            Heard::Noise => Ok(pack.work.say.noise.to_string()),
            Heard::Show { thing } => layer.act(&origin, "show", thing.as_deref()).await,
            Heard::Desk { thing } => layer.act(&origin, "desk", thing.as_deref()).await,
            Heard::Details => layer.act(&origin, "details", None).await,
            Heard::Stop { thing } => layer.act(&origin, "stop", thing.as_deref()).await,
            Heard::Watch { thing } => layer.act(&origin, "watch", thing.as_deref()).await,
            Heard::Unwatch { thing } => layer.act(&origin, "unwatch", thing.as_deref()).await,
            Heard::Learn { words, meaning } => Ok(layer.learn_words(&device, &words, &meaning)),
            Heard::Hand { to } => layer.hand_said(origin, to.as_deref()).await,
            Heard::DoorOpen => {
                layer.door.open(&device);
                Ok(pack.work.say.door_open.to_string())
            }
            Heard::DoorClose => {
                layer.door.close(&device);
                Ok(pack.work.say.door_closed.to_string())
            }
            Heard::Start { face, ask, title } => layer.start(origin, &ask, face, title.as_deref(), false),
            Heard::Folder { ask, folder, agent } => {
                layer.begin(origin, &ask, Begin::Folder { folder: folder.as_deref(), agent: agent.as_deref() })
            }
            Heard::Door { text } => {
                // Without a reader: the thing in work or waiting for an answer takes the words; else they are a new
                // thing's wish. Words that say nothing to do — a scrap of speech, a lone question word — are neither.
                let said = super::work_tools::stems(&text).len();
                if said == 0 || (said < 2 && text.trim_end().ends_with('?')) {
                    return Some(pack.work.say.noise.to_string());
                }
                let busy = match layer.works.focus(&device, now_ms()) {
                    Focus::One(work) => work.going() || work.awaiting(),
                    Focus::Many(_) => true,
                    Focus::None => false,
                };
                if busy {
                    layer.add(origin, &text, None, false).await
                } else {
                    let rules = compiled(layer.lang(&device));
                    let face = rules
                        .start
                        .iter()
                        .find_map(|rule| rule.captures(&text))
                        .and_then(|found| face_of(pack, found.name("what")?.as_str()));
                    layer.start(origin, &text, face, super::work_tools::short_name(&text).as_deref(), false)
                }
            }
        };
        Some(said.unwrap_or_else(|refusal| refusal.for_person(pack)))
    }

    /// The intent a rule's match is: the plugins' bridge serves it (plugins/skill.rs).
    pub(super) fn intent_of(heard: &Heard) -> Option<QuickMatch> {
        let mut intent = Intent::new(CapabilityName::Plugins, ACTION);
        intent.params.insert(EXECUTOR.into(), json!(CapabilityName::Plugins.as_str()));
        intent.params.insert("heard".into(), serde_json::to_value(heard).ok()?);
        Some(QuickMatch::new(intent, RULE))
    }

    /// Whether the intent is the layer's.
    pub fn handles(&self, intent: &Intent) -> bool {
        intent.action == ACTION && intent.params.contains_key("heard")
    }

    /// The layer's intent on a station: its phrase, and the station listens after a question.
    pub fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(async move {
            let heard: Heard = serde_json::from_value(intent.params.get("heard").cloned().unwrap_or_default())?;
            let origin = match context.speaker.as_ref() {
                Some(speaker) => Origin::station(&context.device_tag, true).of(speaker),
                None => Origin::station(&context.device_tag, true),
            };
            // The talk answers in the phrase's language (the router's, with the pack that took it), and a work begun
            // keeps it.
            let origin = Origin { language: Some(context.language.clone()), ..origin };
            if let Some(layer) = self.layer.upgrade() {
                layer.heard_in(&context.device_tag, &context.language);
            }
            let since = now_ms();
            let Some(said) = self.act(heard, origin).await else { return Ok(Outcome::default()) };
            let listen = said.trim_end().ends_with('?');
            // The history keeps the work's line, not the phrase.
            let kept = self.layer.upgrade().and_then(|layer| layer.fact_since(&context.device_tag, since));
            Ok(Outcome { speech: Some(said), listen, kept, ..Outcome::default() })
        })
    }
}

impl TalkRules {
    /// The phrase's language on its device, before the layer's rules read it: they are the language's.
    fn heard_in(&self, input: &RouteInput) {
        if let Some(layer) = self.layer.upgrade() {
            // One or two words told by their letters only («widget» to a Russian question) keep the device's
            // language: an answer to a question, not a new language (07.12).
            let short = input.text.split_whitespace().count() <= 2;
            if short && input.heard_language.is_none() && layer.spoken(&input.device_tag).is_some() {
                return;
            }
            let language = crate::locale::of_phrase(None, input.heard_language.as_deref(), &input.text);
            layer.heard_in(&input.device_tag, &language);
        }
    }
}

impl ExtraRules for TalkRules {
    fn matched(&self, _normalized: &str) -> Option<QuickMatch> {
        None
    }

    fn matched_with(&self, normalized: &str, input: &RouteInput) -> Option<QuickMatch> {
        self.heard_in(input);
        let heard = self.hear(normalized, &input.device_tag)?;
        // «Яндекс Маркет», «Яндекс, открой маркет»: the router's text lost «Яндекс» as a wake word, the phrase did not —
        // Yandex's own store is not MagicPlace.
        if matches!(heard, Heard::Store { .. }) && super::store::names_yandex(&input.text) {
            return None;
        }
        TalkRules::intent_of(&heard)
    }

    /// Before the built-in rules: the answer to the device's question, then the open door.
    fn first(&self, normalized: &str, input: &RouteInput) -> Option<QuickMatch> {
        self.heard_in(input);
        let heard =
            self.through_question(normalized, input).or_else(|| self.through_door(normalized, &input.device_tag))?;
        TalkRules::intent_of(&heard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::talk::works::{NewWork, APP};

    fn layer_with(title: &str) -> (Arc<TalkLayer>, Arc<TalkRules>) {
        let layer = TalkLayer::new(None, EventBus::new());
        let rules = TalkRules::new(&layer);
        if !title.is_empty() {
            layer.works.create(NewWork {
                kind: APP,
                face: Some(Face::Widget),
                executor: "workshop".into(),
                target: Some("golos-vidzhet-1".into()),
                title: title.into(),
                brief: "испанские слова дня".into(),
                origin: Origin::station("kitchen", true),
                again: false,
            });
        }
        (layer, rules)
    }

    /// Hand check 05.12: «следи за ценой биткоина» with several bitcoin works got «Какую: …» over them. «Следи за …» a
    /// work follows one work going on; anything else is a watch on the world, the clock's, and the rules let it go.
    #[test]
    fn a_watch_on_the_world_never_picks_among_works() {
        let (layer, rules) = layer_with("Курс биткоина");
        layer.works.create(NewWork {
            kind: APP,
            face: Some(Face::Widget),
            executor: "workshop".into(),
            target: Some("bitcoin-2".into()),
            title: "Биткоин сегодня".into(),
            brief: "цена биткоина".into(),
            origin: Origin::station("kitchen", true),
            again: false,
        });
        assert_eq!(rules.hear("следи за биткоином", "kitchen"), None);
        // «Следи за …» a work has no fixed words either since 05.12 (docs/plans/works-context.md): the reader reads it.
        let (_layer, rules) = layer_with("Испанский: слова дня");
        assert_eq!(rules.hear("следи за испанским", "kitchen"), None);
    }

    /// The apps' own words stay theirs: an app on the desk no work in play is about is not the layer's thing —
    /// «останови музыку», «поставь радио», «покажи новости» go on to the apps (live 15.11). A thing made by voice
    /// and in play is, by the id its work keeps.
    #[test]
    fn an_app_on_the_desk_is_not_the_layers_unless_a_work_in_play_is_about_it() {
        use crate::talk::executor::{fake::Shelf, Presence};
        let layer = TalkLayer::new(None, EventBus::new());
        let shelf = Shelf::with(&[
            ("music", "Музыка", Presence::OnDesk),
            ("radio", "Радио", Presence::OnDesk),
            ("news", "Новости", Presence::OnDesk),
        ]);
        layer.add_executor(shelf.clone());
        let rules = TalkRules::new(&layer);
        let hear = |text: &str| rules.hear(text, "kitchen");
        assert_eq!(hear("останови музыку"), None);
        assert_eq!(hear("поставь радио"), None);
        assert_eq!(hear("покажи новости"), None);

        shelf.put("widget-1", "Испанский: слова дня", Presence::Draft);
        layer.works.create(NewWork {
            kind: APP,
            face: Some(Face::Widget),
            executor: "workshop".into(),
            target: Some("widget-1".into()),
            title: "Испанский: слова дня".into(),
            brief: "испанские слова дня".into(),
            origin: Origin::station("kitchen", true),
            again: false,
        });
        // A work in play is the reader's to stop now (docs/plans/works-context.md): no fixed words of ours.
        assert_eq!(hear("останови испанский"), None);
    }

    #[test]
    fn hears_the_works_words_of_the_device_and_lets_go_of_the_rest() {
        let (_layer, rules) = layer_with("Испанский: слова дня");
        let hear = |text: &str| rules.hear(text, "kitchen");
        // Steering a work has no fixed words since 05.12 (docs/plans/works-context.md): the reader reads all of it.
        for steering in [
            "как там виджет",
            "что с испанским",
            "долго еще",
            "и еще кнопку чтобы слушать произношение",
            "добавь ещё в конце слово конец",
            "примерить",
            "на стол",
            "поставь испанский",
            "подробнее",
            "отмени виджет",
            "останови испанский",
        ] {
            assert_eq!(hear(steering), None, "{steering}");
        }
        assert_eq!(hear("поставь будильник на семь"), None);
        assert_eq!(hear("мастерская"), Some(Heard::DoorOpen));
        assert_eq!(hear("выйти из мастерской"), Some(Heard::DoorClose));
        assert_eq!(
            hear("сделай виджет мои дела"),
            Some(Heard::Start {
                face: Some(Face::Widget), ask: "мои дела".into(), title: Some("Мои дела".into())
            })
        );
        assert_eq!(hear("сделай игру"), Some(Heard::DoorOpen), "nothing to make yet: the door asks what");
        assert_eq!(hear("какая погода"), None);
    }

    /// Stage 3 of docs/plans/widgets-apps.md: «сделай приложение …» is no longer the fast path, so «Чутьё» `shape`
    /// decides it; «сделай виджет …» still starts at once, and `start_of` reads it with no side effects.
    #[test]
    fn an_app_is_not_the_fast_path_and_a_widget_is() {
        let (layer, rules) = layer_with("Испанский: слова дня");
        assert_eq!(rules.hear("сделай приложение для заказов", "kitchen"), None);
        assert_eq!(rules.start_of("сделай приложение для заказов", "kitchen"), None);
        assert_eq!(rules.start_of("сделай виджет курса доллара", "kitchen"), Some(Some(Face::Widget)));
        assert_eq!(rules.start_of("сделай игру", "kitchen"), Some(None));
        assert_eq!(rules.start_of("сделай стол для кофейни", "kitchen"), None);
        let before = layer.last_heard.lock().unwrap().get("cafe").cloned();
        rules.start_of("сделай виджет курса доллара", "cafe");
        assert_eq!(layer.last_heard.lock().unwrap().get("cafe").cloned(), before, "nothing kept");
    }

    #[test]
    fn hears_the_template_in_a_typed_phrase_after_a_thing_was_put_on_the_desk() {
        let (layer, rules) = layer_with("Курс доллара");
        layer.works.update("1", |work| work.state = crate::talk::works::WorkState::Done);
        let text = crate::skills::text::normalize("Сделай виджет: часы с секундами");
        assert_eq!(
            rules.hear(&text, "kitchen"),
            Some(Heard::Start {
                face: Some(Face::Widget),
                ask: "часы с секундами".into(),
                title: Some("Часы с секундами".into())
            }),
            "{text}"
        );
    }

    #[test]
    fn the_english_pack_has_its_own_words() {
        let layer = TalkLayer::new(None, EventBus::new());
        layer.set_langs(Arc::new(|_| Lang::En));
        let rules = TalkRules::new(&layer);
        assert_eq!(
            rules.hear("make a widget my tasks for today", "kitchen"),
            Some(Heard::Start {
                face: Some(Face::Widget),
                ask: "my tasks for today".into(),
                title: Some("My tasks for today".into())
            })
        );
        assert_eq!(rules.hear("open the workshop", "kitchen"), Some(Heard::DoorOpen));
        assert_eq!(rules.hear("how is the widget", "kitchen"), None, "steering is the reader's");
        assert_eq!(rules.hear("сделай виджет мои дела", "kitchen"), None, "the device's language only");
    }

    #[test]
    fn a_word_or_two_in_answer_keeps_the_device_s_language() {
        let layer = TalkLayer::new(None, EventBus::new());
        layer.set_langs(Arc::new(|_| Lang::Ru));
        let rules = TalkRules::new(&layer);
        let input =
            |text: &str| RouteInput { text: text.into(), device_tag: "kitchen".into(), ..RouteInput::default() };
        let said = |text: &str| rules.matched_with(&crate::skills::text::normalize(text), &input(text));
        said("передай эту работу другой программе");
        assert_eq!(layer.lang("kitchen"), "ru");
        said("widget");
        assert_eq!(layer.lang("kitchen"), "ru", "«widget» answers a Russian question");
        said("make a widget my tasks for today");
        assert_eq!(layer.lang("kitchen"), "en", "a whole English phrase is English");
    }

    #[test]
    fn the_talk_follows_the_phrase_s_language_and_a_work_keeps_the_one_it_was_asked_in() {
        let layer = TalkLayer::new(None, EventBus::new());
        layer.set_langs(Arc::new(|_| Lang::En));
        let rules = TalkRules::new(&layer);
        let input =
            |text: &str| RouteInput { text: text.into(), device_tag: "kitchen".into(), ..RouteInput::default() };
        let said = |text: &str| rules.matched_with(&crate::skills::text::normalize(text), &input(text));
        // A Russian phrase to an English character: the Russian rules hear it, the Russian words answer.
        assert!(said("сделай виджет мои дела").is_some());
        assert_eq!(layer.lang("kitchen"), "ru");
        let work = layer.works.create(NewWork {
            kind: APP,
            face: Some(Face::Widget),
            executor: "workshop".into(),
            target: None,
            title: "Мои дела".into(),
            brief: "мои дела".into(),
            origin: Origin::station("kitchen", true),
            again: false,
        });
        assert_eq!(work.origin.language.as_deref(), Some("ru"));
        // The next phrase in English: the talk speaks English; the work's end, said later, stays Russian.
        assert!(said("open the workshop").is_some());
        assert_eq!(layer.lang("kitchen"), "en");
        assert_eq!(layer.lang_of_work(&work), "ru");
        assert_eq!(layer.lang("hall"), "en", "a device with no phrase yet: its character's");
    }

    #[test]
    fn a_message_to_someone_is_not_a_thing_and_a_thing_is_not_a_message() {
        assert!(names_a_thing("навык", "который будит"));
        assert!(names_a_thing("мне", "виджет с погодой"));
        assert!(!names_a_thing("маме", "что я задержусь"));
        assert!(!names_a_thing("мне", "что-нибудь"));
    }

    #[tokio::test]
    async fn the_open_door_takes_every_phrase_as_a_wish_or_an_addition_and_its_words_close_it() {
        let (layer, rules) = layer_with("");
        assert_eq!(rules.through_door("часы с секундами", "kitchen"), None, "the door is shut");
        let origin = || Origin::station("kitchen", true);
        let pack = pack::of(Lang::Ru);
        assert_eq!(rules.act(Heard::DoorOpen, origin()).await.as_deref(), Some(pack.work.say.door_open));
        assert!(layer.now("kitchen", Lang::Ru).contains("Мастерская открыта."));
        assert_eq!(
            rules.through_door("часы с секундами", "kitchen"),
            Some(Heard::Door { text: "часы с секундами".into() })
        );
        assert_eq!(rules.through_door("выйти из мастерской", "kitchen"), Some(Heard::DoorClose));
        // Steering a work is not a wish, even with no reader to read it (05.12, docs/plans/works-context.md).
        for steer in ["как там часы", "останови часы", "подробнее"] {
            assert_eq!(rules.through_door(steer, "kitchen"), None, "{steer}");
        }
        assert_eq!(rules.through_door("часы", "hall"), None, "another device's door");
        assert_eq!(rules.act(Heard::DoorClose, origin()).await.as_deref(), Some(pack.work.say.door_closed));
        assert_eq!(rules.through_door("часы с секундами", "kitchen"), None);
    }
}
