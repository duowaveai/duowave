//! The works' tools for the brain (docs/plans/audio-interface.md, «Три инструмента и готовая фраза»), given as a
//! connector gives its tools — so they reach the station's answers and the panel's talk alike, with the speaker
//! known and the right to use the apps (`use:plugins`):
//!
//! - `work_start {brief, …, offer?}` — gives a task to the home's agent; with `offer` it only offers it, and a yes
//!   later starts it (stage 5 of docs/plans/agent-first-decisions.md);
//! - `work_add {text, work, copy?}` — adds to the work named («вдогонку»: the agent takes it in between its steps,
//!   nothing starts over), or begins a new version of a finished thing, of an app on the desk too;
//! - `work_do {action, thing?}` — how it goes, what was done, try it on, the desk, the drafts, stop.
//!
//! A tool's answer is a ready phrase («Делаю: Испанские слова дня. Около минуты. Можно добавлять.»): said as it is,
//! the answer ends there — no second round of the model to retell it. A question which thing and a refusal are the
//! layer's phrases too: a model that retold «not now» once said «Делаю…» instead (live 14.11). The history keeps
//! the work's line in place of the phrase (`ToolContribution::kept`). `thing` is a label of the block «Сейчас»
//! (`[р3]`) or a name; without it `work_do` takes the thing in focus of the device. Words never go to a work by
//! focus: `work_add` names its work, and with none the face is asked back (talk/address.rs).

use std::collections::HashSet;
use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Map, Value};

use super::asked::{Kind, Pending};
use super::executor::{Closed, Doing, Started};
use super::focus::{near_of, Spot};
use super::layer::TalkLayer;
use super::origin::{Activator, Origin, Voice};
use super::pack::{self, fill};
use super::works::WORKSHOP;
use super::works::{Asked, End, Face, NewWork, Refused, Work, WorkState, APP, SHOWS, SIMILAR_MS};
use crate::core::identity::permissions::use_of;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, ToolContext, ToolContribution,
};
use crate::dialog::llm::LlmTool;
use crate::sense::{self, Act, Pick};
use crate::skills::capabilities::CapabilityName;
use crate::utils::time::now_ms;

/// Why a work's action was not done: a ready phrase of the pack, said as it is — by the rules, the reader and the
/// tools alike.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NoBrief,
    NoText,
    /// Ten new works by voice today. Two at once and a new one by voice once in two minutes are no refusal: the work
    /// waits in the queue and starts by itself.
    Enough,
    /// A thing alike of the last half hour: change it, or make a new one? Its title.
    Similar {
        title: String,
    },
    /// More than one thing fits: their titles and labels.
    Which(Vec<(String, String)>),
    /// The thing named is gone (removed from the desk and the drafts): make it again? Its title.
    Gone {
        title: String,
    },
    /// No thing in work or talked about lately.
    NoThing,
    /// A built-in app: not changed; one's own copy may be made. Its title.
    BuiltIn(String),
    Failed(String),
    /// A phrase of the pack said as it is: «Для работы в папках нужен компьютер.», «В какой папке: …?».
    Said(String),
    UnknownAction,
    /// Words for the model, never said: it answers in its own (`ModelWords`).
    ForModel(String),
}

/// The hand-over tool's answer on a phrase the person gave back to the face with «Ответить быстро».
const QUICK: &str = "Not handed over: the person asked you to answer this yourself, quickly. Answer now from what you \
                     know, briefly; do not give it to the agent.";

impl Refusal {
    /// What the person hears.
    pub fn for_person(&self, pack: &pack::Pack) -> String {
        let say = &pack.work.say;
        match self {
            Refusal::NoBrief | Refusal::NoText | Refusal::UnknownAction => say.what.to_string(),
            Refusal::Enough => say.enough.to_string(),
            Refusal::Similar { title, .. } => fill(say.similar, &[("title", title)]),
            Refusal::Which(things) => {
                let list: Vec<String> =
                    things.iter().map(|(title, _)| fill(pack.work.ask, &[("text", title)])).collect();
                fill(say.which, &[("list", &list.join(say.or))])
            }
            Refusal::NoThing => say.nothing.to_string(),
            Refusal::BuiltIn(title) => fill(say.built_in, &[("title", title)]),
            Refusal::Gone { title } => fill(say.gone, &[("title", title)]),
            Refusal::Failed(why) => fill(say.failed, &[("why", &clause(why))]),
            Refusal::Said(text) | Refusal::ForModel(text) => text.clone(),
        }
    }
}

/// A sentence said after a colon, as in «Не получилось: {why}.»: without its own end, and with a small letter when it
/// begins with an ordinary word — not a name («Claude Code») or a word in capitals (the live check of 05.12: «Не
/// получилось: Эту работу продолжить нельзя: её папки больше нет..»).
pub fn clause(why: &str) -> String {
    let why = why.trim().trim_end_matches(['.', '!']).trim_end();
    let mut chars = why.chars();
    let (Some(first), second) = (chars.next(), chars.next()) else { return why.to_string() };
    let ordinary =
        first.is_uppercase() && matches!(first, 'А'..='Я' | 'Ё') && second.is_some_and(|second| second.is_lowercase());
    if !ordinary {
        return why.to_string();
    }
    first.to_lowercase().chain(why.chars().skip(1)).collect()
}

/// The words of a title or a wish that tell one thing from another: their stems, without the faces' words.
pub fn stems(text: &str) -> HashSet<String> {
    let faces: HashSet<String> = [pack::of(crate::memory::text::Lang::Ru), pack::of(crate::memory::text::Lang::En)]
        .iter()
        .flat_map(|pack| pack.work.faces.iter())
        .map(|face| stem(face))
        .collect();
    crate::memory::text::normalize(text)
        .split_whitespace()
        .filter(|word| word.chars().count() >= 4)
        .map(stem)
        .filter(|stem| !faces.contains(stem))
        .collect()
}

fn stem(word: &str) -> String {
    word.chars().take(5).collect()
}

/// Whether two texts are about one thing: half of the shorter one's stems at least are the other's.
pub fn alike(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    let shared = a.intersection(b).count();
    shared > 0 && shared * 2 >= a.len().min(b.len())
}

/// The names of what the person chooses among, each with when it began, told apart: a name two of them share gets the
/// time («Рецепты, 14:05»), so «какую?» never offers one name twice (the owner's check 85 of 20.12).
fn told_apart(named: &[(String, u64)]) -> Vec<String> {
    named
        .iter()
        .map(|(name, began)| {
            if named.iter().filter(|(other, _)| other == name).count() < 2 {
                return name.clone();
            }
            match super::chat::at_home(*began).map(|at| at.format("%H:%M")) {
                Some(began) => format!("{name}, {began}"),
                None => name.clone(),
            }
        })
        .collect()
}

/// Whether a title is a new thing's name until its maker names it («Новый виджет»): no thing is alike by it.
pub(super) fn unnamed(title: &str) -> bool {
    [pack::of(crate::memory::text::Lang::Ru), pack::of(crate::memory::text::Lang::En)]
        .iter()
        .any(|pack| pack.work.unnamed.contains(&title))
}

/// The first letter small, unless the word is all capitals («MIDI»): a step or a wish as a piece of a sentence («Курс доллара:
/// крупнее цифры.»). A task's name stays as the person sees it, whatever stands before it.
pub fn in_sentence(title: &str) -> String {
    let mut chars = title.trim().chars();
    let Some(first) = chars.next() else { return String::new() };
    let rest: String = chars.collect();
    if rest.chars().next().is_some_and(char::is_uppercase) {
        return title.trim().to_string();
    }
    first.to_lowercase().chain(rest.chars()).collect()
}

/// Which work a `thing` names on a device — or an app of an executor's that no work names. An answer of one lookup,
/// never kept: its size does not matter.
#[allow(clippy::large_enum_variant)]
pub enum Found {
    One(Work),
    Many(Vec<Work>),
    Thing(&'static str, Started),
    /// Named, but its thing is gone: removed from the desk and the drafts (by its id, TalkLayer::recheck).
    Gone(Work),
    None,
}

impl TalkLayer {
    /// The device of a tool's call, and where its phrase came from.
    fn origin_of(context: &ToolContext) -> Origin {
        let mut origin = context.origin.clone().unwrap_or_else(|| match &context.ear {
            Some(station) => Origin::station(&station.device, true),
            None => Origin::computer(Activator::Button),
        });
        if origin.who.is_none() {
            origin.who = Some(context.principal.name.clone()).filter(|name| !name.is_empty());
        }
        // Whose call it is decides what it may begin: the principal of the call, whatever its phrase said.
        origin.role = context.principal.role;
        origin
    }

    /// `work_start`: a new thing from the whole wish. The limits first (two at once, by voice once in two minutes and
    /// ten a day), then a thing alike of the last half hour is the layer's question, not a new thing: «Поправить … или
    /// новую?» keeps the wish until the answer (ready.rs). A thing without a name is «Новый виджет» until its maker
    /// names it — never the request itself.
    pub fn start(
        &self,
        origin: Origin,
        brief: &str,
        face: Option<Face>,
        title: Option<&str>,
        new: bool,
    ) -> Result<String, Refusal> {
        // What the face did with a phrase «Чутьё»'s `aim` passed it (docs/plans/continuous-talk-b.md, Б5).
        self.aim_acted(&origin, "new", None);
        self.start_work(origin, brief, face, title, new).map(|(_, said)| said)
    }

    /// `start`, with the work it began or queued. A brief may carry a shape's note (shape.rs): the similarity is told
    /// by the person's words. The Workshop builds it itself (builds.rs).
    pub(super) fn start_work(
        &self,
        origin: Origin,
        brief: &str,
        face: Option<Face>,
        title: Option<&str>,
        new: bool,
    ) -> Result<(Work, String), Refusal> {
        let brief = brief.trim();
        if brief.is_empty() {
            return Err(Refusal::NoBrief);
        }
        let title = title.map(str::trim).filter(|title| !title.is_empty());
        let face = face.unwrap_or(Face::Widget);
        let now = now_ms();
        let lang = self.lang_of_origin(&origin);
        if !new {
            // Alike by the names of things, not by the words of the wishes: «сделай» and «красивый» once made a
            // dollar's rate «like» the clock (live 14.11).
            let wanted: HashSet<String> = stems(title.unwrap_or(super::works::brief_of_person(brief)));
            let alike = self
                .works
                .all(Some(&origin.device), None)
                .into_iter()
                .filter(|work| now.saturating_sub(work.updated_at) < SIMILAR_MS && !unnamed(&work.title))
                .find(|work| alike(&stems(&work.title), &wanted));
            if let Some(work) = alike {
                let wish = Pending {
                    text: brief.to_string(),
                    title: title.map(str::to_string),
                    face: Some(face),
                    question: Some(fill(pack::of(lang).work.say.similar, &[("title", &work.title)])),
                    ..Pending::default()
                };
                self.asked.ask_from(&origin, &work.id, Kind::Similar, wish);
                return Err(Refusal::Similar { title: work.title });
            }
        }
        // The limits: ten a day is a refusal; a new one by voice once in two minutes is the queue — a wish is never
        // lost, and no model retells «not now» as «Делаю…» (live 14.11). The places are the Workshop's (builds.rs).
        let wait = match self.works.may_start(&origin, false, now) {
            Ok(()) => None,
            Err(Refused::Enough) => return Err(Refusal::Enough),
            Err(Refused::Busy) => None,
            Err(Refused::TooSoon(wait)) => Some(wait),
        };
        self.executor(WORKSHOP).ok_or_else(|| Refusal::Failed("no workshop here".into()))?;
        let work = self.works.create(NewWork {
            kind: APP,
            face: Some(face),
            executor: WORKSHOP.into(),
            target: None,
            title: title.map(str::to_string).unwrap_or_else(|| pack::of(lang).work.unnamed[face.index()].to_string()),
            brief: brief.to_string(),
            origin,
            again: false,
        });
        let (work, said, started) = self.place_build(work, wait)?;
        if !started {
            return Ok((work, said));
        }
        // Where the thing's device is, when it is not at hand now: before «Делаю», so the question stays last.
        let said = match self.take_note(&work.id) {
            Some(note) => format!("{note} {said}"),
            None => said,
        };
        // «Что-то ещё добавить?» is the device's question: «нет, не надо» answers it, it does not stop the work. The
        // work goes on already: what it asked by itself since is the later question and stays.
        let asked = Pending { question: Some(said.clone()), ..Pending::default() };
        self.asked.ask_begun(work.device(), &work.id, Kind::Extra, asked);
        Ok((work, said))
    }

