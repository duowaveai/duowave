//! The picture of a device (docs/plans/agent-first-decisions.md, stage 4, decision 2): one short block that «Чутьё»,
//! the face and the window's reader decide with, in place of rules for one case each. It holds the works going on
//! with the agent's last step, the results said or shown on this device lately with the names of their items, the
//! question open there and its age, the device's last phrases and what each began (a work handed over, words added —
//! or nothing, so a promise of «Запускаю…» with no hand-over is seen), and what the device cannot do — and, when a
//! speaker of the home can, that it can be asked there (stage 6).
//!
//! For the face and the reader the result said last on the device is given whole for `HOT_MS` after it was said (the
//! «hot» result): «Расскажи больше о фильме …» right after the films is answered from the card, not «Подробностей
//! нет». `work_open` opens any work whole; `find` the older talk.
//!
//! The face's offer is there too, open with the time it has left or no longer open, and a note when the phrase being
//! answered cut the answer before it (stage 5, decision 3): a bare yes answers only what is still open.
//!
//! Every work going on has one short line, step or none (the hand check of 11.12, finding 10: a going work with no
//! step yet was left out, and the face saw only the work done before it): its title, state, the agent's last step or
//! its plan, and its result's first phrase; a result said here keeps its first phrase too. A whole result is
//! `work_open`'s (or the hot result's). «Чутьё», which has no «Сейчас», gets how long each has gone too. The works
//! going rank above the older results and the phrases, so the budget cuts those first. The block is in English, as the
//! models' instructions are; the labels are «Сейчас»'s («[р3]»), so both name a work alike. It is cut by tokens.
//!
//! What the face was shown of the works (`shown`) goes to the check of its words (thinking/receipts.rs): a retelling of
//! a work's result is backed by it, and a claim against a work's state is not.

use super::now::tokens;
use super::origin::COMPUTER;
use super::ready::touched_on;
use super::works::{brief_of_person, Work, SYSTEM};
use crate::core::capabilities::CAPABILITY_NAMES;
use crate::dialog::TalkOf;

/// The block at most this long, in tokens; the hot result, the home's players and the phrase's own line apart.
pub const BUDGET: usize = 330;
/// The result said last on a device is given whole this long after it was said.
pub const HOT_MS: u64 = super::windows::HOT;
/// What the hot result keeps of a work, in characters.
const HOT_CHARS: usize = 2400;
/// What `work_open` gives of a work, in characters.
pub const OPEN_CHARS: usize = 8000;
/// Results said or shown on the device the block names at most.
const SAID: usize = 3;
/// A result said this long ago is still «lately».
pub const SAID_MS: u64 = super::windows::SAID;
/// A phrase of the device this old is still named with what it began.
const PHRASE_MS: u64 = super::windows::RECENT_PHRASE;
/// Items of a result named at most.
const ITEMS: usize = 6;
/// Items of a result the history keeps after an answer, at most: as many as a card has.
const WOVEN_ITEMS: usize = 10;
/// What a line keeps of a text.
const LINE: usize = 160;
/// The home's corrections named beside «Чутьё»'s word, at most.
const CORRECTIONS: usize = 3;
const STEP: usize = 100;
const TITLE: usize = 60;
/// What a work's line keeps of its result: the first phrase, at most this long.
const FIRST: usize = 120;
/// What the check of the face's words gets of a work's result (`shown`).
const SHOWN: usize = 240;

/// Who reads the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    /// «Чутьё»: no «Сейчас» beside it and no hot result — the works going on whole, the rest short.
    Sense,
    /// The face and the window's reader: «Сейчас» beside it, and the hot result.
    Face,
}

/// The question open on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    /// Its words, when they are known.
    pub text: Option<String>,
    /// The work it is about; none for the brain's own question.
    pub work: Option<String>,
    pub age_ms: u64,
}

/// The face's offer on the device (stage 5 of docs/plans/agent-first-decisions.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    /// The offer as it was said.
    pub text: String,
    /// The task a yes gives the home's agent.
    pub task: String,
    pub age_ms: u64,
    /// How long a yes still answers it; none: no longer open.
    pub left_ms: Option<u64>,
}

/// What the picture is made of.
pub struct Sources<'a> {
    pub device: &'a str,
    /// The home's works, any order.
    pub works: &'a [Work],
    /// The agent's last step of a work going on, in its own words.
    pub step: &'a dyn Fn(&Work) -> Option<String>,
    /// Whether a work takes no words from here (`TalkLayer::unheard`).
    pub unheard: &'a dyn Fn(&Work) -> bool,
    pub question: Option<Open>,
    /// The face's offer there.
    pub offer: Option<Offered>,
    /// The phrase being answered was said over the answer before it and cut it.
    pub cut: bool,
    /// The device's last phrases and when they were heard, the newest first.
    pub phrases: &'a [(String, u64)],
    /// The label of a work in «Сейчас»: «р», «w».
    pub label: &'a str,
    pub now: u64,
    /// The home's speaker that does what this device cannot, as the model is told of it (`speaker_of`); none — no
    /// speaker can.
    pub speaker: Option<String>,
    /// The hands' groups of a speaker's that this device has itself (the computer's timers, which the gateway keeps
    /// and rings there: stage 6 of docs/plans/agent-first-decisions.md): not «not here».
    pub own: Vec<String>,
    /// The home's devices, for a computer and a phone: what plays there is told from here (skills/media/players.rs).
    pub home: Vec<crate::door::Device>,
    /// «Чутьё»'s word on the phrase being answered, which it left to the face: the face's own, or leaned to the agent
    /// under the bar (the hand check of 11.12, finding 13; the re-check, N43).
    pub judged: Option<super::handover::Judged>,
    /// What a reading at the door was sure of about the works in the phrase being answered, which «Чутьё» left to the
    /// face (stage Б5 of docs/plans/sense-decision-models.md).
    pub read: Option<super::reading::Told>,
    /// «Ответить быстро» gave the phrase being answered back from a work: the work's id, and the line that says so in
    /// the person's language (the hand check of 11.12, finding 14).
    pub quick: Option<(String, String)>,
    /// The phrase being answered was heard by ear: the recognition that heard it (`works::ear_now`). None — typed (the
    /// hand check of 11.12, V2).
    pub ear: Option<String>,
    /// The home's agents by their names, for a phrase heard by ear to be read against: the rest of the home's names
    /// (apps, widgets, projects) stand in «Сейчас» and the tools already.
    pub agents: Vec<String>,
    /// The works of the device's context and when it last talked about each (talk/focus.rs, layer 2 of
    /// docs/plans/continuous-talk-b9-fixes.md): its held works are named with their age, and every work with when it
    /// was talked about here, so a work held now is told from one held long ago.
    pub talks: Vec<(String, u64)>,
    /// The project's or the task's talk the phrase is said in; none — a general chat or a speaker, where what is
    /// lately on the device is all there is to go by.
    pub within: Option<Within<'a>>,
    /// What was asked inside the home's tasks lately, a line each: the chat's face knows of it, though the chat does
    /// not show it (docs/plans/task-threads.md, section 4).
    pub inside: Vec<String>,
}

/// A talk about one matter (docs/plans/task-threads.md, section 4): its own works stand first, whatever device they
/// were touched on, and its newest result is the hot one.
pub struct Within<'a> {
    /// Its own line, before the rest: a task says itself.
    pub head: Option<String>,
    /// Whether a work is of it.
    pub ours: &'a dyn Fn(&Work) -> bool,
    /// Its newest result stands whole however long ago it was: a task is about it.
    pub always: bool,
}

impl Sources<'_> {
    fn ours(&self, work: &Work) -> bool {
        self.within.as_ref().is_some_and(|within| (within.ours)(work))
    }

    /// When a work's result was said or shown last in the talk the picture is for: here on the device, or, of the
    /// talk's own works, where its lines stand.
    fn said(&self, work: &Work) -> Option<u64> {
        let here = said_here(work, self.device);
        let there = || work.result.as_ref().filter(|result| !result.line.trim().is_empty()).and(work.ended_at);
        here.or_else(|| self.ours(work).then(there).flatten())
    }

    /// The work whose result is given whole: the last said while it is hot; in a talk about one matter its own newest.
    fn hot(&self) -> Option<&Work> {
        let newest = |own: bool, lasts: u64| {
            self.works
                .iter()
                .filter(|work| !own || self.ours(work))
                .filter_map(|work| self.said(work).map(|at| (work, at)))
                .filter(|(_, at)| self.now.saturating_sub(*at) < lasts)
                .max_by_key(|(_, at)| *at)
                .map(|(work, _)| work)
        };
        match &self.within {
            Some(within) => {
                newest(true, if within.always { u64::MAX } else { SAID_MS }).or_else(|| newest(false, HOT_MS))
            }
            None => newest(false, HOT_MS),
        }
    }
}

