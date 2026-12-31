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

use super::focus::Spot;
use super::layer::TalkLayer;
use super::origin::Origin;
use super::pack::{self, Pack};
use super::work_tools::Found;
use super::works::Face;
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
    /// «Давай дальше с отелями», as the reader reads it (М1 of docs/plans/continuous-talk-b9-fixes.md): a held work goes
    /// on. None named — the pick's.
    Resume {
        thing: Option<String>,
    },
    /// «Отмени поиск», as the reader reads it (М1): a work ends for good. None named — the pick's.
    Cancel {
        thing: Option<String>,
    },
    /// «Сделай из этого проект», as the reader reads it, or «заведи проект» said inside a task: the task becomes a
    /// project. None named and a title — a new empty one.
    Project {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thing: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    /// «Можешь больше не слушать», as the reader reads it while a mode is on (talk/modes.rs, М2 of
    /// docs/plans/continuous-talk-b9-fixes.md): the mode ends.
    End,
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
    /// A work's line on its station (the station calls back for it, ready.rs): its question opens.
    Ready {
        work: String,
    },
    /// A scrap of speech or a word that says nothing to do («Ос»): asked again, not made into a work. `guess`: the
    /// reader's own question of what a misheard request meant, asked back in its place (the hand check of 11.12, V2).
    Noise {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guess: Option<String>,
    },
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
}