    /// The work a `thing` names on a device: a label of the block («р3», «[w3]», «3»), a title, or — named not at
    /// all — the thing in focus.
    pub(super) fn find<'a>(&self, at: impl Into<Spot<'a>>, thing: Option<&str>) -> Found {
        self.find_by(at, thing, None)
    }

    /// `find` for a phrase of a channel and an act: a thing named is found by its name; none named — the work the
    /// focus means, of those the act fits (talk/focus.rs, layer 2 of docs/plans/continuous-talk-b9-fixes.md).
    pub(super) fn find_by<'a>(&self, at: impl Into<Spot<'a>>, thing: Option<&str>, act: Option<Act>) -> Found {
        let at = at.into();
        let Spot { device, channel, .. } = at;
        let thing = thing.map(str::trim).filter(|thing| !thing.is_empty());
        let Some(thing) = thing else {
            return match self.meant(at, act) {
                Pick::Near(work) | Pick::Only(work) => Found::One(work),
                Pick::Which(works) => Found::Many(works),
                Pick::None => Found::None,
            };
        };
        let label = thing.trim_start_matches('[').trim_end_matches(']');
        let digits = label.trim_start_matches(|c: char| c.is_alphabetic());
        // A label is a number after one letter at most («р3», «w3», «3»), not a word that ends in one: «haiku2» is a
        // file's name (the hand check of 27.11 took it for work 2).
        let letters = label.chars().count() - digits.chars().count();
        if letters <= 1 && !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
            if let Some(work) = self.works.get(digits) {
                return if work.removed() { Found::Gone(work) } else { Found::One(work) };
            }
        }
        let wanted = stems(thing);
        let mut matched: Vec<Work> = Vec::new();
        let mut gone: Option<Work> = None;
        for work in self.home_works(device) {
            if !alike(&stems(&work.title), &wanted) {
                continue;
            }
            if work.removed() {
                gone.get_or_insert(work);
                continue;
            }
            let work = self.stands_for(work);
            let same = |known: &Work| {
                let one_thing = known.target.is_some() && known.target == work.target;
                known.task == work.task || (one_thing && known.executor == work.executor)
            };
            if !matched.iter().any(same) {
                matched.push(work);
            }
        }
        match matched.len() {
            0 => {}
            1 => return Found::One(matched.remove(0)),
            _ => {
                // The thing being made now is the one meant: «добавь кнопку» named the new «Испанский» while
                // yesterday's namesake stood on the desk, and «Какую: «Испанский: слова дня» или «Испанский: слова
                // дня»?» could not be answered (live 15.11).
                let going: Vec<usize> = (0..matched.len()).filter(|&at| matched[at].going()).collect();
                if let [at] = going.as_slice() {
                    return Found::One(matched.remove(*at));
                }
                // Namesakes: the one talked about last here, else the newest.
                let now = now_ms();
                let mut aged: Vec<(Work, Option<u64>)> = matched
                    .into_iter()
                    .map(|work| {
                        let ago = self.talked_at(device, &work).map(|at| now.saturating_sub(at));
                        (work, ago)
                    })
                    .collect();
                aged.sort_by_key(|(work, ago)| (ago.unwrap_or(u64::MAX), std::cmp::Reverse(work.updated_at)));
                let first = self.works.name_of_task(&aged[0].0);
                if aged.iter().all(|(work, _)| self.works.name_of_task(work) == first) {
                    return Found::One(aged.remove(0).0);
                }
                // Alike by name: the focus's pick of those in the device's context — talked about just now, or the
                // only one there; else the person is asked, three at most (the owner's check 85 of 20.12 listed every
                // old held work, two of them of one name).
                let context: Vec<(Work, Option<u64>)> = aged
                    .iter()
                    .filter(|(_, ago)| ago.is_some_and(|ago| ago <= super::windows::REMEMBERED))
                    .cloned()
                    .collect();
                let pick = if context.is_empty() {
                    Pick::Which(aged)
                } else {
                    sense::pick(context, |(_, ago)| near_of(*ago, channel), |(work, _)| work.going(), |(_, ago)| *ago)
                };
                return match pick.map(|(work, _)| work) {
                    Pick::Near(work) | Pick::Only(work) => Found::One(work),
                    Pick::Which(mut works) => {
                        works.truncate(sense::act::WHICH_MAX);
                        Found::Many(works)
                    }
                    Pick::None => Found::None,
                };
            }
        }
        // An app on the desk or a draft no work of this device names — by its id or its name; else a thing that was
        // there and is gone.
        match self.executor(WORKSHOP).and_then(|executor| executor.thing(thing)) {
            Some(started) => match self.works.of_target(WORKSHOP, &started.target).filter(|work| !work.removed()) {
                Some(work) => Found::One(work),
                None => Found::Thing(WORKSHOP, started),
            },
            None => gone.map_or(Found::None, Found::Gone),
        }
    }

    /// The person's words into a going work: the one way in for every executor and every path — words, a reply on
    /// its card, a phrase while the screen acts (layer 3 of docs/plans/continuous-talk-b9-fixes.md; till 20.12 a screen
    /// work's words went around it, as `touch.added`, and never reached its notes). Its executor takes them for its
    /// doer; the work keeps them as a note for its plan to place (`work.answer` in the course, by `told`). None: the
    /// work does not go, or its run takes no words now.
    pub fn words_into(&self, work: &Work, origin: &Origin, said: &str, shown: &str) -> Option<Work> {
        let executor = self.executor(&work.executor)?;
        // The files of marks are in the marks' own words already (`to_its_agent`).
        let files = if origin.marks.is_some() { Vec::new() } else { self.files_with(origin) };
        let told = super::attach::brief_with(&origin.told(said), &files, pack::of(self.lang_of_origin(origin)));
        if !work.going() || !executor.add(work, &told) {
            return None;
        }
        self.noted(work, origin, shown)
    }

    /// The person's words for a work that waits — for its turn, its time, an agent —: its doer reads them as it begins
    /// (`Work::unread`). None: it does not wait, or its thing is not begun by words.
    fn words_waiting(&self, work: &Work, origin: &Origin, shown: &str) -> Option<Work> {
        let by_words = matches!(work.kind.as_str(), APP | super::works::FOLDER | super::works::SYSTEM);
        if !by_words || !work.state.queued() {
            return None;
        }
        // The files of the phrase stand in its task, as the ones it began with (`attach::brief_with`).
        let files = if origin.marks.is_some() { Vec::new() } else { self.files_with(origin) };
        if !files.is_empty() {
            let pack = pack::of(self.lang_of_origin(origin));
            self.works.update(&work.id, |work| work.brief = super::attach::brief_with(&work.brief, &files, pack));
        }
        self.noted(work, origin, shown)
    }

    pub(super) fn noted(&self, work: &Work, origin: &Origin, shown: &str) -> Option<Work> {
        let note = super::works::note_of(shown, origin.clone(), now_ms());
        let noted = self.works.update(&work.id, |work| work.notes.push(note))?;
        self.told(&noted, "note");
        Some(noted)
    }

    /// The receipt of words added to a going work whose doer reads them only after its turn ends (an agent DuoWave
    /// cannot reach between its steps, М3 of docs/plans/continuous-talk-b9-fixes.md): «{system} прочтёт это после
    /// своего ответа». None: they reach it at its next step, and the receipt is the usual one.
    pub(super) fn read_after(&self, work: &Work, lang: &str) -> Option<String> {
        let executor = self.executor(&work.executor)?;
        if executor.reads_now(work) {
            return None;
        }
        let system = executor.who(work).unwrap_or_default();
        let say = &pack::of(lang).work.say;
        Some(fill(say.noted_after, &[("title", &work.title), ("system", &system)]))
    }

    /// `work_add`: words for the thing in work go to that work («вдогонку»); for a thing that is done — an app on the
    /// desk too — they begin its new version. A built-in app is not changed: the person is asked about a copy.
    pub async fn add(&self, origin: Origin, text: &str, thing: Option<&str>, copy: bool) -> Result<String, Refusal> {
        self.add_saying(origin, text, thing, copy, None).await
    }

    /// The same. `says`: what the model that sent the words there would tell the person of it (`said_taken`).
    pub(super) async fn add_saying(
        &self,
        origin: Origin,
        text: &str,
        thing: Option<&str>,
        copy: bool,
        says: Option<&str>,
    ) -> Result<String, Refusal> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Refusal::NoText);
        }
        let device = origin.device.clone();
        let say = &pack::of(self.lang(&device)).work.say;
        // Words go only to the work they are about (stage 5 of docs/plans/agent-first-decisions.md). Named by none, the
        // work talked about here just now takes them, «вдогонку», and is named (the focus, layer 2 of
        // docs/plans/continuous-talk-b9-fixes.md); several are the person's question which; one talked about longer ago
        // is not taken for granted: the face names it or asks.
        let near = match thing.map(str::trim).filter(|thing| !thing.is_empty()) {
            Some(_) => None,
            None => match self.meant(&origin, Some(crate::sense::Act::Add)) {
                Pick::Near(work) => Some(work.id),
                Pick::Which(works) => return Err(self.which(&origin, &works, "add", Some(text))),
                Pick::Only(_) | Pick::None => {
                    return Err(Refusal::ForModel(super::address::WHICH_WORK.to_string()));
                }
            },
        };
        let thing = near.as_deref().or(thing.map(str::trim).filter(|thing| !thing.is_empty()));
        let (executor_name, target, title, kind) = match self.find(&origin, thing) {
            Found::Many(works) => return Err(self.which(&origin, &works, "add", Some(text))),
            Found::Gone(work) => return Err(self.gone(&origin, &work)),
            Found::None => return Err(Refusal::NoThing),
            Found::One(work) => {
                // What the face did with a phrase «Чутьё»'s `aim` passed it (docs/plans/continuous-talk-b.md, Б5).
                self.aim_acted(&origin, "add", Some(&work));
                // Another's words go into no work unasked, whoever sent them there (docs/plans/voices-apart.md).
                if origin.voice == Some(Voice::Other) {
                    return Err(Refusal::Said(self.ask_meant(&origin, &work, text)));
                }
                let executor =
                    self.executor(&work.executor).ok_or_else(|| Refusal::Failed("its executor is gone".into()))?;
                // Words for a thing in work go to the work going on it: the one named, or a newer version of the same
                // thing already going — another record next to it would be a twin whose end goes nowhere (19.11).
                // An ended work already taken up again goes on in that one: «Продолжить» twice made two (the owner's
                // check of 19.12, works 571 and 572 from 570).
                let going = if work.going() {
                    Some(work.clone())
                } else {
                    work.target.as_deref().and_then(|target| self.works.going_on(&work.executor, target)).or_else(
                        || {
                            self.works
                                .all(None, None)
                                .into_iter()
                                .find(|later| later.going() && later.from_work.as_deref() == Some(work.id.as_str()))
                        },
                    )
                };
                // Words to a work that waits on its own question are that question's answer, as its button's (N49).
                // Marks are none: they are more to do, whatever it asks.
                let answers = origin.marks.is_none();
                let answer = || self.words_answer(&origin, going.as_ref().unwrap_or(&work), text);
                if let Some(said) = answers.then(answer).flatten() {
                    return Ok(said);
                }
                // Words for a work the person held go on with it, with them: its resume note carries them to its doer
                // (fix 3 of the recheck of 21.12: words for the held search were refused, and a new work began instead).
                if going.is_none() && work.state.paused() {
                    let by = super::acts::ActBy::Face;
                    return Box::pin(self.apply(&origin, crate::sense::Act::Correct, &work, text, by)).await;
                }
                let taken = self
                    .words_waiting(&work, &origin, text)
                    .or_else(|| going.and_then(|going| self.words_into(&going, &origin, text, text)));
                if let Some(taken) = taken {
                    return Ok(self.said_taken(&taken, &origin, text, says));
                }
                // A work system that takes no words on the way says so; «следи за этой» is what it can. An agent of
                // its own goes on after the end: a new work, with the earlier talk.
                if work.kind == super::works::SYSTEM {
                    if let Some(went) = self.say_to_session(&work, &origin, text).await {
                        return went.map(|work| fill(say.resumed, &[("title", &work.title)]));
                    }
                    if let Some(said) = self.follow_up(&work, text, text, origin.clone()) {
                        return said.map(|(said, _)| said);
                    }
                    let words = &pack::of(self.lang(&device)).work.system;
                    let system = executor.who(&work).unwrap_or_default();
                    return Ok(fill(words.no_tell, &[("system", &system)]));
                }
                let target = work.target.clone().ok_or_else(|| Refusal::Failed("there is no thing yet".into()))?;
                // A work in a folder goes on as a work in a folder; the rest are the workshop's things.
                let kind = if work.kind == super::works::FOLDER { super::works::FOLDER } else { APP };
                (executor.name(), target, work.title.clone(), kind)
            }
            Found::Thing(executor, started) => (executor, started.target, started.title, APP),
        };
        let executor = self.executor(executor_name).ok_or_else(|| Refusal::Failed("its executor is gone".into()))?;
        let opened = match executor.open(&target, copy).await {
            Ok(opened) => opened,
            Err(Closed::BuiltIn(title)) => {
                // «Сделать свою копию?» keeps the change until the answer (ready.rs).
                let refusal = Refusal::BuiltIn(title);
                let change = Pending {
                    text: text.to_string(),
                    thing: thing.map(str::to_string),
                    question: Some(refusal.for_person(pack::of(self.lang(&device)))),
                    ..Pending::default()
                };
                self.asked.ask_from(&origin, "", Kind::Copy, change);
                return Err(refusal);
            }
            Err(Closed::Failed(why)) => return Err(Refusal::Failed(why)),
        };
        // A new version in a folder waits in the queue when one goes on (a version is never held by the two
        // minutes); a thing's waits for the Workshop's place as a new build does (builds.rs).
        let busy = kind != APP && self.works.may_start_kind(kind, &origin, true, now_ms()).is_err();
        let face = self.works.of_target(executor_name, &opened.target).and_then(|work| work.face);
        let work = self.works.create(NewWork {
            kind,
            face,
            executor: executor_name.to_string(),
            target: Some(opened.target.clone()),
            title: if opened.title.is_empty() { title } else { opened.title },
            brief: text.to_string(),
            origin,
            again: true,
        });
        self.supersede(&work);
        if busy {
            self.enqueue(&work, None);
            return Ok(self.said_waiting(&work, None, self.lang(&device)));
        }
        let work = if kind == APP {
            let (work, said, started) = self.place_build(work, None)?;
            if !started {
                return Ok(said);
            }
            work
        } else {
            self.launch(work)?
        };
        tracing::info!(target: "talk", "work {}: a new version of {}", work.id, opened.target);
        if kind == super::works::FOLDER {
            let words = &pack::of(self.lang(&device)).work.folder;
            return Ok(fill(words.again, &[("title", &work.title)]));
        }
        let version = self.version_of(&work).to_string();
        Ok(fill(say.again, &[("title", &work.title), ("version", &version)]))
    }

    /// `add` from a door with no request in the journal (a work's page, a draft's chat): the person's words and the
    /// answer stand in the talk of the work's task.
    pub async fn add_written(&self, origin: Origin, work: &Work, text: &str) -> Result<String, Refusal> {
        let since = now_ms();
        let said = self.add(origin.clone(), text, Some(&work.id), false).await?;
        let next = self.touched_since(&origin, since).filter(|id| *id != work.id);
        let next = next.and_then(|id| self.works.get(&id));
        if let Some(chat) = self.chat() {
            chat.card_reply(&origin, work, text.trim(), &said, next.as_ref());
        }
        Ok(said)
    }

    /// Puts a work's thing where the person said, by its keeper: an agent's draft is the Workshop's (stage 3).
    async fn put_thing(
        &self,
        work: &Work,
        end: End,
        by: super::executor::ByVoice,
    ) -> Result<super::executor::Put, Refusal> {
        let (executor, work) = self.keeper(work).ok_or_else(|| Refusal::Failed("its executor is gone".into()))?;
        executor.put(&work, end, by).await.map_err(Refusal::Failed)
    }

    /// `show` of a done work, or of a thing shown as it is (layer 8 of docs/plans/continuous-talk-b9-fixes.md): a draft
    /// of the Workshop is tried on and a work system's work opened in its own window, as before (the hand check of
    /// 27.11); any other work gives what it came to as the home keeps it (`result_line`). Only with nothing kept, the
    /// executor's own word: a work system that cannot show its works from here says so (check 84 of 20.12 got it for
    /// an agent's recipes the home had).
    async fn show(
        &self,
        work: &Work,
        executor: &dyn super::executor::Executor,
        by: super::executor::ByVoice,
        say: &pack::SayWords,
    ) -> Result<String, Refusal> {
        let as_it_is = shown_as_it_is(work, executor);
        if !as_it_is {
            if let Some(line) = self.result_line(work).await {
                return Ok(line);
            }
        }
        Ok(match self.put_thing(work, End::Fitting, by).await? {
            super::executor::Put::Shown { open: true } => say.shown.to_string(),
            // «Открой» on a work system's work (the hand check of 27.11: it said «Плитка ждёт на столе»).
            super::executor::Put::InSystem { system } => fill(say.opened_in, &[("system", &system)]),
            super::executor::Put::NoOpen { system } => fill(say.no_open, &[("system", &system)]),
            // No thing of the desk, and none of its result kept: nothing more was said of it.
            _ if !as_it_is => say.no_details.to_string(),
            _ => say.tile_waits.to_string(),
        })
    }

    /// A work not going, asked about: a finished one tells what came of it, in short, with the rest in the chat — at any
    /// hour, since it was asked now (docs/plans/voiced-results.md, rule 5; it was only «…: готово.»); any other, and one
    /// with nothing kept, where it stands (`state_line`).
    pub(super) async fn stands_line(&self, origin: &Origin, work: &Work, name: &str, say: &pack::SayWords) -> String {
        // A question it waits on is still its state.
        let asks = work.question.as_ref().is_some_and(waits_on_person);
        let result = if done(work) && !asks { self.result_line(work).await } else { None };
        let Some(line) = result else { return state_line(work, name, say) };
        // Heard as the answer, it is not told once more: a «Готово» still waiting to be said goes (rule 2).
        if origin.via == super::origin::Via::Voice && work.said_at.is_none() {
            if let Some(work) = self.works.update(&work.id, |work| work.said_at = Some(now_ms())) {
                self.told(&work, "said");
            }
        }
        line
    }

    /// What a done work came to, as the home keeps it (layer 8 of docs/plans/continuous-talk-b9-fixes.md): its name
    /// and its retelling in the work's language (the gate of `retold.rs`), else its card's spoken words, with the
    /// panel's pointer when the panel shows more: its card, the answer as it came, a file it made. With none of its
    /// words kept, or none in the work's language, its name and the pointer. None when the home keeps nothing of it.
    pub(super) async fn result_line(&self, work: &Work) -> Option<String> {
        let pack = pack::of(self.lang_of_work(work));
        let result = work.result.as_ref();
        let kept = |text: Option<&str>| text.map(str::trim).filter(|text| !text.is_empty()).map(str::to_string);
        let told = [
            kept(result.and_then(|result| result.summary.as_deref())),
            kept(work.card.as_ref().map(|card| card.spoken.as_str())),
        ];
        let mut words = None;
        for text in told.into_iter().flatten() {
            words = self.in_work_language(work, super::retold::Outside::End, &text).await;
            if words.is_some() {
                break;
            }
        }
        let more = work.card.is_some()
            || kept(result.and_then(|result| result.data.as_deref())).is_some()
            || work.made.iter().any(|thing| thing.kind == super::works::made::FILE);
        let pointer = if more { pack.work.background.in_panel } else { "" };
        match words {
            Some(words) => {
                // Words that begin with the title are not given it again (28.12: «3 фильма на вечер: 3 фильма на
                // вечер…»).
                let head = if begins_with(&words, &work.title) {
                    words.trim().to_string()
                } else {
                    fill(pack.work.say.result, &[("title", work.title.as_str()), ("result", words.trim())])
                };
                Some(pack::line(&head, &[pointer]))
            }
            None if more => Some(super::ready::done_line(
                &pack.work.background,
                super::ready::Head::Done,
                Some(&work.title),
                None,
                super::ready::Pointer::Panel,
            )),
            None => None,
        }
    }

    /// The question about a thing that is gone — make it again? — the layer's own: its wish waits for the answer.
    pub(super) fn gone(&self, origin: &Origin, work: &Work) -> Refusal {
        let refusal = Refusal::Gone { title: work.title.clone() };
        let wish = Pending {
            text: work.brief.clone(),
            title: Some(work.title.clone()),
            face: work.face,
            question: Some(refusal.for_person(pack::of(self.lang_of_origin(origin)))),
            ..Pending::default()
        };
        self.asked.ask_from(origin, &work.id, Kind::Remake, wish);
        refusal
    }

    /// «Это к «…»?» about words not surely said for the work: they wait for the answer. The question, as it is said:
    /// not in the language of those words, which may be a noise (31.12: «Sir.» was asked about in English).
    pub(super) fn ask_meant(&self, origin: &Origin, work: &Work, text: &str) -> String {
        let say = &pack::of(self.works.sure_lang(&origin.device)).work.say;
        let question = fill(say.meant, &[("title", &self.works.name_of_task(work))]);
        let waits = Pending { text: text.trim().to_string(), question: Some(question.clone()), ..Pending::default() };
        self.asked.ask_from(origin, &work.id, Kind::Meant, waits);
        question
    }

    /// The question which of these things — the layer's own: the action waits for the answer («первая», «вторая»,
    /// «последняя», or the reader's reading), as «Поправить … или новую?» does.
    pub(super) fn which(&self, origin: &Origin, works: &[Work], act: &str, text: Option<&str>) -> Refusal {
        // Three at most, the focus's order: the one talked about last first (layer 2 of
        // docs/plans/continuous-talk-b9-fixes.md).
        let works = &works[..works.len().min(sense::act::WHICH_MAX)];
        self.aim_asked(origin.lane());
        let pack = pack::of(self.lang_of_origin(origin));
        // Each by its task's name, as the person sees it in «Задачи».
        let named: Vec<(String, u64)> =
            works.iter().map(|work| (self.works.name_of_task(work), work.started_at)).collect();
        let names = told_apart(&named);
        let refusal = Refusal::Which(
            works
                .iter()
                .zip(names.clone())
                .map(|(work, title)| (title, format!("{}{}", pack.work.label, work.id)))
                .collect(),
        );
        let waits = Pending {
            text: text.unwrap_or_default().to_string(),
            act: Some(act.to_string()),
            choices: works.iter().map(|work| work.id.clone()).collect(),
            names,
            question: Some(refusal.for_person(pack)),
            ..Pending::default()
        };
        self.asked.ask_from(origin, "", Kind::Which, waits);
        refusal
    }

    /// `work_do`: how it goes, what was done, try it on, the desk, the drafts, stop; hold, go on, cancel through
    /// «записи работ» (`apply`, docs/plans/continuous-talk-b9.md, step 1). The face's.
    pub async fn act(&self, origin: &Origin, action: &str, thing: Option<&str>) -> Result<String, Refusal> {
        self.act_by(origin, action, thing, super::acts::ActBy::Face).await
    }

    /// An act by a button of a card or a row (the chat, «Сейчас», «Работы»): `stop` ends the work, `resume` goes on
    /// with a held one, any other is `act`'s; the act is written as the button's (rule 4 of Б9; 20.12, check 82: «Стоп»
    /// on a held work's card ended it and wrote nothing).
    pub async fn act_by_button(&self, origin: &Origin, action: &str, id: &str) -> Result<String, Refusal> {
        let before = self.works.get(id);
        let said = self.act_by(origin, action, Some(id), super::acts::ActBy::Button).await;
        if action == "stop" {
            if let Some(before) = &before {
                self.button_acted(origin, before, crate::sense::Act::Cancel);
            }
        }
        said
    }

    /// `act`, decided by `by`: the words of the rules and of «Чутьё» act through it too.
    pub async fn act_by(
        &self,
        origin: &Origin,
        action: &str,
        thing: Option<&str>,
        by: super::acts::ActBy,
    ) -> Result<String, Refusal> {
        let device = origin.device.as_str();
        let say = &pack::of(self.lang(device)).work.say;
        // None named: the work the focus means, of those the act fits (talk/focus.rs); «как там» with none going or
        // held is about the thing just made, an ended work of the context.
        let fits = match action {
            "pause" => Some(Act::Pause),
            "resume" => Some(Act::Resume),
            "stop" | "cancel" => Some(Act::Cancel),
            "status" => Some(Act::Status),
            _ => None,
        };
        let found = match self.find_by(origin, thing, fits) {
            Found::None if fits == Some(Act::Status) => self.find_by(origin, thing, None),
            // A stop with nothing going ends the work held just now (fix 8 of the recheck of 21.12), as «Чутьё»'s
            // words do (`Moment::act_of`): never one held longer ago.
            Found::None if fits == Some(Act::Pause) && thing.is_none() => match self.meant(origin, Some(Act::Resume)) {
                Pick::Near(work) => Found::One(work),
                _ => Found::None,
            },
            found => found,
        };
        let work = match found {
            Found::One(work) => work,
            Found::Many(works) => return Err(self.which(origin, &works, action, None)),
            Found::Gone(work) => return Err(self.gone(origin, &work)),
            Found::None if action == "status" && thing.is_none() => return Ok(say.nothing.to_string()),
            Found::None | Found::Thing(..) => return Err(Refusal::NoThing),
        };
        // What the face did with a phrase «Чутьё»'s `act` passed it (Б5, Б9), named as the acts are: a hold, a resume,
        // a cancel (an old `stop` called here ends the work: a cancel), a status; the rest is the face's own.
        match action {
            "pause" => self.aim_acted(origin, "pause", Some(&work)),
            "resume" => self.aim_acted(origin, "resume", Some(&work)),
            "stop" | "cancel" => self.aim_acted(origin, "cancel", Some(&work)),
            "status" | "details" => self.aim_acted(origin, "status", Some(&work)),
            _ => {}
        }
        // Hold, go on, cancel: the one path, checked against the work's state (rule 1 of Б9).
        if let Some(act) = crate::sense::Act::parse(action).filter(|act| {
            matches!(act, crate::sense::Act::Pause | crate::sense::Act::Resume | crate::sense::Act::Cancel)
        }) {
            return self.apply(origin, act, &work, "", by).await;
        }
        self.act_on_work(origin, action, work).await
    }

    /// Makes a project, asked for in words (item 72 of docs/plans/task-threads-fixes.md): the task of the work `thing`
    /// names becomes one, as by the button «Сделать проектом»; none named — the task the words were said in, else a new
    /// empty project called `title`, else the work talked about here.
    pub async fn make_project(
        &self,
        origin: &Origin,
        thing: Option<&str>,
        title: Option<&str>,
    ) -> Result<String, Refusal> {
        let device = origin.device.as_str();
        let pack = pack::of(self.lang(device));
        let given = |value: Option<&str>| value.map(str::trim).filter(|value| !value.is_empty()).map(str::to_string);
        let (thing, title) = (given(thing), given(title));
        let chat = self.chat().ok_or(Refusal::NoThing)?;
        if thing.is_none() && title.is_some() && origin.task.is_none() {
            return Ok(chat.create_by_voice(origin, title.as_deref(), pack));
        }
        let work = match self.find_by(origin, thing.as_deref(), None) {
            Found::One(work) => work,
            Found::Many(works) => return Err(self.which(origin, &works, MAKE_PROJECT, title.as_deref())),
            Found::Gone(work) => return Err(self.gone(origin, &work)),
            Found::None if thing.is_none() => return Ok(chat.create_by_voice(origin, title.as_deref(), pack)),
            Found::None | Found::Thing(..) => return Err(Refusal::NoThing),
        };
        let (project, made) =
            chat.project_of_work(&work.id, title.as_deref(), None).map_err(|error| Refusal::Said(error.message))?;
        self.acted_on(device, &work.id);
        let waits = made && chat.files_wait(&work.task);
        let words = async {
            match (made, waits) {
                (false, _) => crate::tr!(works::this_task_is),
                (true, false) => crate::tr!(works::task_became_project, title = project.title),
                (true, true) => format!(
                    "{} {}",
                    crate::tr!(works::task_became_project, title = project.title),
                    crate::tr!(works::task_files_follow)
                ),
            }
        };
        Ok(crate::locale::with_language(Some(pack.language.to_string()), words).await)
    }

    /// `act` on a found work, past the one path: the console's own actions, and «stop» as the end it always was.
    pub(super) async fn act_on_work(&self, origin: &Origin, action: &str, work: Work) -> Result<String, Refusal> {
        let device = origin.device.as_str();
        let say = &pack::of(self.lang(device)).work.say;
        let executor = self.executor(&work.executor).ok_or_else(|| Refusal::Failed("its executor is gone".into()))?;
        let title = self.works.name_of_task(&work);
        // Talked about: the thing stays in focus, and the history keeps its line for this phrase.
        self.works.update(&work.id, |_| {});
        self.acted_on(device, &work.id);
        let by = super::executor::ByVoice { device: device.to_string(), who: origin.who.clone(), home: origin.home };
        // «Покажи», «где они?» (layer 8 of docs/plans/continuous-talk-b9-fixes.md): the home's own copy first. A work
        // not done whose thing is not shown as it is says where it stands, as «как там» does.
        let action = match action {
            "show" if !shown_as_it_is(&work, executor.as_ref()) && !done(&work) => "status",
            action => action,
        };
        Ok(match action {
            // A work in a folder: its line from the agent's journal — «В работе шесть минут: правит `form.ts`».
            "status" if work.going() && work.kind == super::works::FOLDER => {
                let since = say.duration(now_ms().saturating_sub(work.started_at));
                let words = &pack::of(self.lang(device)).work.folder;
                let doing = executor.details(&work).unwrap_or_else(|| words.begins.to_string());
                let line = fill(say.working, &[("since", &since), ("doing", &doing)]);
                // A plan's limit or its budget holds it: its question asked here, «подожди», «добавь» or «стоп» answers it.
                let holds = |question: &&super::works::Question| {
                    matches!(question.kind, Some(Kind::Wait | Kind::Budget | Kind::Signin))
                };
                match work.question.as_ref().filter(holds) {
                    Some(question) => {
                        let ask = question.text.rsplit_once(": ").map_or(question.text.as_str(), |(_, ask)| ask);
                        self.ask_aloud(&work, device, false);
                        format!("{line} {}", capitalized(ask))
                    }
                    None => line,
                }
            }
            "status"
                if work.going()
                    && matches!(
                        work.kind.as_str(),
                        super::works::TOOL | super::works::TASK | super::works::SYSTEM | super::works::TOUCH
                    ) =>
            {
                let words = &pack::of(self.lang(device)).work.background;
                let since = say.duration(now_ms().saturating_sub(work.started_at));
                let step = executor.details(&work).unwrap_or_else(|| words.waiting_answer.to_string());
                let line = fill(words.working, &[("title", &title), ("since", &since), ("step", &step)]);
                // A work system's question holds it: asked here, «да» or «нет» answers it.
                match work
                    .question
                    .as_ref()
                    .filter(|question| matches!(question.kind, Some(Kind::Permission | Kind::Question)))
                {
                    Some(question) => {
                        self.ask_aloud(&work, device, false);
                        format!("{line} {}", question.voice())
                    }
                    None => line,
                }
            }
            "status" if work.going() => {
                let since = say.duration(now_ms().saturating_sub(work.started_at));
                let doing = executor.status(&work).unwrap_or(Doing::Thinking);
                let pack = pack::of(self.lang(device));
                fill(say.working, &[("since", &since), ("doing", super::now::doing_words(pack, doing))])
            }
            "status" => self.stands_line(origin, &work, &title, say).await,
            "details" => executor.details(&work).unwrap_or_else(|| say.no_details.to_string()),
            "show" => self.show(&work, executor.as_ref(), by, say).await?,
            "park" => {
                self.put_thing(&work, End::Parked, by).await?;
                say.parked.to_string()
            }
            "desk" => self.desk(origin, &work).await?,
            // A held one ends here, and its executor lets go of what it kept to go on (docs/plans/continuous-talk-b9.md).
            "stop" if work.state.paused() => {
                let who = origin.who.as_deref().map(crate::course::person);
                self.end_held(&work, &who.unwrap_or_else(|| crate::course::HOUSEHOLD.into()));
                fill(say.stopped, &[("title", &title)])
            }
            // Its run is over and only its question waits: the question is let go (finding 61 of the hand checks of 28.12).
            "stop" if work.ended() && TalkLayer::waits_for_person(&work) => {
                let who = origin.who.as_deref().map(crate::course::person);
                self.let_question_go(&work, &who.unwrap_or_else(|| crate::course::HOUSEHOLD.into()));
                fill(say.stopped, &[("title", &title)])
            }
            // Off the queue: it never began.
            "stop" if work.state.queued() => {
                if let Some(work) = self.works.update(&work.id, |work| work.state = WorkState::Stopped) {
                    self.told(&work, "stopped");
                }
                fill(say.stopped, &[("title", &title)])
            }
            // A work system's work: its own word on the stop is waited for, and a refusal said as it is.
            "stop" if work.kind == super::works::SYSTEM && work.going() => {
                let words = &pack::of(self.lang(device)).work.system;
                let who = executor.who(&work).unwrap_or_default();
                let refused = match executor.stop_waiting(&work).await {
                    // Taken at its next step: until then it goes. A question that waited was answered with the stop.
                    Ok(true) if work.question.is_none() && executor.stops_next(&work) => {
                        return Ok(fill(say.stops_next, &[("title", &title)]));
                    }
                    Ok(true) => return Ok(fill(say.stopped, &[("title", &title)])),
                    // It ended by itself before its system named it.
                    Ok(false) if self.works.get(&work.id).is_none_or(|work| work.ended()) => {
                        return Ok(fill(say.not_going, &[("title", &title)]));
                    }
                    Ok(false) => fill(words.no_stop, &[("system", &who)]),
                    Err(why) => fill(
                        words.not_stopped,
                        &[("system", &who), ("title", &title), ("why", &why.chars().take(160).collect::<String>())],
                    ),
                };
                return Err(Refusal::Said(refused));
            }
            "stop" if executor.stop(&work) => fill(say.stopped, &[("title", &title)]),
            // A work system's work it cannot stop from here: the system's own window can.
            "stop" if work.kind == super::works::SYSTEM && work.going() => {
                let words = &pack::of(self.lang(device)).work.system;
                let who = executor.who(&work).unwrap_or_default();
                return Err(Refusal::Said(fill(words.no_stop, &[("system", &who)])));
            }
            // Going in its record, while its executor is at nothing on it: its run ended and the end never reached
            // the record (19.11: «уже не в работе», and the work still «идёт»). The person's «Остановить» ends it here.
            "stop" if work.going() => {
                if let Some(work) = self.works.update(&work.id, |work| work.state = WorkState::Stopped) {
                    tracing::info!(target: "talk", "work {}: stopped, its executor was at nothing on it", work.id);
                    self.run_queue();
                    self.told(&work, "stopped");
                }
                fill(say.stopped, &[("title", &title)])
            }
            // A work in a folder that ended — cut by a restart, stopped, not finished — goes on in the agent's session.
            "continue" if work.kind == super::works::FOLDER && !work.going() && !work.state.queued() => {
                let words = &pack::of(self.lang(device)).work.folder;
                let label = format!("{}{}", pack::of(self.lang(device)).work.label, work.id);
                return self.add(origin.clone(), words.resume_prompt, Some(&label), false).await;
            }
            "stop" => fill(say.not_going, &[("title", &title)]),
            // «Выполнено» in any words (docs/plans/task-threads.md, section 16).
            "checked" => {
                let who = origin.who.clone().unwrap_or_else(|| super::threads::HOUSEHOLD.into());
                let by = origin.who.as_deref().map(crate::course::person);
                let by = by.unwrap_or_else(|| crate::course::HOUSEHOLD.into());
                let passed = self.check_task(&work.task, true, &who, &by);
                let words = async {
                    match passed {
                        true => crate::tr!(works::task_is_checked, title = title),
                        false => crate::tr!(works::nothing_to_check, title = title),
                    }
                };
                crate::locale::with_language(Some(pack::of(self.lang(device)).language.to_string()), words).await
            }
            // «Следи за этой» / «не следи»: a work begun outside is said aloud like ours, or quiet again (D1).
            "watch" | "unwatch" => {
                let watched = action == "watch";
                if let Some(work) = self.works.update(&work.id, |work| work.watched = watched) {
                    self.told(&work, "watch");
                }
                let words = &pack::of(self.lang(device)).work.system;
                fill(if watched { words.watched } else { words.unwatched }, &[("title", &title)])
            }
            _ => return Err(Refusal::UnknownAction),
        })
    }
}