/// The home's speakers that can do what `device` cannot (`group`: the hands' group asked for; none — any of a
/// speaker's own), as the model is told of them: «the speaker», named by its rooms when one or two can and each has
/// its room. None — no speaker of the home can.
pub fn speaker_of(devices: &[crate::door::Device], device: &str, group: Option<&str>) -> Option<String> {
    use crate::door::Kind;
    let able: Vec<&crate::door::Device> = devices
        .iter()
        .filter(|other| other.device != device && matches!(other.kind, Kind::Station | Kind::Box))
        .filter(|other| match group {
            Some(group) => crate::door::hands::groups(&other.hands).iter().any(|its| its == group),
            None => !other.hands.is_empty(),
        })
        .collect();
    if able.is_empty() {
        return None;
    }
    let rooms: Option<Vec<String>> = able.iter().map(|other| other.room.clone()).collect();
    Some(match rooms.filter(|rooms| rooms.len() <= 2) {
        Some(rooms) => format!("the speaker ({})", rooms.join(", ")),
        None => "the speaker".to_string(),
    })
}

/// The groups of hands `device` itself declares among the home's devices: what of a speaker's own it can do here.
pub fn own_of(devices: &[crate::door::Device], device: &str) -> Vec<String> {
    devices
        .iter()
        .find(|known| known.device == device)
        .map(|known| crate::door::hands::groups(&known.hands))
        .unwrap_or_default()
}

fn short(text: &str, max: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= max {
        return text;
    }
    let mut kept: String = text.chars().take(max - 1).collect();
    kept.push('…');
    kept
}

/// A span of time, in English: «40 s», «3 min», «2 h».
fn span(ms: u64) -> String {
    match ms / 1000 {
        seconds @ 0..=59 => format!("{} s", seconds.max(1)),
        seconds @ 60..=3599 => format!("{} min", seconds / 60),
        seconds => format!("{} h", seconds / 3600),
    }
}

/// A text's first phrase: up to the end of its first sentence, at most `FIRST` characters. «Три рецепта: готово. Паста,
/// …» is «Три рецепта: готово.»; the rest is `work_open`'s.
pub(super) fn first_phrase(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = text.chars().collect();
    let end = (0..chars.len()).find(|at| super::pack::ends_sentence(chars[*at], chars.get(at + 1).copied()));
    let phrase: String = match end {
        Some(at) => chars[..=at].iter().collect(),
        None => text,
    };
    short(&phrase, FIRST)
}

/// The first phrase of a work's result, when it has one.
fn result_first(work: &Work) -> Option<String> {
    let line = work.result.as_ref().map(|result| result.line.trim()).filter(|line| !line.is_empty())?;
    Some(first_phrase(line))
}

/// How long ago, in English: «just now», «40 s ago».
pub(super) fn ago(ms: u64) -> String {
    if ms < 5_000 {
        return "just now".to_string();
    }
    format!("{} ago", span(ms))
}

/// When a work's result was said or shown on the device last: its line said there, its «готово» said where it was
/// touched last, or — on the computer — its card shown in the chat when it ended.
pub fn said_here(work: &Work, device: &str) -> Option<u64> {
    let result = work.result.as_ref().filter(|result| !result.line.trim().is_empty())?;
    let line = work.lines.iter().filter(|line| line.device == device && line.text == result.line);
    let line = line.filter_map(|line| line.said_at).max();
    let touched = touched_on(work) == device;
    let own = work.said_at.filter(|_| touched);
    let shown = work.ended_at.filter(|_| touched && device == COMPUTER);
    line.into_iter().chain(own).chain(shown).max()
}

/// The names of a result's items: its card's things (`items[].title`), else the things it made.
pub fn items(work: &Work) -> Vec<String> {
    let card = work.card.as_ref().and_then(|card| card.parts.get("items")).and_then(serde_json::Value::as_array);
    let named: Vec<String> = card
        .into_iter()
        .flatten()
        .filter_map(|item| item.get("title").and_then(serde_json::Value::as_str))
        .map(|title| title.trim().trim_matches(['«', '»', '"', '“', '”']).trim().to_string())
        .filter(|title| !title.is_empty())
        .collect();
    if !named.is_empty() {
        return named;
    }
    work.made.iter().map(|made| made.title.trim().to_string()).filter(|title| !title.is_empty()).collect()
}

/// The work whose result was said last on the device, while it is hot.
pub fn hot<'a>(works: &'a [Work], device: &str, now: u64) -> Option<&'a Work> {
    works
        .iter()
        .filter_map(|work| said_here(work, device).map(|at| (work, at)))
        .filter(|(_, at)| now.saturating_sub(*at) < HOT_MS)
        .max_by_key(|(_, at)| *at)
        .map(|(work, _)| work)
}

/// A work whole, as the model reads it (`work_open`, the hot result): what was asked, its card, its result, what it
/// made; at most `chars` characters.
pub fn whole(work: &Work, label: &str, chars: usize) -> String {
    let mut lines = vec![format!(
        "[{label}{}] «{}», {} (the works' tools take «{}»).",
        work.id,
        work.title,
        work.state.as_str(),
        work.id
    )];
    if let Some(said) = work.said.as_deref().filter(|said| !said.trim().is_empty()) {
        lines.push(format!("Asked: «{}»", said.trim()));
    } else if !work.brief.trim().is_empty() {
        lines.push(format!("Asked: «{}»", brief_of_person(&work.brief)));
    }
    for note in &work.notes {
        lines.push(format!("Added: «{}»", note.text.trim()));
    }
    // The agent's plan (docs/plans/projects-board.md, «By voice»): «готов один шаг из четырёх, сейчас …».
    if let Some(plan) = &work.plan {
        lines.push(format!("Plan, {} of {} done:", plan.done, plan.total));
        for entry in &plan.entries {
            lines.push(format!("- [{}] {}", entry.state.as_str(), entry.text));
        }
    }
    if let Some(result) = &work.result {
        if !result.line.trim().is_empty() {
            lines.push(format!("Said: «{}»", result.line.trim()));
        }
        if let Some(summary) = result.summary.as_deref().filter(|summary| !summary.trim().is_empty()) {
            lines.push(format!("Summary: {}", summary.trim()));
        }
    }
    // The card first among the long parts: «расскажи про второй фильм» and «дай ссылки» are answered from it.
    if let Some(card) = work.card.as_ref().filter(|card| !card.words.trim().is_empty()) {
        lines.push(format!("Its card:\n{}", card.words.trim()));
    }
    for made in &work.made {
        lines.push(format!("Made: {} «{}» ({}).", made.kind, made.title, made.id));
    }
    if let Some(data) = work.result.as_ref().and_then(|result| result.data.as_deref()) {
        if !data.trim().is_empty() {
            lines.push(format!("The answer as it came:\n{}", data.trim()));
        }
    }
    if let Some(question) = &work.question {
        lines.push(format!("It asks: {}", question.text));
    }
    let text = lines.join("\n");
    if text.chars().count() <= chars {
        return text;
    }
    let mut kept: String = text.chars().take(chars.saturating_sub(1)).collect();
    kept.push('…');
    kept
}

/// What was said or shown in a talk after `since` (ms since the epoch), the oldest first, as its history keeps it after
/// the answer it came after (dialog/dialog_history.rs, `weave`; the re-check of 11.12, N48): of the works it shows
/// (`TalkLayer::shown_in`), those said here on the device; a project's or a task's own stand in it wherever they were
/// touched. Each result with its label, title, state, first phrase and its items in their order, so «расскажи о второй»
/// reads the list the person saw last. A short line: the whole is the picture's hot result, or `work_open`'s.
pub fn said_since(
    works: &[Work],
    talk: &TalkOf,
    device: &str,
    since: u64,
    label: &str,
) -> Vec<crate::dialog::dialog_history::Shown> {
    let ended = |work: &Work| {
        let told = work.result.as_ref().filter(|result| !result.line.trim().is_empty());
        told.filter(|_| talk.stays()).and(work.ended_at)
    };
    let mut said: Vec<(&Work, u64)> = works
        .iter()
        .filter_map(|work| ended(work).or_else(|| said_here(work, device)).map(|at| (work, at)))
        .filter(|(_, at)| *at > since)
        .collect();
    said.sort_by_key(|(_, at)| *at);
    let place = match talk {
        TalkOf::Project(_) => "shown in this project",
        TalkOf::Task(_) => "shown in this task",
        _ if device == COMPUTER => "shown in the chat",
        _ => "said on this speaker",
    };
    said.into_iter()
        .map(|(work, at)| {
            let mut text = format!(
                "(After this answer, {place}: [{label}{}] «{}», {}",
                work.id,
                short(&work.title, TITLE),
                work.state.as_str()
            );
            if let Some(first) = result_first(work) {
                text.push_str(&format!(": «{first}»"));
            }
            let items = items(work);
            if !items.is_empty() {
                let named: Vec<String> = items
                    .iter()
                    .take(WOVEN_ITEMS)
                    .enumerate()
                    .map(|(n, item)| format!("{} «{}»", n + 1, short(item, TITLE)))
                    .collect();
                text.push_str(&format!(". Its items, in order: {}", named.join(", ")));
            }
            text.push_str(". Whole: the picture's result said last while it is hot, else work_open.)");
            crate::dialog::dialog_history::Shown { at, text }
        })
        .collect()
}