/// A pack's rules, compiled once.
struct Compiled {
    status: Vec<Regex>,
    details: Vec<Regex>,
    stop: Vec<Regex>,
    watch: Vec<Regex>,
    unwatch: Vec<Regex>,
    learn: Vec<Regex>,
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
pub(super) fn words_of(normalized: &str) -> String {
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
fn watchable(layer: &TalkLayer, at: Spot<'_>, thing: Option<&str>) -> bool {
    let live = |work: &super::works::Work| work.going() || work.state.queued() || work.awaiting();
    match layer.find(at, thing) {
        Found::One(work) => live(&work),
        Found::Many(works) => works.iter().any(live),
        Found::Gone(_) | Found::Thing(..) | Found::None => false,
    }
}

/// The layer's rules over the layer.
pub struct TalkRules {
    layer: Weak<TalkLayer>,
}

/// «Заведи проект …» where a task is open or was talked about just now: the pack's words cannot tell a new empty project
/// from «заведи проект из этой задачи», which they would name «Из этой задачи». A model that reads tells them apart,
/// in any words; with none it is a new project, as said. With no name inside a task, it is the task's.
fn new_or_of_this(layer: &TalkLayer, at: Spot<'_>, name: Option<String>) -> Option<Heard> {
    if name.is_none() && at.task.is_some() {
        return Some(Heard::Project { thing: None, title: None });
    }
    let near = at.task.is_some() || matches!(layer.meant(at, None), crate::sense::Pick::Near(_));
    let read = near && layer.reader().is_some_and(|reader| reader.ready());
    (!read).then_some(Heard::ProjectNew { name })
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
    fn ours(&self, layer: &TalkLayer, pack: &Pack, at: Spot<'_>, thing: Option<&str>) -> Option<Option<String>> {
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
                || now.saturating_sub(work.updated_at) < super::windows::REMEMBERED
        };
        let ours = match layer.find(at, Some(thing)) {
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

    /// What the layer's rules hear in a phrase (normalized) said here; None — not the layer's.
    pub fn hear<'a>(&self, normalized: &str, at: impl Into<Spot<'a>>) -> Option<Heard> {
        let at = at.into();
        let device = at.device;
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
        layer.spoke_on(device);
        // One's own words for an action on works (stage 7 of docs/plans/work-systems.md): taught first, heard before
        // the pack's patterns — the words step of «Чутьё»'s kind `work`.
        if let Some(found) = rules.learn.iter().find_map(|rule| rule.captures(text)) {
            let (Some(learned), Some(meaning)) = (found.name("words"), found.name("what")) else { return None };
            return Some(Heard::Learn { words: learned.as_str().to_string(), meaning: meaning.as_str().to_string() });
        }
        if let Some((action, rest)) = super::own_words::heard(&layer.own_words(), text) {
            let thing = self.ours(&layer, pack, at, rest.as_deref()).flatten();
            // Watching is about a work still going on: with none, one's words go on to Thinking, where they are about
            // the home's watches (the hand check of 05.12).
            if matches!(action.as_str(), "watch" | "unwatch") && !watchable(&layer, at, thing.as_deref()) {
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
        // Projects (chat.rs): «заведи проект …», «что в проекте …» — before the works' «сделай …» and «как там …».
        if let Some(heard) = layer.chat().and_then(|chat| chat.hear(pack, text)) {
            return match heard {
                Heard::ProjectNew { name } => new_or_of_this(&layer, at, name),
                heard => Some(heard),
            };
        }
        // MagicPlace before «покажи …» and «поставь …» of the works: those let go of what is not theirs, and «покажи
        // магазин», «поставь ленту» would end there. A thing of the layer in play named after «поставь» stays the
        // desk's.
        if let Some(store) = layer.store.hear(lang, text) {
            let desk = match &store {
                super::store::StoreHeard::Install { name, .. } => {
                    matches!(self.ours(&layer, pack, at, Some(name.as_str())), Some(Some(_)))
                }
                _ => false,
            };
            if !desk {
                return Some(Heard::Store { heard: store });
            }
        }
        // How a work goes, «и ещё …», «подробнее», «покажи», «на стол», «стоп», «следи»: no fixed words of ours any more
        // (docs/plans/works-context.md, 05.12). The reader reads them on the seat «Чутьё» (reader.rs), in any words;
        // the home's own words above stay.
        None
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
        // A dangerous question reads its yes and no by rules of its own (talk/allow.rs).
        if let Some((act, _)) = layer.risky_question(&question) {
            let answer = super::allow::answer_in(pack, act, normalized)?;
            return Some(Heard::Answer { work: question.work, question: question.kind, again: question.again, answer });
        }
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
        // или остановить?» and the account's «докупить токены…?», «стоп» — any of them: to another question they are not
        // its.
        use super::{asked::Kind, ready::Answer};
        let its = match answer {
            Answer::Wait => matches!(question.kind, Kind::Wait | Kind::Signin | Kind::Account),
            Answer::Stop => matches!(question.kind, Kind::Wait | Kind::Budget | Kind::Signin | Kind::Account),
            Answer::Raise => matches!(question.kind, Kind::Budget | Kind::Account),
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
            Heard::Noise { guess: Some(guess) } => Ok(guess),
            Heard::Noise { guess: None } => Ok(pack.work.say.noise.to_string()),
            Heard::Show { thing } => layer.act(&origin, "show", thing.as_deref()).await,
            Heard::Desk { thing } => layer.act(&origin, "desk", thing.as_deref()).await,
            Heard::Details => layer.act(&origin, "details", None).await,
            // A stop by meaning holds the work where it can be held (rule 2 of docs/plans/continuous-talk-b9.md).
            Heard::Stop { thing } => layer.act_by(&origin, "pause", thing.as_deref(), super::acts::ActBy::Words).await,
            Heard::Resume { thing } => {
                layer.act_by(&origin, "resume", thing.as_deref(), super::acts::ActBy::Reader).await
            }
            Heard::Cancel { thing } => {
                layer.act_by(&origin, "cancel", thing.as_deref(), super::acts::ActBy::Reader).await
            }
            Heard::Project { thing, title } => layer.make_project(&origin, thing.as_deref(), title.as_deref()).await,
            Heard::End => layer.end_mode(&origin),
            Heard::Watch { thing } => layer.act(&origin, "watch", thing.as_deref()).await,
            Heard::Unwatch { thing } => layer.act(&origin, "unwatch", thing.as_deref()).await,
            Heard::Learn { words, meaning } => Ok(layer.learn_words(&device, &words, &meaning)),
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

    /// Before the built-in rules: the answer to the device's question.
    fn first(&self, normalized: &str, input: &RouteInput) -> Option<QuickMatch> {
        self.heard_in(input);
        let heard = self.through_question(normalized, input)?;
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

    /// The hand check of 11.12, V2: a scrap with the reader's guess asks the guess back; with none, the pack's words.
    #[tokio::test]
    async fn noise_asks_back_the_readers_guess_else_the_packs_words() {
        let (_layer, rules) = layer_with("");
        let origin = Origin::computer(crate::talk::Activator::Button);
        let guess = Heard::Noise { guess: Some("Виджет «Цитата дня»?".into()) };
        assert_eq!(rules.act(guess, origin.clone()).await.as_deref(), Some("Виджет «Цитата дня»?"));
        let bare = rules.act(Heard::Noise { guess: None }, origin).await.unwrap_or_default();
        assert_eq!(bare, pack::of(Lang::Ru).work.say.noise);
        let old: Heard = serde_json::from_value(serde_json::json!({ "kind": "noise" })).unwrap();
        assert_eq!(old, Heard::Noise { guess: None }, "a noise of before reads");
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
        assert_eq!(hear("сделай виджет мои дела"), None, "a wish is the agent's (docs/plans/agent-first.md)");
        assert_eq!(hear("какая погода"), None);
    }

    /// Item 72 of docs/plans/task-threads-fixes.md: with no model to read it, «заведи проект …» is a new project, as said;
    /// inside a task and with no name it is the task's.
    #[test]
    fn a_new_project_or_the_tasks_own() {
        let (layer, _rules) = layer_with("Испанский: слова дня");
        let at = |task| Spot { task, ..Spot::at("kitchen", crate::talk::windows::Channel::Voice) };
        let named = || Some("Ремонт".to_string());
        assert_eq!(new_or_of_this(&layer, at(None), named()), Some(Heard::ProjectNew { name: named() }));
        assert_eq!(new_or_of_this(&layer, at(Some("w-1")), named()), Some(Heard::ProjectNew { name: named() }));
        let own = Some(Heard::Project { thing: None, title: None });
        assert_eq!(new_or_of_this(&layer, at(Some("w-1")), None), own);
    }

    #[test]
    fn the_english_pack_has_its_own_words() {
        let layer = TalkLayer::new(None, EventBus::new());
        layer.set_langs(Arc::new(|_| Lang::En));
        let rules = TalkRules::new(&layer);
        assert_eq!(rules.hear("how is the widget", "kitchen"), None, "steering is the reader's");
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
        said("сделай виджет мои дела");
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
        said("open the workshop");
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
}