/// A phrase's part as the beginning of one: its first letter capital.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// `work_start` for a one-time look: nothing is made, the model shows it with `show_card` (the model's words).
pub const CARD_NOT_STARTED: &str = "Not started: this is a one-time look. Show it in the chat with show_card.";

/// A ref the face made up or took from another home.
const NO_THING: &str = "Look for it with find, or ask which thing they mean. Never guess.";

/// The connector that gives the brain the works' tools.
pub struct TalkConnector {
    layer: Weak<TalkLayer>,
}

impl TalkConnector {
    pub fn new(layer: &Arc<TalkLayer>) -> TalkConnector {
        TalkConnector { layer: Arc::downgrade(layer) }
    }
}

fn text<'a>(input: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

/// The files the task needs, which do not go with it by themselves (docs/plans/chat-attach.md, section 9).
const FILES: &str = "Names of this chat's files it is done with; none if it is about something else.";

/// Which thing the words are about, when none is open (docs/plans/file-marks.md, section 6).
const ABOUT: &str = "The made thing meant: its ref, `results:r-…`. Two fit: ask which first.";

/// The face's one starter (docs/plans/agent-first.md, §1, `to_agent`): the task goes to the home's agent by the
/// one hand-over. The face begins no work itself: no folder, no thing, no builder of its own. The brief is the person's
/// words, the rest goes in fields beside it (stage 2 of docs/plans/agent-first-decisions.md, finding 27 of the hand
/// check of 09.12: the brief went in Russian, with «в интернете» and «на столе» nobody said). Words heard by ear go in
/// set right, and the work's name is the face's own (`title`): never the misheard words (the hand check of 11.12, V2,
/// V3).
pub fn start_tool() -> LlmTool {
    LlmTool {
        name: "work_start".into(),
        description: "Give the home's agent a task none of your tools does: many steps, the web, files, a \
                      computer, a new thing to make. In their language; nothing translated or added. Other \
                      fields only when said. Its answer is spoken as is."
            .into(),
        parameters: object(
            json!({
                "brief": { "type": "string", "description": "All they asked, misheard words set right." },
                "says": { "type": "string", "description": "Said at once: the matter, short; no promise, no agent." },
                "title": { "type": "string", "description": "Short name, not an order." },
                "agent": { "type": "string", "description": "The agent named." },
                "when": { "type": "string", "description": "When to begin." },
                "show": { "type": "string", "enum": SHOWS, "description": "Where." },
                "continues": { "type": "string", "description": "The work it goes on («[р3]»), or `new`." },
                "folder": { "type": "string", "description": "The folder named." },
                "files": { "type": "array", "items": { "type": "string" }, "description": FILES },
                "about": { "type": "string", "description": ABOUT },
                "offer": { "type": "string", "description": "Only offer it: what to say." }
            }),
            &["brief", "says"],
        ),
    }
}