/// A line and how much it matters: the higher, the sooner it goes when the block is too long.
struct Line {
    text: String,
    rank: u8,
}

/// The block for one device; empty when there is nothing to tell.
pub fn block(reader: Reader, sources: &Sources) -> String {
    let device = sources.device;
    let now = sources.now;
    let label = |work: &Work| format!("[{}{}]", sources.label, work.id);
    let talked = |work: &Work| sources.talks.iter().find(|(id, _)| *id == work.id).map(|(_, at)| *at);
    let mut lines: Vec<Line> = Vec::new();

    // The works going on, each in one short line whatever it has (the hand check of 11.12, finding 10): its title and
    // state, the agent's last step or its plan, its result's first phrase. «Чутьё» gets how long it goes too.
    let mut going: Vec<&Work> = sources.works.iter().filter(|work| work.going() || work.state.queued()).collect();
    going.sort_by_key(|work| (!sources.ours(work), std::cmp::Reverse(work.updated_at)));
    // How much each line matters, the lower the more: the first going work and the newest result most of all. Every
    // work going ranks above the older results and the phrases: those go first when the block is too long.
    // In a talk about one matter the works of others matter less than anything of its own.
    let rank_of_going = |n: usize, work: &Work| match n {
        _ if sources.within.is_some() && !sources.ours(work) => 5,
        0 => 0,
        1 => 2,
        _ => 4,
    };
    for (n, work) in going.into_iter().enumerate() {
        let state = match reader {
            Reader::Sense => format!("{} for {}", work.state.as_str(), span(now.saturating_sub(work.started_at))),
            Reader::Face => work.state.as_str().to_string(),
        };
        let mut text = format!("- Going: {} «{}», {state}", label(work), short(&work.title, TITLE));
        // With a plan, its count and the entry it is at stand in place of the last step (docs/plans/projects-board.md,
        // «By voice»).
        match work.plan.as_ref() {
            Some(plan) => match plan.current() {
                Some((_, entry)) => text.push_str(&format!(
                    "; plan: {} of {} steps done, now «{}»",
                    plan.done,
                    plan.total,
                    short(&entry.text, STEP)
                )),
                None => text.push_str(&format!("; plan: {} of {} steps done", plan.done, plan.total)),
            },
            None => {
                let step = (sources.step)(work).map(|step| short(&step, STEP)).filter(|step| !step.is_empty());
                if let Some(step) = step {
                    text.push_str(&format!("; last step: «{step}»"));
                }
            }
        }
        if let Some(first) = result_first(work) {
            text.push_str(&format!("; result: «{first}»"));
        }
        if let Some(at) = talked(work) {
            text.push_str(&format!("; talked about here {}", ago(now.saturating_sub(at))));
        }
        if (sources.unheard)(work) {
            text.push_str("; watched only: words said here cannot reach it");
        }
        text.push('.');
        lines.push(Line { text, rank: rank_of_going(n, work) });
    }

    // The works held here, with how long they have been held and when they were talked about: «продолжай» is about one
    // of these (the owner's checks 84 and 85 of 20.12: a model picked a work held hours before).
    let mut held: Vec<(&Work, u64)> = sources
        .works
        .iter()
        .filter(|work| work.state.paused())
        .filter_map(|work| Some((work, talked(work)?)))
        .collect();
    held.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    for (work, at) in held {
        let text = format!(
            "- Held: {} «{}», held {}; talked about here {}.",
            label(work),
            short(&work.title, TITLE),
            ago(now.saturating_sub(work.updated_at)),
            ago(now.saturating_sub(at))
        );
        lines.push(Line { text, rank: 3 });
    }

    // What was said or shown here lately, the newest first: its state, its result's first phrase, the names of its
    // items.
    let mut said: Vec<(&Work, u64)> = sources
        .works
        .iter()
        .filter_map(|work| sources.said(work).map(|at| (work, at)))
        .filter(|(_, at)| now.saturating_sub(*at) < SAID_MS)
        .collect();
    said.sort_by_key(|(work, at)| (!sources.ours(work), std::cmp::Reverse(*at)));
    for (n, (work, at)) in said.into_iter().take(SAID).enumerate() {
        // In a talk about one matter another's result was said on this device, and not there.
        let elsewhere = sources.within.is_some() && !sources.ours(work);
        let mut text = format!(
            "- Said {} {}: {} «{}», {}",
            if elsewhere { "outside this talk" } else { "here" },
            ago(now.saturating_sub(at)),
            label(work),
            short(&work.title, TITLE),
            work.state.as_str()
        );
        if let Some(first) = result_first(work) {
            text.push_str(&format!(": «{first}»"));
        }
        let items = items(work);
        if !items.is_empty() {
            let named: Vec<String> = items.iter().take(ITEMS).map(|item| format!("«{}»", short(item, TITLE))).collect();
            let more = items.len().saturating_sub(ITEMS);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            text.push_str(&format!(". Items: {}{more}", named.join(", ")));
        }
        text.push('.');
        lines.push(Line { text, rank: if elsewhere { 6 } else { [1, 3, 6][n.min(2)] } });
    }
    // A work named here: what a phrase asks of its thing is read by its sense, in any language, not by a word (the hand
    // check of 12.12: «запусти его» of an app the agent had made was taken for «show», which an agent's work cannot).
    if !lines.is_empty() {
        let text = match reader {
            Reader::Face => "- A work's thing: to look at it, work_do show; to have it run, changed or used, its work \
                             goes on (work_start, continues). Unsure: ask back."
                .to_string(),
            Reader::Sense => {
                "- To have a work's thing run, changed or used goes on with that work; to look at it is no \
                              task."
                    .to_string()
            }
        };
        // Below what is open here: in a full picture a rule of reading gives way to the open question and the offer.
        lines.push(Line { text, rank: 1 });
    }

    // What was said inside the tasks, which this talk does not show.
    lines.extend(sources.inside.iter().map(|text| Line { text: text.clone(), rank: 4 }));

    // The question open here, and its age.
    if let Some(question) = &sources.question {
        let whose = match &question.work {
            Some(work) => format!(" (about [{}{work}])", sources.label),
            None => " (your own)".to_string(),
        };
        let words = question.text.as_deref().map(|text| format!(": «{}»", short(text, LINE))).unwrap_or_default();
        let text = format!("- Asked here {}, waits for the answer{words}{whose}.", ago(question.age_ms));
        lines.push(Line { text, rank: 0 });
    }

    // The face's offer, and whether a yes still answers it; a phrase that cut the answer answers nothing before it.
    if let Some(offer) = &sources.offer {
        let text = match offer.left_ms {
            Some(left) => format!(
                "- Offered here {}, open for a yes {} more: «{}» — a yes gives the agent «{}» (work_start).",
                ago(offer.age_ms),
                span(left),
                short(&offer.text, LINE),
                short(&offer.task, LINE)
            ),
            None => format!(
                "- Offered here {}, no longer open: «{}». A bare yes answers nothing now: ask what they want.",
                ago(offer.age_ms),
                short(&offer.text, LINE)
            ),
        };
        lines.push(Line { text, rank: if offer.left_ms.is_some() { 0 } else { 2 } });
    }
    if sources.cut {
        let text = "- The phrase being answered was said over your answer and cut it: read it on its own, it answers \
                    nothing said before it."
            .to_string();
        lines.push(Line { text, rank: 0 });
    }
    // «Чутьё» left the phrase to the face. Leaning to the agent under the bar: when its tools cannot do it, the agent
    // still can. Judged the face's: a hand-over is for what its tools cannot do, and the home's corrections that made
    // it so are named, so the face does not undo the home's own answer (the re-check of 11.12, N43).
    if let Some(judged) = sources.judged.as_ref().filter(|_| reader == Reader::Face) {
        let text = match &judged.lean {
            super::handover::Lean::Agent { bar } => format!(
                "- «Чутьё» leaned to giving the phrase being answered to the agent (p {:.2}, under the bar of {bar:.2}), \
                 so it is yours: when your tools cannot do it, or one failed, hand it over with work_start rather than \
                 give up.",
                judged.p
            ),
            super::handover::Lean::Face { corrections } => {
                let named: Vec<String> =
                    corrections.iter().take(CORRECTIONS).map(|said| format!("«{}»", short(said, LINE))).collect();
                let taught = if named.is_empty() {
                    String::new()
                } else {
                    format!(
                        " This home corrected phrases like it to be answered by you, not the agent: {}.",
                        named.join(", ")
                    )
                };
                format!(
                    "- «Чутьё» judged the phrase being answered yours to answer now (p {:.2}).{taught} Answer it with \
                     your tools and words; give it to the agent with work_start only when none of your tools can do \
                     it, or one failed.",
                    judged.p
                )
            }
        };
        lines.push(Line { text, rank: 0 });
    }
    // What a reading at the door was sure of about the works (stage Б5 of docs/plans/sense-decision-models.md): the
    // phrase is no act on them, or a new task apart from them. The face still reads the phrase itself.
    if let Some(read) = sources.read.as_ref().filter(|_| reader == Reader::Face) {
        let text = match read.act.as_str() {
            "new" => format!(
                "- «Чутьё» read the phrase being answered as a new task, apart from the works here (p {:.2}): it adds \
                 nothing to one of them and stops none.",
                read.p
            ),
            _ => format!(
                "- «Чутьё» read the phrase being answered as no act on the works here (p {:.2}): it stops, changes \
                 and goes on with none of them.",
                read.p
            ),
        };
        lines.push(Line { text, rank: 0 });
    }

    // The device's last phrases and what each began: a work, words added to one, or nothing.
    let phrases: Vec<&(String, u64)> =
        sources.phrases.iter().filter(|(_, at)| now.saturating_sub(*at) < PHRASE_MS).collect();
    if !phrases.is_empty() {
        let mut said = Vec::new();
        for (n, (text, at)) in phrases.iter().enumerate() {
            // Until the next phrase (they come newest first): what came of this one.
            let until = n.checked_sub(1).and_then(|newer| phrases.get(newer)).map_or(u64::MAX, |(_, newer)| *newer);
            let within = |moment: u64| moment >= *at && moment < until;
            let began: Vec<String> = sources
                .works
                .iter()
                .filter(|work| work.device() == device && within(work.started_at))
                .map(|work| {
                    let agent = if work.kind == SYSTEM { ", handed to an agent" } else { "" };
                    format!("began {}{agent}", label(work))
                })
                .collect();
            let added: Vec<String> = sources
                .works
                .iter()
                .filter(|work| work.notes.iter().any(|note| note.origin.device == device && within(note.at)))
                .map(|work| format!("added words to {}", label(work)))
                .collect();
            let came: Vec<String> = began.into_iter().chain(added).collect();
            // The newest may be the phrase being answered now: nothing so far is all that is known.
            let came = match (came.is_empty(), n) {
                (false, _) => came.join(", "),
                (true, 0) => "began no work so far".to_string(),
                (true, _) => "began no work".to_string(),
            };
            said.push(format!("«{}» ({}) {came}", short(text, 80), ago(now.saturating_sub(*at))));
        }
        lines.push(Line { text: format!("- Phrases here: {}.", said.join("; ")), rank: 5 });
    }

    // What this device can and cannot do (its hands): a computer and a phone have none of the speaker's own but what
    // they declare (the computer's timers) and what is told to the home's players from anywhere.
    let phone = crate::core::origin::is_phone(device);
    let screen = device == COMPUTER || phone;
    // What the players do is outside the budget, as the phrase's own line is: the works' lines do not give way to it.
    let mut players = None;
    let abilities = if screen {
        use crate::skills::media::players;
        let told = players::told_from_here(&sources.home);
        let names: Vec<String> = CAPABILITY_NAMES
            .iter()
            .filter(|name| name.info().station && !sources.own.iter().any(|own| own == name.as_str()))
            .filter(|name| told.is_none() || !players::AWAY.contains(name))
            .map(|name| name.as_str().replace('_', " "))
            .collect();
        let own: Vec<String> = sources.own.iter().map(|group| group.replace('_', " ")).collect();
        let here = if own.is_empty() {
            String::new()
        } else {
            format!("- Here too, as on the speaker: {}.\n", own.join(", "))
        };
        // Plainly, and where it can be done when a speaker of the home can (stage 6): never «done» with nothing done.
        // An app's tool that plays works from anywhere (31.12: a phone was told the radio is the speaker's only).
        let there =
            sources.speaker.as_ref().map(|there| format!(" and that they can ask you on {there}")).unwrap_or_default();
        let line = format!(
            "{here}- Not here, the speaker's only: {}. Asked for one that none of your tools does, say plainly that it \
             cannot be done here{there}; never say it is done.",
            names.join(", ")
        );
        players = told;
        line
    } else {
        "- A speaker without a screen: what is to be looked at goes to the chat in the panel.".to_string()
    };
    let head = match device {
        COMPUTER => "Recent on this device (the computer with the panel), to decide with, not to retell:",
        _ if phone => "Recent on this device (a phone, its chat on its screen), to decide with, not to retell:",
        _ => "Recent on this device (a speaker), to decide with, not to retell:",
    };
    // «Ответить быстро»: the face's first line says the person took the phrase back from the work to have it answered
    // here, briefly, and no work begins this turn; it stands in place of that work's result.
    if let Some((_, line)) = sources.quick.as_ref().filter(|_| reader == Reader::Face) {
        lines.insert(0, Line { text: format!("- {line}"), rank: 0 });
    }
    // The task the phrase is said in says itself first: what «it» and «this» are about.
    if let Some(head) = sources.within.as_ref().and_then(|within| within.head.clone()) {
        lines.insert(0, Line { text: head, rank: 0 });
    }
    // A phrase heard by ear is a recognition's result (the hand check of 11.12, V2: «Сделай гиджет. Цитата дня»,
    // «угу» heard as «Кефир»): read by its sense against the home's names, passed on in clean words, asked back with
    // a guess when unsure. Nothing is matched on its words here: the models read it.
    // Outside the budget: it is about the phrase itself, and the works' lines do not give way to it.
    let ear = sources.ear.as_ref().map(|ear| {
        let agents = if sources.agents.is_empty() {
            String::new()
        } else {
            format!(" The home's agents: {}.", sources.agents.join(", "))
        };
        match reader {
            Reader::Face => format!(
                "- The phrase being answered was heard by ear ({ear}), not typed: words in it may be misheard. Read it \
                 by what it means, against the names of the home's things you know here — its apps, widgets, \
                 projects, agents, people, places.{agents} What you pass on (a work's title and brief) is your own \
                 clean words of what was meant, never the misheard ones. Unsure what was meant: ask back with your \
                 best guess, in their language."
            ),
            Reader::Sense => format!(
                "- The phrase was heard by ear ({ear}): words in it may be misheard; judge it by what it means.{agents}"
            ),
        }
    });

    // Nothing went on here: a speaker's own line alone is no picture. A computer's and a phone's «not here» is always
    // worth it.
    if lines.is_empty() && !screen && ear.is_none() {
        return String::new();
    }
    lines.push(Line { text: abilities, rank: 0 });

    let used = |lines: &[Line]| tokens(head) + lines.iter().map(|line| tokens(&line.text) + 1).sum::<usize>();
    // Too long: the items go first, then the least of the rest.
    if used(&lines) > BUDGET {
        for line in lines.iter_mut() {
            if let Some(cut) = line.text.find(". Items: ") {
                line.text.truncate(cut);
                line.text.push('.');
            }
        }
    }
    while used(&lines) > BUDGET {
        let Some((worst, _)) =
            lines.iter().enumerate().filter(|(_, line)| line.rank > 0).max_by_key(|(_, line)| line.rank)
        else {
            break;
        };
        lines.remove(worst);
    }
    let mut text = head.to_string();
    for line in lines {
        text.push('\n');
        text.push_str(&line.text);
    }
    for apart in [players, ear].into_iter().flatten() {
        text.push('\n');
        text.push_str(&apart);
    }
    if reader == Reader::Face {
        let given_back = |work: &&Work| sources.quick.as_ref().is_none_or(|(id, _)| *id != work.id);
        if let Some(work) = sources.hot().filter(given_back) {
            let at = sources.said(work).unwrap_or(now);
            text.push_str(&format!(
                "\nThe result said here last ({}), whole: answer questions about it from this; work_open opens a work \
                 whole.\n{}",
                ago(now.saturating_sub(at)),
                whole(work, sources.label, HOT_CHARS)
            ));
        }
    }
    text
}

/// The works the device's picture names — going, said here lately, asked about —, for the course's `pick`: what the
/// one who decided where the words go had before it.
pub fn ids(sources: &Sources) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let mut add = |id: &str| {
        if !ids.iter().any(|known| known == id) {
            ids.push(id.to_string());
        }
    };
    let mut going: Vec<&Work> = sources.works.iter().filter(|work| work.going() || work.state.queued()).collect();
    going.sort_by_key(|work| (!sources.ours(work), std::cmp::Reverse(work.updated_at)));
    for work in going {
        add(&work.id);
    }
    for (id, _) in &sources.talks {
        if sources.works.iter().any(|work| work.id == *id && work.state.paused()) {
            add(id);
        }
    }
    let mut said: Vec<(&Work, u64)> = sources
        .works
        .iter()
        .filter_map(|work| sources.said(work).map(|at| (work, at)))
        .filter(|(_, at)| sources.now.saturating_sub(*at) < SAID_MS)
        .collect();
    said.sort_by_key(|(work, at)| (!sources.ours(work), std::cmp::Reverse(*at)));
    for (work, _) in said.into_iter().take(SAID) {
        add(&work.id);
    }
    // The result given whole, however long ago it was.
    if let Some(work) = sources.hot() {
        add(&work.id);
    }
    if let Some(work) = sources.question.as_ref().and_then(|question| question.work.as_deref()) {
        add(work);
    }
    ids
}