/// The same with what the agent may make of an answer here: the kinds switched on, a few words each.
fn start_tool_with(answers: &[super::layer::QuickAnswer]) -> LlmTool {
    let mut tool = start_tool();
    let ours = [super::layer::MEDIA, super::layer::CARD];
    let made = answers.iter().filter(|answer| answer.on && !ours.contains(&answer.kind.as_str()));
    let made: Vec<&str> = made.map(|answer| answer.words.as_str()).collect();
    if !made.is_empty() {
        tool.description.push_str(&format!(" It makes {}.", made.join(", ")));
    }
    tool
}

pub fn add_tool() -> LlmTool {
    LlmTool {
        name: "work_add".into(),
        description: "Add to or change a thing: one being made, in its work — never start over; one ready or on \
                      the desk, as a new version — never a new thing."
            .into(),
        parameters: object(
            json!({
                "text": { "type": "string", "description": "The change as said." },
                "work": { "type": "string", "description": "Label («[р3]») or name." },
                "files": { "type": "array", "items": { "type": "string" }, "description": "As in work_start." },
                "about": { "type": "string", "description": "As in work_start." },
                "copy": { "type": "boolean", "description": "Agreed to copy a built-in app." }
            }),
            &["text", "work"],
        ),
    }
}

pub fn do_tool() -> LlmTool {
    LlmTool {
        name: "work_do".into(),
        description: "Act on a work or thing. pause: any stop, it holds; cancel: it ends; park: to drafts; \
                      checked: accepted as done."
            .into(),
        parameters: object(
            json!({
                "action": {
                    "type": "string",
                    "enum": ["status", "details", "show", "desk", "park", "pause", "resume", "cancel", "checked"]
                },
                "thing": { "type": "string", "description": "Label («[р3]») or name; none: the last." }
            }),
            &["action"],
        ),
    }
}

/// The act of `make_project` while «какую?» waits for its answer.
pub(super) const MAKE_PROJECT: &str = "project";

/// A project asked for in any words: of a task, or a new one (`make_project`).
pub fn project_tool() -> LlmTool {
    LlmTool {
        name: "project_make".into(),
        description:
            "Make a project, only when they ask for one. Of a work: it goes in whole, with its talk and files. \
                      Or a new empty one, by its title."
                .into(),
        parameters: object(
            json!({
                "work": { "type": "string", "description": "The work it is made of: its label («[р3]») or name." },
                "title": { "type": "string", "description": "The project's name, when they gave one." }
            }),
            &[],
        ),
    }
}

/// A work opened whole for the face (stage 4 of docs/plans/agent-first-decisions.md): the picture names the results
/// said lately; this gives one's card, result and things in full, for the face to answer from.
pub fn open_tool() -> LlmTool {
    LlmTool {
        name: "work_open".into(),
        description: "A work whole, by «[р3]» or 3: result, card, things made.".into(),
        parameters: object(json!({ "work": { "type": "string" } }), &["work"]),
    }
}

/// «Разговор» on this device (docs/plans/continuous-talk-b.md, Б2): after each answer it listens on with no key, until
/// a minute of quiet or «хватит».
pub fn talk_tool() -> LlmTool {
    LlmTool {
        name: "talk_mode".into(),
        description:
            "Keep listening after your answers on this device, with no key (on), or stop listening (off). On when the \
                      person wants a conversation of several turns in any words: to chat, talk things over, discuss, \
                      argue, think aloud, be listened to longer. Not for one question. Off when they end it: it is \
                      the call they ask to hang up or drop."
                .into(),
        parameters: object(json!({ "on": { "type": "boolean" } }), &["on"]),
    }
}