/// The works the picture named (`ids`) as their records have them, for the check of the face's words
/// (thinking/receipts.rs; the hand check of 11.12, finding 10): one line each — its label, title, state and result.
/// What the face retells of them was done before its turn; what it says against their state is no fact. Empty: none.
/// `step`: where a going one stands, in its system's words («Ждёт вашего ответа в терминале.»).
pub fn shown(works: &[Work], ids: &[String], label: &str, step: impl Fn(&Work) -> Option<String>) -> String {
    ids.iter()
        .filter_map(|id| works.iter().find(|work| work.id == *id))
        .map(|work| {
            let mut text = format!("- [{label}{}] «{}»: {}", work.id, short(&work.title, TITLE), work.state.as_str());
            if let Some(line) = step(work).filter(|line| work.going() && !line.trim().is_empty()) {
                text.push_str(&format!("; now: «{}»", short(&line, SHOWN)));
            }
            if let Some(result) = work.result.as_ref() {
                if !result.line.trim().is_empty() {
                    text.push_str(&format!("; result: «{}»", short(&result.line, SHOWN)));
                }
                if let Some(summary) = result.summary.as_deref().filter(|summary| !summary.trim().is_empty()) {
                    text.push_str(&format!("; summary: «{}»", short(summary, SHOWN)));
                }
            }
            text
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::origin::{Activator, Origin};
    use crate::talk::works::{note_of, Face, Made, Tokens, WorkCard, WorkLine, WorkResult, WorkState};

    const MIN: u64 = 60_000;
    const KITCHEN: &str = "kitchen";

    fn work(id: &str, title: &str, state: WorkState, device: &str, started: u64) -> Work {
        let origin =
            if device == COMPUTER { Origin::computer(Activator::Button) } else { Origin::station(device, true) };
        Work {
            id: id.into(),
            kind: SYSTEM.into(),
            face: None,
            executor: "system".into(),
            system: Some("simple".into()),
            target: Some(format!("simple/{id}")),
            title: title.into(),
            state,
            brief: title.into(),
            again: false,
            outside: false,
            watched: false,
            notes: Vec::new(),
            result: None,
            question: None,
            card: None,
            origin,
            said_at: None,
            tokens: Tokens::default(),
            started_at: started,
            updated_at: started,
            ended_at: None,
            course: None,
            from_work: None,
            task: id.into(),
            said: Some(title.into()),
            language: "ru".into(),
            due_at: None,
            asked: Default::default(),
            made: Vec::new(),
            lines: Vec::new(),
            plan: None,
            rules: None,
            paused_from: None,
        }
    }

    /// The comedies of 09.12, said on the speaker: the result's line, its card with the films and their words.
    fn comedies(now: u64) -> Work {
        let mut films = work("337", "Найди три комедии на вечер", WorkState::Done, KITCHEN, now - 3 * MIN);
        let line = "Три комедии на вечер: готово. «Не смотри наверх», «Мальчишник в Вегасе», «Отпуск по обмену».";
        films.result = Some(WorkResult { line: line.into(), ..WorkResult::default() });
        films.ended_at = Some(now - 40_000);
        films.card = Some(WorkCard {
            parts: serde_json::json!({ "items": [
                { "title": "Не смотри наверх", "sub": "2021, сатира" },
                { "title": "«Мальчишник в Вегасе»" },
                { "title": "Отпуск по обмену" }
            ]}),
            words: "«Не смотри наверх» — 2021, сатира о комете, которую никто не хочет замечать; Ди Каприо, Лоуренс.\n\
                    «Мальчишник в Вегасе» — 2009.\n«Отпуск по обмену» — 2006."
                .into(),
            at: now - 40_000,
            ..WorkCard::default()
        });
        films.lines.push(WorkLine {
            device: KITCHEN.into(),
            text: line.into(),
            at: now - 40_000,
            said_at: Some(now - 30_000),
            missed: None,
            dropped: None,
        });
        films
    }

    fn sources<'a>(
        device: &'a str,
        works: &'a [Work],
        step: &'a dyn Fn(&Work) -> Option<String>,
        phrases: &'a [(String, u64)],
        now: u64,
    ) -> Sources<'a> {
        Sources {
            device,
            works,
            step,
            unheard: &|_| false,
            question: None,
            offer: None,
            cut: false,
            phrases,
            label: "р",
            now,
            speaker: None,
            own: Vec::new(),
            home: Vec::new(),
            judged: None,
            read: None,
            quick: None,
            ear: None,
            agents: Vec::new(),
            talks: Vec::new(),
            within: None,
            inside: Vec::new(),
        }
    }

    /// A speaker of the home with something on.
    fn playing(device: &str, room: &str, title: &str) -> crate::door::Device {
        use crate::door::{hands::HandSpec, Device, Kind, Plays};
        Device {
            device: device.into(),
            room: Some(room.into()),
            kind: Kind::Station,
            screen: false,
            speaker: true,
            hands: ["playback", "volume", "alarms"].iter().map(|group| HandSpec::group(group, group)).collect(),
            busy: false,
            plays: Some(Plays { title: Some(title.into()), on: true }),
            volume: Some(4.0),
        }
    }

    /// A session DuoWave only watches says so in the picture: nobody promises to pass words on to it (29.12).
    #[test]
    fn a_work_that_takes_no_words_says_so() {
        let now = 1_000_000;
        let none = |_: &Work| None;
        let works = [work("1", "Анализ видео", WorkState::Working, COMPUTER, now - 5 * MIN)];
        let watched = Sources { unheard: &|_| true, ..sources(COMPUTER, &works, &none, &[], now) };
        for reader in [Reader::Face, Reader::Sense] {
            assert!(block(reader, &watched).contains("watched only: words said here cannot reach it"));
            let heard = block(reader, &sources(COMPUTER, &works, &none, &[], now));
            assert!(heard.contains("Анализ видео") && !heard.contains("watched only"), "{heard}");
        }
    }

    /// Stage Б5 of docs/plans/sense-decision-models.md: what a reading at the door was sure of about the works stands
    /// in the face's picture, and in nobody else's.
    #[test]
    fn the_face_is_told_what_a_reading_was_sure_of_about_the_works() {
        let now = 1_000_000;
        let none = |_: &Work| None;
        let told = |act: &str| super::super::reading::Told {
            text: "что нового".into(),
            act: act.into(),
            p: 0.97,
            works: Vec::new(),
        };
        let home = Sources { read: Some(told("home")), ..sources(COMPUTER, &[], &none, &[], now) };
        let face = block(Reader::Face, &home);
        assert!(face.contains("«Чутьё» read the phrase being answered as no act on the works here (p 0.97)"), "{face}");
        assert!(!block(Reader::Sense, &home).contains("read the phrase being answered"));
        let new = Sources { read: Some(told("new")), ..sources(COMPUTER, &[], &none, &[], now) };
        assert!(block(Reader::Face, &new).contains("as a new task, apart from the works here (p 0.97)"));
        assert!(!block(Reader::Face, &sources(COMPUTER, &[], &none, &[], now)).contains("read the phrase"));
    }

    /// The hand check of 11.12, finding 13: «Чутьё» leaned to the agent under the bar and left the phrase to the face.
    /// The face's picture says so, and that it may hand it over after a tool that failed; the others' do not.
    #[test]
    fn the_face_is_told_when_the_sense_leaned_to_the_agent() {
        let now = 1_000 * MIN;
        let none = |_: &Work| None;
        use super::super::handover::{Judged, Lean};
        let leaned = Judged { text: "найди билеты".into(), p: 0.8, lean: Lean::Agent { bar: 0.85 } };
        let plain = sources(COMPUTER, &[], &none, &[], now);
        let leaning = Sources { judged: Some(leaned), ..sources(COMPUTER, &[], &none, &[], now) };
        let face = block(Reader::Face, &leaning);
        assert!(
            face.contains(
                "«Чутьё» leaned to giving the phrase being answered to the agent (p 0.80, under the bar of 0.85)"
            ),
            "{face}"
        );
        assert!(face.contains("hand it over with work_start"), "{face}");
        assert!(!block(Reader::Sense, &leaning).contains("leaned"));
        assert!(!block(Reader::Face, &plain).contains("leaned"));
    }

    /// The re-check of 11.12, N43: «Чутьё» judged a phrase like one this home corrected to «отвечать самой» `self` at p
    /// 0.99, and the face handed it to the agent on its own. The face's picture says «Чутьё» judged it the face's, names
    /// the home's corrections that taught it so, and keeps a hand-over for what its tools cannot do; the others' do not.
    #[test]
    fn the_face_is_told_when_the_sense_judged_the_phrase_its_own() {
        use super::super::handover::{Judged, Lean};
        let now = 1_000 * MIN;
        let none = |_: &Work| None;
        let corrected = "найди пять идей для выходных за городом и поставь их на стол";
        let judged = |corrections: Vec<String>| Judged {
            text: "найди пять идей для выходных у моря и поставь их на стол".into(),
            p: 0.99,
            lean: Lean::Face { corrections },
        };
        let taught =
            Sources { judged: Some(judged(vec![corrected.into()])), ..sources(COMPUTER, &[], &none, &[], now) };
        let face = block(Reader::Face, &taught);
        assert!(face.contains("«Чутьё» judged the phrase being answered yours to answer now (p 0.99)."), "{face}");
        assert!(
            face.contains(&format!(
                "This home corrected phrases like it to be answered by you, not the agent: «{corrected}»."
            )),
            "{face}"
        );
        assert!(face.contains("give it to the agent with work_start only when none of your tools can do it"), "{face}");
        assert!(!block(Reader::Sense, &taught).contains("judged"));
        let own = Sources { judged: Some(judged(Vec::new())), ..sources(COMPUTER, &[], &none, &[], now) };
        let face = block(Reader::Face, &own);
        assert!(face.contains("yours to answer now (p 0.99). Answer it with your tools"), "{face}");
        assert!(!face.contains("corrected"), "{face}");
    }

    /// Stage 5: the face's offer with the time it has left, then no longer open; a phrase that cut the answer is
    /// said to answer nothing before it. The ids are the works the picture names.
    #[test]
    fn an_offer_shows_its_time_and_a_cut_phrase_answers_nothing_before_it() {
        let now = 1_000 * MIN;
        let works = vec![work("1", "Рецепты", WorkState::Working, COMPUTER, now - 30 * MIN)];
        let none = |_: &Work| None;
        let mut picture = sources(COMPUTER, &works, &none, &[], now);
        picture.offer = Some(Offered {
            text: "Могу поручить агенту собрать план по дням.".into(),
            task: "собери план переезда по дням".into(),
            age_ms: 2 * MIN,
            left_ms: Some(8 * MIN),
        });
        let open = block(Reader::Face, &picture);
        assert!(
            open.contains("- Offered here 2 min ago, open for a yes 8 min more: «Могу поручить агенту собрать план по дням.» — a yes gives the agent «собери план переезда по дням» (work_start)."),
            "{open}"
        );
        picture.offer = Some(Offered { age_ms: 26 * MIN, left_ms: None, ..picture.offer.clone().unwrap() });
        picture.cut = true;
        let late = block(Reader::Sense, &picture);
        assert!(late.contains("- Offered here 26 min ago, no longer open:"), "{late}");
        assert!(late.contains("A bare yes answers nothing now"), "{late}");
        assert!(late.contains("cut it: read it on its own, it answers nothing said before it."), "{late}");
        assert_eq!(ids(&picture), ["1"]);
    }

    /// Finding 20: the speaker said the comedies; the picture names them, the face and the reader get the card whole.
    #[test]
    fn the_result_said_last_is_named_with_its_items_and_given_whole_while_hot() {
        let now = 1_000 * MIN;
        let works = vec![comedies(now)];
        let none = |_: &Work| None;
        let text = block(Reader::Face, &sources(KITCHEN, &works, &none, &[], now));
        assert!(text.starts_with("Recent on this device (a speaker)"), "{text}");
        assert!(
            text.contains(
                "- Said here 30 s ago: [р337] «Найди три комедии на вечер», done: «Три комедии на вечер: готово.». \
                 Items: «Не смотри наверх», «Мальчишник в Вегасе», «Отпуск по обмену»."
            ),
            "{text}"
        );
        assert!(text.contains("The result said here last (30 s ago), whole"), "{text}");
        assert!(text.contains("сатира о комете, которую никто не хочет замечать"), "the card whole: {text}");
        // «Чутьё» gets the names, not the card.
        let sense = block(Reader::Sense, &sources(KITCHEN, &works, &none, &[], now));
        assert!(sense.contains("Items: «Не смотри наверх»") && !sense.contains("сатира о комете"), "{sense}");
        // Ten minutes on, the result is not hot any more: named, not whole.
        let later = block(Reader::Face, &sources(KITCHEN, &works, &none, &[], now + HOT_MS));
        assert!(later.contains("[р337]") && !later.contains("whole"), "{later}");
        // Another device heard nothing of it.
        assert_eq!(block(Reader::Face, &sources("hall", &works, &none, &[], now)), "");
    }

    /// The hand check of 12.12 («запусти его» of an app the agent made was taken for «show»): with a work named here,
    /// the face reads what a phrase asks of its thing by its sense — to look at it, or a thing to be done with it that
    /// goes on its work — and asks back when unsure; «Чутьё» is told the same. With no work named, no such line.
    #[test]
    fn a_thing_made_is_looked_at_or_its_work_goes_on() {
        let now = 1_000 * MIN;
        let works = vec![comedies(now)];
        let none = |_: &Work| None;
        let face = block(Reader::Face, &sources(KITCHEN, &works, &none, &[], now));
        assert!(face.contains("to look at it, work_do show") && face.contains("(work_start, continues)"), "{face}");
        assert!(face.contains("Unsure: ask back"), "{face}");
        let sense = block(Reader::Sense, &sources(KITCHEN, &works, &none, &[], now));
        assert!(sense.contains("goes on with that work"), "{sense}");
        let nothing = block(Reader::Face, &sources(COMPUTER, &[], &none, &[], now));
        assert!(!nothing.contains("work_do show"), "{nothing}");
    }

    /// The re-check of 11.12, N48: what a device said or showed after a time, for its conversation's history — the
    /// oldest first, each with its items in order; on the computer a work that ended there was shown in the chat.
    #[test]
    fn what_a_device_said_after_a_time_names_each_result_with_its_items_in_order() {
        let now = 1_000 * MIN;
        let mut games = work("397", "Подбери три настольные игры", WorkState::Done, COMPUTER, now - 2 * MIN);
        games.result = Some(WorkResult {
            line: "Три игры на вечер: готово. Вот они.".into(), ..WorkResult::default()
        });
        games.ended_at = Some(now - MIN);
        games.card = Some(WorkCard {
            parts: serde_json::json!({ "items": [
                { "title": "Билет на поезд" }, { "title": "7 чудес" }, { "title": "Кодовые имена" }
            ]}),
            ..WorkCard::default()
        });
        let mut older = work("396", "Цвет стен", WorkState::Done, COMPUTER, now - 9 * MIN);
        older.result = Some(WorkResult { line: "Три цвета: готово.".into(), ..WorkResult::default() });
        older.ended_at = Some(now - 8 * MIN);
        let works = vec![games, older, comedies(now)];
        let chat = TalkOf::Person("p-1".into());
        let said = said_since(&works, &chat, COMPUTER, now - 10 * MIN, "р");
        let texts: Vec<&str> = said.iter().map(|shown| shown.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "(After this answer, shown in the chat: [р396] «Цвет стен», done: «Три цвета: готово.». Whole: \
                 the picture's result said last while it is hot, else work_open.)",
                "(After this answer, shown in the chat: [р397] «Подбери три настольные игры», done: «Три игры на \
                 вечер: готово.». Its items, in order: 1 «Билет на поезд», 2 «7 чудес», 3 «Кодовые имена». \
                 Whole: the picture's result said last while it is hot, else work_open.)",
            ]
        );
        assert_eq!(said[1].at, now - MIN);
        let later = said_since(&works, &chat, COMPUTER, now - 5 * MIN, "р");
        assert_eq!(later.len(), 1, "only what came after the time");
        let kitchen = said_since(&works, &TalkOf::Device(KITCHEN.into()), KITCHEN, 0, "р");
        assert!(kitchen.len() == 1 && kitchen[0].text.starts_with("(After this answer, said on this speaker: [р337]"));
    }

    /// The going works: each with its title, state and the agent's last step, «Чутьё»'s with how long it goes. The
    /// question open, and the phrases and what they began (finding 10: «Запускаю…» with no hand-over shows as «began
    /// no work»).
    #[test]
    fn the_works_going_the_question_open_and_what_each_phrase_began() {
        let now = 1_000 * MIN;
        let mut recipes = work("331", "Три рецепта ужина", WorkState::Working, COMPUTER, now - 5 * MIN);
        recipes.notes.push(note_of("и чтобы без мяса", Origin::computer(Activator::Button), now - 20_000));
        let mut box_work = work("332", "Сравнить ноутбуки", WorkState::Working, COMPUTER, now - 50_000);
        box_work.kind = crate::talk::works::APP.into();
        box_work.face = Some(Face::Widget);
        let works = vec![recipes, box_work];
        let step = |work: &Work| (work.id == "331").then(|| "Читаю страницу с рецептами".to_string());
        let phrases = vec![
            ("и чтобы без мяса".to_string(), now - 20_000),
            ("сравни три ноутбука".to_string(), now - 60_000),
            ("найди три фильма на вечер и поставь на стол".to_string(), now - 3 * MIN),
        ];
        let mut sources = sources(COMPUTER, &works, &step, &phrases, now);
        sources.question =
            Some(Open {
                text: Some("На стол или примерить?".into()), work: Some("329".into()), age_ms: 12_000
            });
        let sense = block(Reader::Sense, &sources);
        assert!(
            sense.contains(
                "- Going: [р331] «Три рецепта ужина», working for 5 min; last step: «Читаю страницу с рецептами»."
            ) && sense.contains("- Going: [р332] «Сравнить ноутбуки», working for 50 s."),
            "{sense}"
        );
        assert!(sense.contains("- Asked here 12 s ago, waits for the answer: «На стол или примерить?» (about [р329])."));
        assert!(
            sense.contains(
                "- Phrases here: «и чтобы без мяса» (20 s ago) added words to [р331]; «сравни три ноутбука» (1 min ago) \
                 began [р332]; «найди три фильма на вечер и поставь на стол» (3 min ago) began no work."
            ),
            "{sense}"
        );
        assert!(sense.contains("- Not here, the speaker's only: volume, playback, radio, music, tales, timers, alarms"));
        let face = block(Reader::Face, &sources);
        assert!(
            face.contains("- Going: [р331] «Три рецепта ужина», working; last step: «Читаю страницу с рецептами».")
                && face.contains("- Going: [р332] «Сравнить ноутбуки», working.")
                && !face.contains(" for 5 min"),
            "{face}"
        );
        // The computer's own line is always worth it: what it cannot do.
        let quiet = block(Reader::Face, &super::tests::sources(COMPUTER, &[], &step, &[], now));
        assert!(quiet.contains("timers") && quiet.lines().count() == 2, "{quiet}");
        assert!(quiet.contains("say plainly that it cannot be done here; never say it is done"), "{quiet}");
    }

    /// Stage 6: what the computer cannot do points to the home's speaker that can, named by its room.
    #[test]
    fn what_the_computer_cannot_do_points_to_the_speaker_that_can() {
        use crate::door::{hands::HandSpec, Device, Kind};
        let station = |device: &str, room: Option<&str>, groups: &[&str]| Device {
            device: device.into(),
            room: room.map(str::to_string),
            kind: Kind::Station,
            screen: false,
            speaker: true,
            hands: groups.iter().map(|group| HandSpec::group(group, group)).collect(),
            busy: false,
            plays: None,
            volume: None,
        };
        let computer = Device { kind: Kind::Computer, ..station(COMPUTER, None, &[]) };
        let kitchen = station("kitchen", Some("Кухня"), &["timers", "volume"]);
        assert_eq!(speaker_of(std::slice::from_ref(&computer), COMPUTER, None), None, "no speaker in the home");
        assert_eq!(
            speaker_of(&[computer.clone(), kitchen.clone()], COMPUTER, None).as_deref(),
            Some("the speaker (Кухня)")
        );
        assert_eq!(speaker_of(std::slice::from_ref(&kitchen), COMPUTER, Some("alarms")), None, "not its hand");
        assert_eq!(
            speaker_of(std::slice::from_ref(&kitchen), "kitchen", None),
            None,
            "the device itself does not count"
        );
        let three = [kitchen.clone(), station("hall", Some("Зал"), &["timers"]), station("bed", None, &["timers"])];
        assert_eq!(speaker_of(&three, COMPUTER, Some("timers")).as_deref(), Some("the speaker"));
        let now = 1_000 * MIN;
        let step = |_: &Work| None;
        let sources =
            Sources { speaker: speaker_of(&[kitchen], COMPUTER, None), ..sources(COMPUTER, &[], &step, &[], now) };
        let face = block(Reader::Face, &sources);
        assert!(
            face.contains(
                "say plainly that it cannot be done here and that they can ask you on the speaker (Кухня); never say it \
                 is done."
            ),
            "{face}"
        );
    }

    /// 31.12: a phone was told it is a speaker without a screen, and a computer that what plays is the speaker's only, so
    /// both refused to stop the kitchen's music. What the home's players do is told to both, and that they are told from
    /// here; a speaker acts itself.
    #[test]
    fn a_computer_and_a_phone_are_told_what_plays_in_the_home_and_that_it_is_ruled_from_here() {
        let now = 1_000 * MIN;
        let step = |_: &Work| None;
        let kitchen = playing("kitchen", "Кухня", "Jazz FM");
        for device in [COMPUTER, "phone:1"] {
            let sources = Sources { home: vec![kitchen.clone()], ..sources(device, &[], &step, &[], now) };
            let face = block(Reader::Face, &sources);
            assert!(face.contains("«Кухня» plays «Jazz FM», volume 4."), "{device}: {face}");
            let not_here = face.lines().find(|line| line.starts_with("- Not here")).unwrap_or_default();
            assert!(not_here.contains("alarms"), "{device}: {face}");
            assert!(!not_here.contains("playback") && !not_here.contains("volume"), "{device}: {face}");
            assert!(not_here.contains("that none of your tools does"), "{device}: {face}");
            assert_eq!(face.contains("(a phone, its chat on its screen)"), device != COMPUTER, "{face}");
        }
        let itself = Sources { home: vec![kitchen], ..sources("kitchen", &[], &step, &[], now) };
        assert_eq!(block(Reader::Face, &itself), "", "a speaker with nothing going on has no picture");
    }

    /// Stage 6, second half: a computer that rings its own timers has them «here too»; the rest stays the speaker's.
    #[test]
    fn a_computer_that_rings_its_timers_has_them_here_and_the_rest_stays_the_speaker_s() {
        let now = 1_000 * MIN;
        let step = |_: &Work| None;
        let sources = Sources { own: vec!["timers".into()], ..sources(COMPUTER, &[], &step, &[], now) };
        let face = block(Reader::Face, &sources);
        assert!(face.contains("- Here too, as on the speaker: timers.\n"), "{face}");
        let not_here = face.lines().find(|line| line.starts_with("- Not here")).unwrap_or_default();
        assert!(not_here.contains("alarms") && !not_here.contains("timers"), "{face}");
    }

    /// The owner's rule of 11.12 for finding 1: the picture is the one place that says what the computer has and
    /// lacks, and it is built from the capabilities, whatever the computer owns and with no speaker in the home too.
    /// Each capability of a speaker's own is «here too» while the computer holds it and «not here» while it does not;
    /// what is not here is said plainly to be undoable, and where a speaker can do it, that it can be asked there.
    #[test]
    fn the_computer_s_line_is_built_from_what_it_owns_with_a_speaker_or_none() {
        let now = 1_000 * MIN;
        let step = |_: &Work| None;
        let speakers: Vec<&str> =
            CAPABILITY_NAMES.iter().filter(|name| name.info().station).map(|name| name.as_str()).collect();
        let spoken = |names: &[&str]| names.iter().map(|name| name.replace('_', " ")).collect::<Vec<_>>();
        let listed = |face: &str, head: &str| -> Vec<String> {
            let Some(line) = face.lines().find_map(|line| line.strip_prefix(head)) else { return Vec::new() };
            line.split('.').next().unwrap_or_default().split(", ").map(str::to_string).collect()
        };
        for owned in std::iter::once(None).chain(speakers.iter().copied().map(Some)) {
            let own: Vec<&str> = owned.into_iter().collect();
            let lacks: Vec<&str> = speakers.iter().copied().filter(|name| !own.contains(name)).collect();
            for speaker in [None, Some("the speaker (Кухня)".to_string())] {
                let sources = Sources {
                    own: own.iter().map(|name| name.to_string()).collect(),
                    speaker: speaker.clone(),
                    ..sources(COMPUTER, &[], &step, &[], now)
                };
                let face = block(Reader::Face, &sources);
                assert_eq!(listed(&face, "- Here too, as on the speaker: "), spoken(&own), "{face}");
                assert_eq!(listed(&face, "- Not here, the speaker's only: "), spoken(&lacks), "{face}");
                assert!(face.contains("say plainly that it cannot be done here"), "{face}");
                assert_eq!(face.contains("they can ask you on the speaker (Кухня)"), speaker.is_some(), "{face}");
            }
        }
    }

    /// The hand check of 11.12, V2: a phrase heard by ear is marked so in the face's and «Чутьё»'s pictures, with
    /// the home's agents to read it against — on a speaker with nothing else to say too; a typed one is not.
    #[test]
    fn a_phrase_heard_by_ear_is_marked_and_a_typed_one_is_not() {
        let now = 1_000 * MIN;
        let none = |_: &Work| None;
        let ear = "speech recognition on this home's computer, gigaam-v3".to_string();
        let agents = vec!["Агент".to_string(), "Hermes".to_string()];
        for device in [COMPUTER, "kitchen"] {
            let typed = sources(device, &[], &none, &[], now);
            let heard =
                Sources { ear: Some(ear.clone()), agents: agents.clone(), ..sources(device, &[], &none, &[], now) };
            for reader in [Reader::Face, Reader::Sense] {
                assert!(!block(reader, &typed).contains("heard by ear"), "{device}");
                let picture = block(reader, &heard);
                assert!(picture.contains(&format!("heard by ear ({ear})")), "{device}: {picture}");
                assert!(picture.contains("The home's agents: Агент, Hermes."), "{device}: {picture}");
            }
            let face = block(Reader::Face, &heard);
            assert!(face.contains("ask back with your best guess"), "{face}");
            assert!(face.contains("own clean words of what was meant"), "{face}");
        }
    }

    /// The hand check of 11.12, finding 10 («как там рецепты?»): the recipes were said here and are hot, the shopping
    /// list and a session outside go on with no step yet, and four phrases were said. The face's picture names every
    /// work going, each in one short line, within the budget: the phrases go before them. What the check of the face's
    /// words gets is the picture's works with their state and result.
    #[test]
    fn every_work_going_is_named_step_or_none_within_the_budget() {
        let now = 1_000 * MIN;
        let mut outside = work("350", "Claude Code: сайт", WorkState::Working, COMPUTER, now - 120 * MIN);
        outside.outside = true;
        let mut recipes = work("353", "Найди три рецепта ужина", WorkState::Done, COMPUTER, now - 8 * MIN);
        let line = "Три рецепта ужина: готово. Паста с томатами, курица с рисом и овощной суп — всё в карточке.";
        recipes.result = Some(WorkResult { line: line.into(), ..WorkResult::default() });
        recipes.ended_at = Some(now - 2 * MIN);
        recipes.card = Some(WorkCard {
            parts: serde_json::json!({ "items": [
                { "title": "Паста с томатами" }, { "title": "Курица с рисом" }, { "title": "Овощной суп" }
            ]}),
            words: "Паста с томатами — 20 минут.\nКурица с рисом — 40 минут.\nОвощной суп — 30 минут.".into(),
            at: now - 2 * MIN,
            ..WorkCard::default()
        });
        let shopping = work("354", "Составь список покупок по рецептам", WorkState::Working, COMPUTER, now - 30_000);
        let works = vec![outside, recipes, shopping];
        let none = |_: &Work| None;
        let phrases: Vec<(String, u64)> = [
            ("как там рецепты и что с покупками, и как там сайт, который правит агент?", 2_000),
            ("составь список покупок по этим рецептам, чтобы хватило на всю неделю", 40_000),
            ("найди три рецепта ужина, быстрых и без мяса, на каждый будний вечер", 8 * MIN),
            ("и посмотри, что агент делает с сайтом, правит ли он шапку и стили", 9 * MIN),
        ]
        .into_iter()
        .map(|(text, ago)| (text.to_string(), now - ago))
        .collect();
        let sources = Sources {
            speaker: Some("the speaker (Кухня)".into()),
            ..sources(COMPUTER, &works, &none, &phrases, now)
        };
        let face = block(Reader::Face, &sources);
        let picture = face.split("\nThe result said here last").next().unwrap();
        assert!(picture.contains("- Going: [р354] «Составь список покупок по рецептам», working."), "{face}");
        assert!(picture.contains("- Going: [р350] «Claude Code: сайт», working."), "{face}");
        assert!(
            picture.contains(
                "- Said here 2 min ago: [р353] «Найди три рецепта ужина», done: «Три рецепта ужина: готово.»"
            ),
            "{face}"
        );
        assert!(!picture.contains("- Phrases here:"), "the phrases go before the works going: {face}");
        assert!(tokens(picture) <= BUDGET, "{} tokens: {picture}", tokens(picture));
        assert!(face.contains("курица с рисом и овощной суп — всё в карточке"), "the hot result whole: {face}");
        // What plays in the home is told beside it, and no line about the works goes for that.
        let home = vec![playing("kitchen", "Кухня", "Jazz FM"), playing("hall", "Зал", "Rock FM")];
        let there = sources.speaker.clone();
        let beside = Sources { speaker: there, home, ..self::sources(COMPUTER, &works, &none, &phrases, now) };
        let with_players = block(Reader::Face, &beside);
        for line in picture.lines().filter(|line| !line.starts_with("- Not here")) {
            assert!(with_players.lines().any(|kept| kept == line), "«{line}» is gone: {with_players}");
        }
        assert!(with_players.contains("«Зал» plays «Rock FM»"), "{with_players}");

        // Finding 28 of the hand checks of 26.12: «ждёт разрешения», said of a session that did, was taken for a claim
        // with no receipt, since the check was not shown where the work stands.
        let waits = |work: &Work| (work.id == "354").then(|| "Ждёт вашего ответа в терминале.".to_string());
        let shown = shown(&works, &ids(&sources), "р", waits);
        assert_eq!(
            shown,
            "- [р354] «Составь список покупок по рецептам»: working; now: «Ждёт вашего ответа в терминале.»\n- [р350] «Claude Code: сайт»: working\n- [р353] \
             «Найди три рецепта ужина»: done; result: «Три рецепта ужина: готово. Паста с томатами, курица с рисом и \
             овощной суп — всё в карточке.»"
        );
    }

    #[test]
    fn a_result_s_first_phrase_ends_with_its_first_sentence() {
        assert_eq!(first_phrase("Три рецепта: готово. Паста, суп."), "Три рецепта: готово.");
        assert_eq!(first_phrase("Готово!  Всё в   карточке."), "Готово!");
        assert_eq!(first_phrase("Цена 3.5 тысячи, всё в карточке"), "Цена 3.5 тысячи, всё в карточке");
        assert_eq!(first_phrase("तीन होटल मिले। सब नदी के पास।"), "तीन होटल मिले।");
        assert_eq!(first_phrase("تین ہوٹل ملے۔ سب دریا کے پاس۔"), "تین ہوٹل ملے۔");
        assert_eq!(first_phrase("找到三家酒店。都在河边。"), "找到三家酒店。");
        assert!(first_phrase(&"слово ".repeat(60)).chars().count() <= FIRST);
    }

    /// The block keeps to its budget whatever goes on: the items go first, then the oldest results and the phrases.
    #[test]
    fn keeps_to_its_budget_by_tokens() {
        let now = 1_000 * MIN;
        let mut works: Vec<Work> = (1..=20)
            .map(|n| {
                let mut said = comedies(now - n * 1000);
                said.id = n.to_string();
                said.title = format!("Длинное название работы номер {n}, чтобы строка была подлиннее");
                said
            })
            .collect();
        for n in 21..=30 {
            works.push(work(&n.to_string(), "Идёт работа с длинным названием", WorkState::Working, KITCHEN, now - MIN));
        }
        let step = |_: &Work| Some("Шаг агента: читаю очень длинную страницу с подробностями".repeat(3));
        let phrases = vec![("фраза ".repeat(30), now - 1000), ("другая фраза ".repeat(30), now - 2000)];
        let sense = block(Reader::Sense, &sources(KITCHEN, &works, &step, &phrases, now));
        assert!(tokens(&sense) <= BUDGET, "{} tokens: {sense}", tokens(&sense));
        let face = block(Reader::Face, &sources(KITCHEN, &works, &step, &phrases, now));
        let picture = face.split("\nThe result said here last").next().unwrap();
        assert!(tokens(picture) <= BUDGET, "{} tokens: {picture}", tokens(picture));
        assert!(face.chars().count() <= picture.chars().count() + HOT_CHARS + 200, "the hot result is capped");
    }

    #[test]
    fn a_work_whole_has_what_was_asked_its_card_result_and_things() {
        let now = 1_000 * MIN;
        let mut films = comedies(now);
        films.made.push(Made { kind: "card".into(), id: "337".into(), title: "Три комедии".into(), at: now });
        let text = whole(&films, "р", OPEN_CHARS);
        assert!(text.starts_with("[р337] «Найди три комедии на вечер», done"), "{text}");
        assert!(text.contains("Asked: «Найди три комедии на вечер»") && text.contains("Its card:\n«Не смотри наверх»"));
        assert!(text.contains("Made: card «Три комедии» (337)."), "{text}");
        assert!(whole(&films, "р", 50).chars().count() <= 50);
    }
}