/// What `talk_mode` tells the face where it cannot act: the device has no talk of ours, or the phrase was typed.
pub const NO_TALK_HERE: &str = "Nothing was done: «Разговор» is a voice talk on the computer or a phone, and this \
                                phrase was typed or came from another device. Tell them in your own words.";

/// What a works tool tells the face when no work fits: not a line for the person, a result to go on from.
pub const NOTHING_TO_ACT: &str =
    "Nothing was done: no work of DuoWave's is going or was talked about lately that fits. \
                                  If the person means another thing of the home — a timer or reminder of this \
                                  conversation, a device, an app — find it in your picture or with its own tools and \
                                  act there; else tell them in your own words that there is nothing to act on.";

/// What `work_open` says of a work there is not.
pub const NO_WORK: &str = "No work by this id: it is gone, or there was none. Older talk is found with `find`.";

impl Connector for TalkConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "talk".into(),
            // Not listed: the works are the talk's own; the kind is only a label.
            kind: ConnectorKind::Agent,
            title: crate::tr!(services::works),
            description: crate::tr!(services::what_is_being),
            cloud: false,
            env: Vec::new(),
            capabilities: Some(vec![CapabilityName::Plugins]),
            setup: None,
        }
    }

    fn listed(&self) -> bool {
        false
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async move { ConnectorStatus::ready(crate::tr!(services::on_3)) })
    }

    fn tools(&self) -> Vec<ToolContribution> {
        let Some(home) = self.layer.upgrade() else { return Vec::new() };
        // Every answer — a refusal too — is the layer's phrase, said as it is: the model has nothing to retell, so it
        // cannot turn «not now» into «Делаю…» (docs/plans/audio-interface.md, «Доводка после проверки руками 14.11»).
        type Run = fn(Arc<TalkLayer>, Map<String, Value>, Origin) -> BoxFuture<'static, Result<String, Refusal>>;
        let tool = |tool: LlmTool, run: Run| {
            let (layer, kept_layer) = (self.layer.clone(), self.layer.clone());
            ToolContribution {
                line: None,
                app: None,
                tool,
                permission: use_of(CapabilityName::Plugins),
                run: Arc::new(move |input: Map<String, Value>, context: ToolContext| {
                    let layer = layer.clone();
                    async move {
                        let layer = layer.upgrade().ok_or_else(|| anyhow::anyhow!("the talk layer is gone"))?;
                        let mut origin = TalkLayer::origin_of(&context);
                        let pack = pack::of(layer.lang(&origin.device));
                        // The thing the face says is meant, when the person has none open and marked none.
                        if let Some(named) = text(&input, "about").filter(|_| origin.things().next().is_none()) {
                            match layer.about_named(&context.principal, named) {
                                Some(about) => origin.about = Some(about),
                                None => {
                                    let words = format!("There is no `{named}` for this person. {NO_THING}");
                                    return Err(crate::dialog::connectors::ModelWords(words).into());
                                }
                            }
                        }
                        // The files the task is done with: they go with this phrase wherever it is given.
                        let files = input.get("files").and_then(Value::as_array).into_iter().flatten();
                        let files: Vec<String> = files.filter_map(Value::as_str).map(str::to_string).collect();
                        let unknown = layer.named_with(&origin, &files);
                        if !unknown.is_empty() {
                            let words = format!("There is no file {} in this chat. {NO_THING}", unknown.join(", "));
                            return Err(crate::dialog::connectors::ModelWords(words).into());
                        }
                        // A refusal is said as it is too, and the turn's receipt of the call is `err` (stage 6 of
                        // docs/plans/agent-first-decisions.md).
                        match run(layer, input, origin).await {
                            Ok(said) => Ok(said),
                            Err(Refusal::ForModel(words)) => Err(crate::dialog::connectors::ModelWords(words).into()),
                            // Nothing among the works to act on is no answer to the person: the face goes on with it,
                            // and the phrase may be about the home's other things (the hand check of 11.12, finding 31).
                            Err(Refusal::NoThing) => {
                                Err(crate::dialog::connectors::ModelWords(NOTHING_TO_ACT.to_string()).into())
                            }
                            Err(refusal) => {
                                Err(crate::dialog::connectors::PersonWords(refusal.for_person(pack)).into())
                            }
                        }
                    }
                    .boxed()
                }),
                read_only: false,
                plays: false,
                outside: false,
                spoken: true,
                kept: Some(Arc::new(move |context: &ToolContext, since: u64| {
                    kept_layer.upgrade()?.fact_since(&TalkLayer::origin_of(context).device, since)
                })),
            }
        };
        vec![
            tool(start_tool_with(&home.quick_answers()), |layer, input, origin| {
                async move {
                    // «Чутьё» on the same phrase first (docs/plans/agent-first.md, §3): handed already, its line.
                    match layer.beside(&origin).await {
                        super::Beside::Handed { said, .. } => return Ok(said),
                        // `think`: the turn's own gate stops the fast round, and on the smart one it hands over.
                        super::Beside::Think | super::Beside::Free => {}
                    }
                    // «Ответить быстро» gave this phrase back to the face: it is answered here, not handed again.
                    if layer.quick_on(origin.lane()) {
                        return Err(Refusal::ForModel(QUICK.to_string()));
                    }
                    let task = text(&input, "brief").unwrap_or_default().to_string();
                    // Only offered (stage 5 of docs/plans/agent-first-decisions.md): kept with its time, said as is.
                    if let Some(offer) = text(&input, "offer") {
                        layer.offered(&origin, offer, &task, text(&input, "continues"));
                        return Ok(offer.to_string());
                    }
                    // A bare yes to nothing starts nothing: no offer or question waited for it.
                    let phrase = layer.works().phrase_of(&origin).unwrap_or_else(|| task.clone());
                    if layer.asked.mark_of(&origin.device, &phrase).agrees_to_nothing() {
                        layer.picked(&origin, &phrase, super::address::Pick::nowhere("face", "nothing_open"));
                        return Err(Refusal::ForModel(super::address::NOTHING_OPEN.to_string()));
                    }
                    // The agent named, or the one the phrase asks, is a program turned off (turned_off.rs): the person
                    // decides who does it.
                    let off = layer.systems().and_then(|systems| {
                        let named = text(&input, "agent").and_then(|agent| systems.off_named(agent));
                        named.or_else(|| systems.off_asked(&phrase).map(|asked| asked.off))
                    });
                    if let Some(asked) = off.and_then(|off| layer.ask_without(&origin, &off, Some(&task))) {
                        return Ok(asked);
                    }
                    let named = text(&input, "agent").and_then(|agent| layer.agent_id_named(agent));
                    let why = if named.is_some() { super::handover::Why::Named } else { super::handover::Why::Face };
                    let field = |key: &str| text(&input, key).map(str::to_string);
                    let continues = field("continues");
                    // The task it goes on with: the one of the work named; said inside a task, that task, unless the
                    // face says a separate one was asked for, `new` (docs/plans/task-threads.md, section 4).
                    let separate = continues.as_deref().is_some_and(|named| named.trim().eq_ignore_ascii_case("new"));
                    let of_work = continues.as_deref().and_then(|named| layer.task_labelled(named));
                    let goes_on = of_work.or_else(|| origin.task.clone().filter(|_| !separate));
                    // A thing named with no more said of where: in the task it was made in, as when it is open.
                    let of_thing = || layer.results()?.get(&origin.about.as_ref()?.result)?.task;
                    let goes_on = goes_on.or_else(|| (!separate).then(of_thing).flatten());
                    let (title, says) = (text(&input, "title"), text(&input, "says"));
                    let asked = Asked { when: field("when"), show: field("show"), continues, folder: field("folder") };
                    let more = super::address::More {
                        title,
                        says,
                        named: named.as_deref(),
                        asked,
                        ..super::address::More::by(why)
                    };
                    let handed = match goes_on {
                        Some(goes_on) => layer.go_on_in(origin.clone(), &goes_on, &task, more).await?,
                        None => layer.give(origin.clone(), &task, more)?,
                    };
                    // What waited for a yes is answered by what was done.
                    layer.asked.take_offer(&origin.device);
                    let pick = match handed.began {
                        true => super::address::Pick::new_task("face", None).began(&handed.work.id),
                        false => super::address::Pick::work("face", &handed.work.id),
                    };
                    let pick = if handed.work.from_work.is_some() { pick.why("continues") } else { pick };
                    layer.picked(&origin, &phrase, pick);
                    Ok(handed.said)
                }
                .boxed()
            }),
            tool(add_tool(), |layer, input, origin| {
                async move {
                    let copy = input.get("copy").and_then(Value::as_bool) == Some(true);
                    // An old call names it `thing`.
                    let work = text(&input, "work").or_else(|| text(&input, "thing"));
                    layer.add_named(origin, text(&input, "text").unwrap_or_default(), work, copy).await
                }
                .boxed()
            }),
            tool(do_tool(), |layer, input, origin| {
                async move {
                    // An old call's «stop» is a stop by meaning: it holds where the work can be held (rule 2 of Б9).
                    let action = match text(&input, "action").unwrap_or_default() {
                        "stop" => "pause",
                        action => action,
                    };
                    layer.act(&origin, action, text(&input, "thing")).await
                }
                .boxed()
            }),
            tool(project_tool(), |layer, input, origin| {
                async move { layer.make_project(&origin, text(&input, "work"), text(&input, "title")).await }.boxed()
            }),
            // «Разговор» asked for in any words: the turn's end tells the device (`want_talk`).
            ToolContribution {
                kept: None,
                ..tool(talk_tool(), |layer, input, origin| {
                    async move { layer.talk_mode(&origin, input.get("on").and_then(Value::as_bool).unwrap_or(true)) }
                        .boxed()
                })
            },
            // Read only, for the model to answer from: not spoken, nothing kept in its place.
            ToolContribution {
                read_only: true,
                spoken: false,
                kept: None,
                ..tool(open_tool(), |layer, input, origin| {
                    async move {
                        let work = text(&input, "work").unwrap_or_default();
                        Ok(layer.work_whole(&origin.device, work).unwrap_or_else(|| NO_WORK.to_string()))
                    }
                    .boxed()
                })
            },
        ]
    }
}

/// Whether a work's thing is shown as it is, not from the home's copy (layer 8 of
/// docs/plans/continuous-talk-b9-fixes.md): a draft of the Workshop is tried on, and a work system that opens its works
/// in its own window opens it there.
fn shown_as_it_is(work: &Work, executor: &dyn super::executor::Executor) -> bool {
    work.executor == WORKSHOP
        || work.made.iter().any(|thing| super::works::made::is_draft(&thing.kind))
        || executor.opens(work).is_some()
}

/// A work that came to its end and keeps what it came to: ready or done.
fn done(work: &Work) -> bool {
    matches!(work.state, WorkState::Ready | WorkState::Done)
}

/// A question the work itself waits on, not an offer after its end.
fn waits_on_person(question: &super::works::Question) -> bool {
    use Kind::{Account, Budget, Permission, Question, Signin, Unfinished, Wait};
    matches!(question.kind, Some(Question | Permission | Unfinished | Wait | Budget | Signin | Account))
}

/// A work not going, asked about: where it stands in the pack's words, by its state — one table for every executor
/// (docs/plans/continuous-talk-b9-fixes.md, layer 1); `name`: its task's. «Готово» only for a work done or ready: on 20.12 «Как там?»
/// got «…: готово.» for a work held at step 1 of 3, its card ✓ «Done.».
pub(super) fn state_line(work: &Work, name: &str, say: &pack::SayWords) -> String {
    let titled = |template: &str, more: &[(&str, &str)]| {
        let mut fills = vec![("title", name)];
        fills.extend_from_slice(more);
        fill(template, &fills)
    };
    // A question it waits on is its state: «… всё ещё ждёт: из какого города лететь?».
    let asks = work.question.as_ref().filter(|question| waits_on_person(question));
    if let Some(question) = asks.filter(|_| !matches!(work.state, WorkState::Stopped | WorkState::Failed)) {
        let ask = question.text.rsplit_once(": ").map_or(question.text.as_str(), |(_, ask)| ask);
        return titled(say.remind, &[("ask", ask)]);
    }
    match work.state {
        WorkState::Paused => match work.plan.as_ref().filter(|plan| plan.total > 0) {
            Some(plan) => titled(say.held_at, &[("done", &plan.done.to_string()), ("total", &plan.total.to_string())]),
            None => titled(say.held, &[]),
        },
        WorkState::Queued => titled(say.waiting, &[]),
        WorkState::Unfinished => titled(say.unfinished_line, &[]),
        WorkState::Failed => titled(say.failed_line, &[]),
        WorkState::Stopped => titled(say.stopped, &[]),
        WorkState::Interrupted => titled(say.cut, &[]),
        WorkState::Working | WorkState::Ready | WorkState::Done => titled(say.ready, &[]),
    }
}

/// Whether a text begins with a title, by its letters and digits alone: the marks and the case around them say nothing.
fn begins_with(text: &str, title: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase).collect()
    };
    let title = words(title);
    !title.is_empty() && words(text).starts_with(&title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::principal::household_principal;
    use crate::core::identity::Role;
    use tokio_util::sync::CancellationToken;

    #[test]
    fn a_result_that_begins_with_its_title_is_not_named_twice() {
        assert!(begins_with("3 фильма на вечер. Первый: «Амели».", "3 фильма на вечер"));
        assert!(!begins_with("Погодаевка: билеты", "Погода"), "whole words only");
        assert!(!begins_with("Готово.", ""));
    }

    #[test]
    fn a_reason_after_a_colon_is_one_clause() {
        let failed = |why: &str| Refusal::Failed(why.into()).for_person(pack::of(crate::memory::text::Lang::Ru));
        assert_eq!(
            failed("Эту работу продолжить нельзя: её папки больше нет."),
            "Не получилось: эту работу продолжить нельзя: её папки больше нет."
        );
        assert_eq!(clause("Claude Code не ответил."), "Claude Code не ответил");
        assert_eq!(clause("API недоступен"), "API недоступен");
        assert_eq!(clause("ОК"), "ОК");
    }

    /// A refusal is the layer's phrase like a success: the model gets nothing to retell (live 14.11: a refused «not
    /// now» came out as «Делаю новый виджет…»). The history keeps a work's line only when a work was acted on.
    #[tokio::test]
    async fn a_refusal_of_the_works_tools_is_the_layers_phrase_and_a_work_acted_on_is_kept_as_its_line() {
        let layer = TalkLayer::new(None, EventBus::new());
        let tools = TalkConnector::new(&layer).tools();
        let add = tools.iter().find(|tool| tool.tool.name == "work_add").expect("work_add");
        let context = ToolContext {
            principal: household_principal(Role::Admin, None),
            cancel: CancellationToken::new(),
            ear: None,
            origin: Some(Origin::computer(Activator::Button)),
            told: Default::default(),
        };
        let input = |value: Value| value.as_object().cloned().unwrap_or_default();
        let since = now_ms();
        // Stage 5 of docs/plans/agent-first-decisions.md: no work named, or one there is not — the model is asked
        // back in its own words, nothing is said; an empty addition is the layer's phrase, said as a refusal (stage 6:
        // its receipt is `err`).
        let unnamed = (add.run)(input(json!({ "text": "слова покрупнее" })), context.clone()).await;
        let unnamed = unnamed.expect_err("asked back");
        assert!(unnamed.downcast_ref::<crate::dialog::connectors::ModelWords>().is_some());
        assert_eq!(unnamed.to_string(), super::super::address::WHICH_WORK);
        let unknown = (add.run)(input(json!({ "text": "слова покрупнее", "work": "р7" })), context.clone()).await;
        assert_eq!(unknown.expect_err("asked back").to_string(), super::super::address::UNKNOWN_WORK);
        let said = (add.run)(input(json!({ "text": " ", "work": "р7" })), context.clone()).await.expect_err("refused");
        let words = said.downcast_ref::<crate::dialog::connectors::PersonWords>().expect("the person's words");
        assert_eq!(words.0, pack::of(crate::memory::text::Lang::Ru).work.say.what);
        let kept = add.kept.as_ref().expect("a fact for the history");
        assert_eq!(kept(&context, since), None, "nothing acted on: the history keeps the phrase");

        let work = layer.works.create(crate::talk::works::NewWork {
            kind: crate::talk::works::APP,
            face: Some(Face::Widget),
            executor: WORKSHOP.into(),
            target: Some("widget-1".into()),
            title: "Испанский: слова дня".into(),
            brief: "испанские слова дня".into(),
            origin: Origin::computer(Activator::Button),
            again: false,
        });
        // A phrase of this device acted on the work (began it, asked about it, put it on the desk).
        let since = now_ms();
        layer.acted_on(crate::talk::origin::COMPUTER, &work.id);
        let fact = kept(&context, since).expect("the work's line");
        assert!(fact.starts_with("(В работе [р1]: виджет «Испанский: слова дня»"), "{fact}");
        assert_eq!(kept(&context, now_ms() + 1), None, "a later phrase acted on nothing yet");
    }

    /// `work_open` (stage 4 of docs/plans/agent-first-decisions.md): the face looks closer at a work by its label or
    /// id — its card, result and things whole — for the model to answer from; nothing is said as is.
    #[tokio::test]
    async fn work_open_gives_a_work_whole_for_the_model_by_its_label_or_id() {
        let layer = TalkLayer::new(None, EventBus::new());
        let tools = TalkConnector::new(&layer).tools();
        let open = tools.iter().find(|tool| tool.tool.name == "work_open").expect("work_open");
        assert!(open.read_only && !open.spoken && open.kept.is_none(), "read only, for the model's own words");
        let work = layer.works.create(crate::talk::works::NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: "system".into(),
            target: Some("simple/1".into()),
            title: "Три комедии на вечер".into(),
            brief: "Найди три комедии на вечер".into(),
            origin: Origin::station("kitchen", true),
            again: false,
        });
        layer.works.update(&work.id, |work| {
            work.state = crate::talk::works::WorkState::Done;
            work.result = Some(crate::talk::works::WorkResult {
                line: "Три комедии: готово.".into(),
                ..Default::default()
            });
            work.card = Some(crate::talk::works::WorkCard {
                words: "«Не смотри наверх» — 2021, сатира о комете.".into(),
                ..Default::default()
            });
        });
        let context = ToolContext {
            principal: household_principal(Role::Admin, None),
            cancel: CancellationToken::new(),
            ear: None,
            origin: Some(Origin::station("kitchen", true)),
            told: Default::default(),
        };
        let input = |value: Value| value.as_object().cloned().unwrap_or_default();
        for asked in ["[р1]", "р1", "1"] {
            let text = (open.run)(input(json!({ "work": asked })), context.clone()).await.expect("opened");
            assert!(text.starts_with("[р1] «Три комедии на вечер», done"), "{asked}: {text}");
            assert!(text.contains("Its card:\n«Не смотри наверх» — 2021, сатира о комете."), "{text}");
        }
        let none = (open.run)(input(json!({ "work": "[р99]" })), context).await.expect("said");
        assert_eq!(none, NO_WORK);
    }

    /// A thing is alike by its name, not by the words of the wishes: on 14.11 «сделай» and «красивый» made a
    /// dollar's rate «like» the clock. Alike, the wish waits for the layer's question; a name is never the request.
    #[test]
    fn a_thing_is_alike_by_its_name_and_the_wish_waits_for_the_layers_question() {
        let layer = TalkLayer::new(None, EventBus::new());
        // Typed: the voice's limit of a new thing in two minutes is not this test's.
        let origin = Origin::computer(Activator::Text);
        layer.works.create(crate::talk::works::NewWork {
            kind: crate::talk::works::APP,
            face: Some(Face::Widget),
            executor: WORKSHOP.into(),
            target: Some("widget-2".into()),
            title: "Часы".into(),
            brief: "сделай красивые часы вот графикой".into(),
            origin: origin.clone(),
            again: false,
        });
        let dollar = layer.start(
            origin.clone(),
            "Добавь новый виджет, чтобы посмотреть курс доллара, сделай его красивым",
            None,
            None,
            false,
        );
        assert_eq!(dollar, Err(Refusal::Failed("no workshop here".into())), "not alike: on to the workshop");
        assert_eq!(layer.asked.open(crate::talk::origin::COMPUTER), None);

        let clock = layer.start(origin, "часы с секундами", None, Some("Часы с секундами"), false);
        assert_eq!(clock, Err(Refusal::Similar { title: "Часы".into() }));
        let asked = layer.asked.open(crate::talk::origin::COMPUTER).expect("the layer's question");
        assert_eq!((asked.work.as_str(), asked.kind), ("1", Kind::Similar));
        let wish = asked.pending.expect("the wish waits");
        assert_eq!((wish.text.as_str(), wish.title.as_deref()), ("часы с секундами", Some("Часы с секундами")));

        assert!(unnamed("Новый виджет") && unnamed("New game") && !unnamed("Часы"));
    }

    /// Namesakes are no question: the one being made now is meant, else the one talked about last (live 15.11: a new
    /// «Испанский: слова дня» beside yesterday's, «Какую: «Испанский: слова дня» или «Испанский: слова дня»?» in a loop).
    #[test]
    fn of_namesakes_the_one_being_made_or_talked_about_last_is_meant() {
        let layer = TalkLayer::new(None, EventBus::new());
        let origin = Origin::computer(Activator::Text);
        let thing = |target: &str| crate::talk::works::NewWork {
            kind: crate::talk::works::APP,
            face: Some(Face::Widget),
            executor: WORKSHOP.into(),
            target: Some(target.into()),
            title: "Испанский: слова дня".into(),
            brief: "испанские слова дня".into(),
            origin: origin.clone(),
            again: false,
        };
        let yesterday = layer.works.create(thing("widget-1"));
        layer.works.update(&yesterday.id, |work| work.state = crate::talk::works::WorkState::Done);
        let today = layer.works.create(thing("widget-4"));
        let found = |layer: &TalkLayer| match layer.find(crate::talk::origin::COMPUTER, Some("Испанский: слова дня"))
        {
            Found::One(work) => Some(work.id),
            _ => None,
        };
        assert_eq!(found(&layer), Some(today.id.clone()), "the one being made");
        layer.works.update(&today.id, |work| work.state = crate::talk::works::WorkState::Done);
        std::thread::sleep(std::time::Duration::from_millis(5));
        layer.works.update(&yesterday.id, |_| {});
        assert_eq!(found(&layer), Some(yesterday.id), "both ready: the one talked about last");
    }

    /// A name is a task's (docs/plans/task-threads.md, section 1): its current run is the one meant, whichever run has
    /// the name, and the runs of one task are never offered against each other.
    #[test]
    fn a_name_means_its_task_and_the_run_that_stands_for_it() {
        let (layer, _keeper) = crate::talk::acts::tests::layer();
        let device = crate::talk::origin::COMPUTER;
        let run = |title: &str, from: Option<&Work>, at: u64| {
            let work = crate::talk::acts::tests::going(&layer, title);
            layer.works.rewrite(&work.id, |work| {
                (work.started_at, work.state) = (at, crate::talk::works::WorkState::Done);
                if let Some(from) = from {
                    (work.task, work.from_work) = (from.task.clone(), Some(from.id.clone()));
                }
            });
            layer.works.get(&work.id).unwrap()
        };
        let one = |thing: &str| match layer.find(device, Some(thing)) {
            Found::One(work) => work.id,
            Found::Many(works) => {
                panic!("asked which of {:?}", works.iter().map(|work| &work.title).collect::<Vec<_>>())
            }
            _ => panic!("nothing is called «{thing}»"),
        };
        let first = run("План поездки в Порту", None, 1_000);
        let second = run("Добавь третий день", Some(&first), 2_000);
        let again = run("План поездки в Порту на три дня", Some(&first), 3_000);
        assert_eq!(one("план поездки в Порту"), again.id, "its newest run");
        layer.works.rewrite(&second.id, |work| work.state = crate::talk::works::WorkState::Working);
        assert_eq!(one("план поездки"), second.id, "the one that goes");
        layer.works.rewrite(&second.id, |work| work.state = crate::talk::works::WorkState::Done);

        let other = run("План поездки в Прагу", None, 4_000);
        let Found::Many(works) = layer.find(device, Some("план поездки")) else { panic!("two tasks alike") };
        assert_eq!(works.len(), 2, "each task once");
        let Refusal::Which(things) = layer.which(&Origin::computer(Activator::Text), &works, "show", None) else {
            panic!("asked which")
        };
        let mut names: Vec<&str> = things.iter().map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["План поездки в Порту", "План поездки в Прагу"], "as «Задачи» names them");
        assert!(works.iter().any(|work| work.id == other.id));
    }

    /// «Какую?» names three works at most, and two of one title are told apart by when each began (layer 2 of
    /// docs/plans/continuous-talk-b9-fixes.md; the owner's check 85 of 20.12: «Рецепты» or «Рецепты»?).
    #[test]
    fn which_names_three_at_most_and_tells_namesakes_apart() {
        let (layer, _keeper) = crate::talk::acts::tests::layer();
        let works: Vec<Work> = ["Рецепты", "Рецепты", "Отчёт", "Письмо"]
            .into_iter()
            .map(|title| crate::talk::acts::tests::going(&layer, title))
            .collect();
        layer.works.rewrite(&works[0].id, |work| work.started_at = 1_700_000_000_000);
        layer.works.rewrite(&works[1].id, |work| work.started_at = 1_700_000_000_000 + 3 * 3_600_000);
        let works: Vec<Work> = works.iter().filter_map(|work| layer.works.get(&work.id)).collect();
        let Refusal::Which(things) = layer.which(&Origin::computer(Activator::Text), &works, "resume", None) else {
            panic!("asked which")
        };
        assert_eq!(things.len(), 3, "three at most");
        let titles: Vec<&str> = things.iter().map(|(title, _)| title.as_str()).collect();
        assert!(titles[0].starts_with("Рецепты, ") && titles[1].starts_with("Рецепты, "), "{titles:?}");
        assert_ne!(titles[0], titles[1], "told apart: {titles:?}");
        assert_eq!(titles[2], "Отчёт", "a title of its own stays as it is");
    }

    /// A thing removed is known by its id, never its name: off the desk with its draft kept — in the drafts; its
    /// draft deleted too — gone, «убрано» for the brain, and named it asks to be made again (live 15.11: a deleted
    /// widget stayed «на столе» and was still found by its name).
    #[tokio::test]
    async fn a_thing_removed_by_its_id_is_gone_for_its_works_and_named_it_asks_to_be_made_again() {
        use crate::talk::asked::Kind;
        use crate::talk::executor::{fake::Shelf, Presence};
        use crate::talk::ready::Answer;
        use crate::talk::works::{WorkResult, WorkState};
        let layer = TalkLayer::new(None, EventBus::new());
        let shelf = Shelf::with(&[("widget-1", "Испанский: слова дня", Presence::OnDesk)]);
        layer.add_executor(shelf.clone());
        let origin = Origin::computer(Activator::Text);
        let work = layer.works.create(crate::talk::works::NewWork {
            kind: crate::talk::works::APP,
            face: Some(Face::Widget),
            executor: WORKSHOP.into(),
            target: Some("widget-1".into()),
            title: "Испанский: слова дня".into(),
            brief: "испанские слова дня".into(),
            origin: origin.clone(),
            again: false,
        });
        layer.works.update(&work.id, |work| {
            work.state = WorkState::Done;
            work.result = Some(WorkResult { line: String::new(), end: Some(End::Desk), ..WorkResult::default() });
        });
        let end =
            |layer: &TalkLayer| layer.works.get(&work.id).and_then(|work| work.result).and_then(|result| result.end);

        layer.recheck("widget-1");
        assert_eq!(end(&layer), Some(End::Desk), "still on the desk: nothing to change");
        shelf.put("widget-1", "Испанский: слова дня", Presence::Draft);
        layer.recheck("widget-1");
        assert_eq!(end(&layer), Some(End::Parked), "off the desk, its draft kept");
        shelf.put("widget-1", "Испанский: слова дня", Presence::Gone);
        layer.recheck("widget-1");
        assert_eq!(end(&layer), Some(End::Removed));
        let now = layer.now(crate::talk::origin::COMPUTER, crate::memory::text::Lang::Ru);
        assert!(now.contains("«Испанский: слова дня» — убрано"), "{now}");

        let said = layer.act(&origin, "status", Some("испанский")).await;
        assert_eq!(said, Err(Refusal::Gone { title: "Испанский: слова дня".into() }));
        let asked = layer.asked.open(crate::talk::origin::COMPUTER).expect("the layer's question");
        assert_eq!(asked.kind, Kind::Remake);
        let made = layer.answer(origin, &asked.work, Kind::Remake, false, Answer::Yes).await;
        assert!(made.starts_with("Делаю: Испанский: слова дня."), "{made}");
        assert_eq!(shelf.started.lock().unwrap().last().map(String::as_str), Some("испанские слова дня"));
    }

    /// Section 10 of docs/plans/always-on.md: a thing of the workshop a stop cut is asked about once, as a work not
    /// finished is, and «да» finishes it as a new version. A wish cut before its thing was made stays interrupted.
    #[tokio::test]
    async fn a_thing_of_the_workshop_a_stop_cut_is_asked_about_once_and_yes_finishes_it() {
        use crate::talk::asked::Kind;
        use crate::talk::executor::{fake::Shelf, Presence};
        use crate::talk::ready::Answer;
        use crate::talk::works::WorkState;
        let db = Arc::new(crate::storage::Db::memory());
        let origin = Origin::computer(Activator::Text);
        let wish = |target: Option<&str>, title: &str| crate::talk::works::NewWork {
            kind: crate::talk::works::APP,
            face: Some(Face::Widget),
            executor: WORKSHOP.into(),
            target: target.map(str::to_string),
            title: title.into(),
            brief: title.to_lowercase(),
            origin: origin.clone(),
            again: false,
        };
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        let spanish = layer.works.create(wish(Some("widget-1"), "Испанский"));
        let clock = layer.works.create(wish(None, "Часы"));
        for work in [&spanish, &clock] {
            layer.works.update(&work.id, |work| work.state = WorkState::Working);
        }
        drop(layer);

        // The gateway stopped in the middle and started again.
        let layer = TalkLayer::new(Some(db), EventBus::new());
        let shelf = Shelf::with(&[("widget-1", "Испанский", Presence::Draft)]);
        layer.add_executor(shelf.clone());
        layer.restarted().await;
        let asked = layer.works.get(&spanish.id).expect("the work");
        assert_eq!(asked.state, WorkState::Unfinished);
        assert_eq!(
            asked.result.map(|result| result.line).as_deref(),
            Some("Испанский: работа прервалась. Продолжить?")
        );
        assert_eq!(asked.question.and_then(|question| question.kind), Some(Kind::Unfinished));
        let cut = layer.works.get(&clock.id).expect("the work");
        assert_eq!((cut.state, cut.question.is_none()), (WorkState::Interrupted, true), "no thing to go on with");
        assert!(shelf.started.lock().unwrap().is_empty(), "nothing went on unasked");

        layer.answer_work(origin, &spanish.id, Answer::Yes).await.expect("answered");
        let finish = pack::of(crate::memory::text::Lang::Ru).work.say.finish_brief;
        assert_eq!(*shelf.started.lock().unwrap(), [finish], "«да»: finished as a new version");
    }

    #[test]
    fn tells_one_thing_from_another_by_the_words_of_its_title_and_wish() {
        let spanish = stems("Испанский: слова дня. Я учу испанский, дай мне виджет со словами дня");
        assert!(alike(&stems("испанский"), &spanish));
        assert!(alike(&stems("виджет с испанскими глаголами"), &spanish), "«виджет» tells nothing apart");
        assert!(!alike(&stems("виджет с курсом доллара"), &spanish));
        assert!(!alike(&stems("виджет"), &spanish), "a face alone is no thing");
        assert_eq!(in_sentence("Испанские слова дня"), "испанские слова дня");
        assert_eq!(in_sentence("MIDI-учитель"), "MIDI-учитель");
    }
}
