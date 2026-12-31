//! An honest «Готово» and the question at the end (docs/plans/audio-interface.md, «Честное «Готово» и вопрос в
//! конце», «На стол голосом», «Правка вещи на столе»).
//!
//! - The line is the gateway's, from the title, the manifest and the install's plan — never the agent's words: «Испанский:
//!   готово. На стол или примерить?», «…Нужен ключ Todoist…», «…Будет ходить на api.todoist.com…»; «не доделано.
//!   Продолжить?»; «не получилось. Подробности в чате.». A new version of a thing on the desk that passes its check
//!   and asks for nothing new goes there at once: «Испанский: слова крупнее. На столе.»; one that asks — «…Применить?».
//! - It is said where the work was asked: a station says it when it is free (up to ten minutes); a line it did not say
//!   to its end (cut by «стоп», the station busy) is said once more after the device's next conversation. The
//!   computer's panel says its own (`work.changed`). The tile waits on the desk in any case.
//! - The answer, without the wake word, goes to the device's question (asked.rs): «да» puts it on the desk — the rights
//!   and hosts were named in the question, dangerous ones stay the panel's, a key nobody filled in leaves it on the
//!   desk «ждёт ключ» with the panel's window open; «примерить», «нет», «в черновики», «подробнее», «переделай…»,
//!   «удали» → «Удалить черновик?». What the pack cannot read is not the question's.

use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::allow::{Refused, Yes};
use super::asked::{Kind, Pending, ANSWER_FOR};
use super::executor::{ByVoice, Put, Told};
use super::layer::TalkLayer;
use super::origin::{Origin, COMPUTER};
use super::pack::{self, fill, Pack};
use super::retold::Outside;
use super::system::HowFar;
use super::work_tools::MAKE_PROJECT;
use super::work_tools::{in_sentence, Refusal};
use super::works::{End, Face, Outcome, Question, Work, WorkResult, WorkState};
use crate::core::events::GatewayEvent;
use crate::core::requests::{RequestKind, RequestStatus};
use crate::door::Notice;
use crate::utils::time::now_ms;

/// A busy station has «Готово» wait this long at most, asked again every so often.
const READY_WAITS: Duration = Duration::from_secs(10 * 60);
const BUSY_POLL: Duration = Duration::from_secs(2);
/// «Верни как было» undoes a new version put on the desk by voice this recently.
pub const UNDO_MS: u64 = 15 * 60_000;

/// An answer to the layer's question, as the pack reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "camelCase")]
pub enum Answer {
    Yes,
    Fit,
    No,
    Park,
    Details,
    Redo {
        text: String,
    },
    Drop,
    /// To «Поправить … или новую?»: a new thing.
    New,
    /// To «Поправить … или новую?»: a new version of that thing.
    Edit,
    /// To «Какую: … или …?»: the thing named so (0 — the first; `usize::MAX` — the last).
    Choice(usize),
    /// To a work's «подождать или остановить?»: it waits.
    Wait,
    /// To the same question, or to a work's budget question: it stops.
    Stop,
    /// To a work's «бюджет кончился: добавить ещё или остановить?»: as much again.
    Raise,
    /// To a limit's question: the cheaper set offered (stage 5 of docs/plans/work-systems.md).
    Switch,
    /// To a limit's question: the work goes to that system, with what is done.
    HandTo {
        to: String,
    },
    /// To a question of the account at DuoWave: the person's own key pays for the tasks until the budget is full
    /// again (docs/plans/cloud-subscription.md, stage 3).
    OwnKey,
    /// To the same question, in words only: buy tokens or change the plan. The home says where, since a page of the
    /// cabinet opens on a screen.
    Buy,
    /// A yes to a dangerous question that named the act («да, оплати»), and who read it so. Made only by talk/allow.rs:
    /// it comes in from nowhere, neither as a tap's word nor in a record.
    #[serde(skip)]
    Allow {
        by: super::allow::By,
    },
}

impl Answer {
    /// The word a tap carries for this answer (`with.answer`, and `with.to` for a hand-over): a question's buttons
    /// send it, and `of_word` reads it back. None for an answer only a phrase gives.
    pub fn word(&self) -> Option<&'static str> {
        match self {
            Answer::Yes => Some("yes"),
            Answer::Fit => Some("fit"),
            Answer::No => Some("no"),
            Answer::Park => Some("park"),
            Answer::Details => Some("details"),
            Answer::Switch => Some("switch"),
            Answer::HandTo { .. } => Some("hand"),
            Answer::OwnKey => Some("own"),
            Answer::Wait => Some("wait"),
            Answer::Redo { .. }
            | Answer::Drop
            | Answer::New
            | Answer::Edit
            | Answer::Choice(_)
            | Answer::Stop
            | Answer::Raise
            | Answer::Buy
            | Answer::Allow { .. } => None,
        }
    }

    /// The answer a tap's word gives; `to` is whom «hand» hands the work to. None for a word no tap sends.
    pub fn of_word(word: &str, to: Option<&str>) -> Option<Answer> {
        Some(match word {
            "yes" => Answer::Yes,
            "fit" => Answer::Fit,
            "no" => Answer::No,
            "park" => Answer::Park,
            "details" => Answer::Details,
            "switch" => Answer::Switch,
            "hand" => Answer::HandTo { to: to.unwrap_or_default().to_string() },
            "own" => Answer::OwnKey,
            "wait" => Answer::Wait,
            _ => return None,
        })
    }
}

impl Answer {
    /// An agreement to «Запуск платный: … Запускать?».
    fn agrees_to_run(&self) -> bool {
        matches!(self, Answer::Yes | Answer::Fit | Answer::Edit | Answer::New)
    }
}

/// What the pack reads in a phrase said to the question; None — not the question's.
pub fn answer_of(pack: &Pack, normalized: &str) -> Option<Answer> {
    let answers = &pack.work.rules.answers;
    let text = normalized.trim();
    let any = |patterns: &[&str]| {
        patterns.iter().any(|pattern| regex::Regex::new(pattern).is_ok_and(|rule| rule.is_match(text)))
    };
    if any(answers.drop) {
        return Some(Answer::Drop);
    }
    if any(answers.park) {
        return Some(Answer::Park);
    }
    if let Some(at) = answers.choices.iter().position(|pattern| any(&[pattern])) {
        return Some(Answer::Choice(if at == 3 { usize::MAX } else { at }));
    }
    if any(answers.switch) {
        return Some(Answer::Switch);
    }
    let hand = answers.hand.iter().find_map(|pattern| {
        let found = regex::Regex::new(pattern).ok()?.captures(text)?;
        Some(found.name("to")?.as_str().trim().to_string())
    });
    if let Some(to) = hand.filter(|to| !to.is_empty()) {
        return Some(Answer::HandTo { to });
    }
    if any(answers.new) {
        return Some(Answer::New);
    }
    if any(answers.edit) {
        return Some(Answer::Edit);
    }
    if any(answers.wait) {
        return Some(Answer::Wait);
    }
    if any(answers.stop) {
        return Some(Answer::Stop);
    }
    if any(answers.raise) {
        return Some(Answer::Raise);
    }
    if any(answers.yes) {
        return Some(Answer::Yes);
    }
    if any(answers.fit) {
        return Some(Answer::Fit);
    }
    if any(answers.no) {
        return Some(Answer::No);
    }
    if any(answers.details) {
        return Some(Answer::Details);
    }
    answers.redo.iter().find_map(|pattern| {
        let found = regex::Regex::new(pattern).ok()?.captures(text)?;
        Some(Answer::Redo { text: found.name("text")?.as_str().trim().to_string() })
    })
}

/// Whether an open question would take these words for its answer, in any language the home holds: a card's button must
/// never say them, as a press sends them as the person's own (docs/plans/chat-flow.md, section 2).
pub fn answers_a_question(text: &str) -> bool {
    let plain = super::rules::words_of(&crate::memory::text::normalize(text));
    pack::held().into_iter().any(|pack| {
        let answer = answer_of(pack, &plain).filter(|answer| !matches!(answer, Answer::Redo { .. }));
        let words = crate::thinking::words::of(pack.language);
        // «Оплатить» on a card would be the yes that names the act.
        let allows = || {
            super::allow::Act::all().any(|act| {
                matches!(super::allow::read(pack, act, text), super::allow::Read::Allow | super::allow::Read::Bare)
            })
        };
        answer.is_some()
            || allows()
            || words.bare(text).is_some()
            || words.reply(text) == crate::thinking::words::Reply::Yes
    })
}

/// The answer to «Что-то ещё добавить?» (owner 20.11): a «нет» in any words — «нет, не надо», «ничего», «так оставь»,
/// «продолжай» — is «nothing to add», the work goes on (`No`); only words of stopping stop it (`Drop`); a lone «да»
/// asks what (`Yes`); anything else is the addition (`Redo`), without its «да, …». None — nothing said.
pub fn extra_answer(pack: &Pack, normalized: &str) -> Option<Answer> {
    let answers = &pack.work.rules.answers;
    let text = normalized.trim();
    if text.is_empty() {
        return None;
    }
    let found = |patterns: &[&str]| {
        patterns.iter().any(|pattern| regex::Regex::new(pattern).is_ok_and(|rule| rule.is_match(text)))
    };
    if found(answers.halt) {
        return Some(Answer::Drop);
    }
    if found(answers.add_yes) {
        return Some(Answer::Yes);
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.iter().all(|word| answers.enough.contains(word)) {
        return Some(Answer::No);
    }
    let lead = words.iter().take_while(|word| answers.lead.contains(word)).count();
    Some(Answer::Redo { text: words[lead..].join(" ") })
}

/// What is said of a thing put on the desk, and whether it is there.
/// What became of the thing, in the pack's words. A theme on the desk is a theme applied: the panel applies it on the
/// work's «decided» (voice/flow.tsx), so «На столе» would be the wrong word (test 19.11, remark 7).
/// A failed run's cause in words the person can act on, when the model's error names one: money, a rate limit, a key.
/// Anything else stays «подробности в пульте».
pub fn failure_why<'a>(error: &str, say: &'a super::pack::SayWords) -> Option<&'a str> {
    if MONEY.is_match(error) {
        Some(say.why_money)
    } else if RATE.is_match(error) {
        Some(say.why_rate)
    } else if KEY.is_match(error) {
        Some(say.why_key)
    } else {
        None
    }
}

/// The model's error says its key is out of money: OpenAI's 429 «insufficient_quota», a 402, «no credits».
static MONEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b402\b|insufficient|no credits|credit balance|billing|quota").expect("a valid pattern")
});
/// A rate limit, money apart (checked after `MONEY`).
static RATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b429\b|rate.?limit|too many requests").expect("a valid pattern"));
/// The key refused or missing.
static KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b40[13]\b|no api key|invalid.{0,10}api.?key|unauthori[sz]ed").expect("a valid pattern")
});

/// The line of a ready thing not on the desk yet, and what it waits for first (the owner's word of 12.12). Asked in the
/// chat, a thing that waits for keys or fields says so and their form comes first: «На стол или примерить?» is asked
/// once they are filled in (`TalkLayer::filled`). A station cannot type a key: there it is asked at once, as before,
/// and its «да» puts the thing on the desk waiting for them. `app`: switched on, with what it can do; `theme`: applied.
fn ready_ask(
    say: &super::pack::SayWords,
    work: &Work,
    facts: &super::executor::Facts,
    title: &str,
    app: bool,
    theme: bool,
) -> (String, Option<super::works::Fill>) {
    if !facts.needs.is_empty() && !facts.installed && work.device() == COMPUTER {
        let needs: Vec<String> = facts.needs.iter().map(|need| in_sentence(need)).collect();
        let line = fill(say.fill_first, &[("title", title), ("needs", &needs.join(", "))]);
        return (line, Some(super::works::Fill { needs: facts.needs.clone(), keys: facts.needs_keys }));
    }
    let ready = fill(say.ready_line, &[("title", title)]);
    let hosts = match facts.hosts.as_slice() {
        [] => String::new(),
        hosts => fill(say.hosts, &[("hosts", &hosts.join(", "))]),
    };
    let can = match facts.about.as_deref().map(str::trim).filter(|about| !about.is_empty()) {
        Some(about) if app => fill(say.can, &[("what", &in_sentence(about.trim_end_matches('.')))]),
        _ => String::new(),
    };
    let question = if theme {
        say.theme_or_fit
    } else if app {
        say.enable_q
    } else {
        say.desk_or_fit
    };
    (format!("{ready}{can}{}{hosts}{question}", say.needs.said(&facts.needs)), None)
}

fn desk_words(say: &super::pack::SayWords, put: Put, theme: bool) -> (String, bool) {
    match put {
        Put::OnDesk { needs, .. } if needs.is_empty() && theme => (say.theme_on.to_string(), true),
        Put::OnDesk { needs, .. } if needs.is_empty() => (say.on_desk.to_string(), true),
        Put::OnDesk { needs, open } => {
            let needs: Vec<String> = needs.iter().map(|need| in_sentence(need)).collect();
            let template = if open { say.on_desk_needs_open } else { say.on_desk_needs_tile };
            (fill(template, &[("needs", &needs.join(", "))]), true)
        }
        Put::Off { why } => (fill(say.not_on, &[("why", why.trim_end_matches('.'))]), false),
        Put::Approve { open } => (if open { say.approve_open } else { say.approve_tile }.to_string(), false),
        Put::Dangerous { open } => (if open { say.dangerous_open } else { say.dangerous_tile }.to_string(), false),
        Put::Shown { open } => (if open { say.shown } else { say.tile_waits }.to_string(), false),
        Put::Parked => (say.parked.to_string(), false),
        Put::Deleted => (say.deleted.to_string(), false),
        Put::InSystem { system } => (fill(say.opened_in, &[("system", &system)]), false),
        Put::NoOpen { system } => (fill(say.no_open, &[("system", &system)]), false),
    }
}

impl TalkLayer {
    /// A run ended with something to say: its line and question, on their own task (the facts read the install's
    /// plan).
    pub(super) fn finished(self: &Arc<Self>, work: Work) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            self.told(&work, work.state.as_str());
            return;
        };
        let layer = self.clone();
        handle.spawn(async move { layer.finish(work).await });
    }

    async fn finish(self: Arc<Self>, work: Work) {
        let pack = pack::of(self.lang_of_work(&work));
        let say = &pack.work.say;
        let title = work.title.clone();
        let Some(executor) = self.executor(&work.executor) else { return };
        // An agent's work that made a draft at the bench ends by what the draft is (stage 3).
        if work.bench_draft().is_some() && self.finish_made(&work).await {
            return;
        }
        // A work system's work ends as a background one: its summary from the system, «подробнее» for the rest. So
        // does a command on the screen: «Управление экраном»'s last words.
        if matches!(
            work.kind.as_str(),
            super::works::TOOL | super::works::TASK | super::works::SYSTEM | super::works::TOUCH
        ) {
            // What of its end is said, in the work's language (layer 6's gate for outside text, retold.rs).
            let told = executor.told(&work).unwrap_or_default();
            let said = self.end_words(&work, &told).await;
            return self.finish_background(work, executor, told, said);
        }
        if work.kind == super::works::FOLDER {
            return self.finish_folder(work, executor);
        }
        let planned_home = self.planned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&work.id);
        let planned = planned_home.is_some();
        let mut fills = None;
        let (line, kind, end) = match work.state {
            WorkState::Failed => {
                // DuoWave's budget has words of its own: which one, and when it is full again.
                let error = executor.facts(&work).await.failure;
                let why = error.as_deref().and_then(|error| failure_why(error, say));
                let held = error.as_deref().and_then(|error| self.account_why(error));
                let line = match (why, work.result.as_ref().map(|result| result.line.trim())) {
                    _ if held.is_some() => {
                        fill(say.failed_why_line, &[("title", &title), ("why", held.as_deref().unwrap_or_default())])
                    }
                    (Some(why), _) => fill(say.failed_why_line, &[("title", &title), ("why", why)]),
                    // The run's own words of why it ended, when it said them.
                    (None, Some(said)) if !said.is_empty() => {
                        fill(say.failed_why_line, &[("title", &title), ("why", said.trim_end_matches('.'))])
                    }
                    _ => fill(say.failed_line, &[("title", &title)]),
                };
                (line, None, None)
            }
            WorkState::Unfinished => {
                let facts = executor.facts(&work).await;
                if facts.overthought {
                    // The model's thinking took its answer whole: «не доделано», and why.
                    (fill(say.overthought_line, &[("title", &title)]), Some(Kind::Unfinished), None)
                } else if facts.unchanged {
                    // A run that changed nothing is no «не доделано» either: what to do is asked, the next phrase
                    // says it.
                    (fill(say.unchanged_line, &[("title", &title)]), None, None)
                } else {
                    (fill(say.unfinished_line, &[("title", &title)]), Some(Kind::Unfinished), None)
                }
            }
            // «На стол» was said while it was being made: there now, nothing asked.
            _ if planned && !work.again => {
                let by = ByVoice {
                    device: work.device().to_string(),
                    who: work.origin.who.clone(),
                    home: planned_home.unwrap_or(false),
                };
                let ready = fill(say.ready_line, &[("title", &title)]);
                match executor.put(&work, End::Desk, by).await {
                    Ok(put) => {
                        let (words, on_desk) = desk_words(say, put, work.face == Some(Face::Theme));
                        (format!("{ready} {words}"), None, on_desk.then_some(End::Desk))
                    }
                    Err(why) => (
                        format!("{ready} {}", fill(say.failed, &[("why", &super::work_tools::clause(&why))])),
                        None,
                        None,
                    ),
                }
            }
            _ => {
                let facts = executor.facts(&work).await;
                let hosts = match facts.hosts.as_slice() {
                    [] => String::new(),
                    hosts => fill(say.hosts, &[("hosts", &hosts.join(", "))]),
                };
                let changed = fill(say.changed, &[("title", &title), ("text", &in_sentence(&work.brief))]);
                if work.again && facts.installed {
                    // A new version of a thing on the desk: there at once when it asks for nothing new.
                    let clean = facts.ready && facts.rights.is_empty() && facts.hosts.is_empty() && !facts.dangerous;
                    let by = ByVoice { device: work.device().to_string(), who: work.origin.who.clone(), home: false };
                    let put = if clean { executor.put(&work, End::Desk, by).await.ok() } else { None };
                    match put {
                        Some(Put::OnDesk { .. }) => {
                            self.edited(work.device(), work.target.as_deref().unwrap_or_default());
                            (format!("{changed} {}", say.on_desk), None, Some(End::Desk))
                        }
                        _ => (format!("{changed}{hosts}{}", say.apply), Some(Kind::Apply), None),
                    }
                } else {
                    // A theme is applied, not put on the desk: its own question (test 19.11, remark 7).
                    let (line, waits) = ready_ask(say, &work, &facts, &title, false, work.face == Some(Face::Theme));
                    fills = waits;
                    (line, Some(Kind::Ready), None)
                }
            }
        };
        let until = now_ms() + ANSWER_FOR.as_millis() as u64;
        let question = kind.map(|kind| Question { fill: fills, ..Question::new(line.clone(), until, kind) });
        let state = work.state;
        let Some(work) = self.works.update(&work.id, |work| {
            work.result = Some(WorkResult { line: line.clone(), end, ..WorkResult::default() });
            work.question = question;
            work.said_at = None;
            if end == Some(End::Desk) {
                work.state = WorkState::Done;
            }
        }) else {
            return;
        };
        self.told(&work, if end.is_some() { "done" } else { state.as_str() });
        self.ready_aloud(&work);
    }

    /// An agent's work that made a draft at the bench ends by what the draft is (stage 3 of
    /// docs/plans/agent-first-decisions.md; decision 7 of the hand check of 09.12): the gateway checks the draft as it
    /// checks the Workshop's own run, and asks what the Workshop's work asks — a widget or a game «На стол или
    /// примерить?», a theme «Применить тему?», an app «Включить?» with what it can do and asks for — or says «не
    /// доделано», «ничего не поменялось». The line and its question go where the work was asked, by voice on a speaker;
    /// the answer is the draft's (`keeper`). False: nothing of the draft's to say (the agent failed, the draft is
    /// gone): the background end says it.
    async fn finish_made(self: &Arc<Self>, work: &Work) -> bool {
        let Some((keeper, view)) = self.keeper(work) else { return false };
        let Some(draft) = work.bench_draft().cloned() else { return false };
        let told = self.executor(&work.executor).and_then(|executor| executor.told(work)).unwrap_or_default();
        // Every draft it made ends its run; the last is the thing shown.
        for other in work.made.iter().filter(|made| super::works::made::is_draft(&made.kind) && made.id != draft.id) {
            keeper.settle(&other.id, work.state, None).await;
        }
        let Some(settled) = keeper.settle(&draft.id, work.state, told.summary.as_deref()).await else { return false };
        let facts = keeper.facts(&view).await;
        // A task that failed is said as failed, unless the thinking took the agent's answer: its draft says why.
        if work.state == WorkState::Failed && !(settled == WorkState::Unfinished && facts.overthought) {
            return false;
        }
        let pack = pack::of(self.lang_of_work(work));
        let say = &pack.work.say;
        // The thing is called what its maker named it.
        let title = Some(draft.title.trim()).filter(|title| !title.is_empty()).unwrap_or(&work.title).to_string();
        let planned_home = self.planned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&work.id);
        let planned = planned_home.is_some();
        let by = ByVoice {
            device: work.device().to_string(),
            who: work.origin.who.clone(),
            home: planned_home.unwrap_or(false),
        };
        let theme = view.face == Some(Face::Theme);
        let mut fills = None;
        let (line, kind, end, state) = match settled {
            // A new version put on the desk at once (the full mode).
            WorkState::Done => {
                self.edited(work.device(), &draft.id);
                (fill(pack.work.build.updated, &[("title", &title)]), None, Some(End::Desk), WorkState::Done)
            }
            WorkState::Unfinished => {
                let line = if facts.overthought {
                    fill(say.overthought_line, &[("title", &title)])
                } else if facts.unchanged {
                    fill(say.unchanged_line, &[("title", &title)])
                } else {
                    fill(say.unfinished_line, &[("title", &title)])
                };
                let kind = (!facts.unchanged || facts.overthought).then_some(Kind::Unfinished);
                (line, kind, None, WorkState::Unfinished)
            }
            WorkState::Ready => {
                let ready = fill(say.ready_line, &[("title", &title)]);
                let hosts = match facts.hosts.as_slice() {
                    [] => String::new(),
                    hosts => fill(say.hosts, &[("hosts", &hosts.join(", "))]),
                };
                let clean = facts.rights.is_empty() && facts.hosts.is_empty() && !facts.dangerous;
                if planned || (facts.installed && clean) {
                    // «На стол» said while it was made, or a new version of a thing on the desk that asks for nothing
                    // new: there at once.
                    match keeper.put(&view, End::Desk, by).await {
                        Ok(put) => {
                            if facts.installed {
                                self.edited(work.device(), &draft.id);
                            }
                            let (words, on_desk) = desk_words(say, put, theme);
                            let end = on_desk.then_some(End::Desk);
                            let state = if on_desk { WorkState::Done } else { WorkState::Ready };
                            (format!("{ready} {words}"), None, end, state)
                        }
                        Err(why) => (
                            format!("{ready} {}", fill(say.failed, &[("why", &super::work_tools::clause(&why))])),
                            None,
                            None,
                            WorkState::Ready,
                        ),
                    }
                } else if facts.installed {
                    (format!("{ready}{hosts}{}", say.apply), Some(Kind::Apply), None, WorkState::Ready)
                } else {
                    // An app is switched on, with what it can do; a theme applied; a widget or a game put on the desk.
                    let app = draft.kind == super::works::made::APP;
                    let (line, waits) = ready_ask(say, work, &facts, &title, app, theme);
                    fills = waits;
                    (line, Some(Kind::Ready), None, WorkState::Ready)
                }
            }
            // Failed or stopped at the bench: the background end says it.
            _ => return false,
        };
        let until = now_ms() + ANSWER_FOR.as_millis() as u64;
        let question = kind.map(|kind| Question { fill: fills, ..Question::new(line.clone(), until, kind) });
        let Some(work) = self.works.update(&work.id, |work| {
            work.title = title.clone();
            work.result = Some(WorkResult {
                line: line.clone(),
                end,
                summary: told.summary.clone(),
                data: told.data.clone(),
                ..WorkResult::default()
            });
            work.question = question;
            work.said_at = None;
            work.state = state;
            work.ended_at.get_or_insert(now_ms());
        }) else {
            return true;
        };
        self.told(&work, if end.is_some() { "done" } else { work.state.as_str() });
        self.ready_aloud(&work);
        true
    }

    /// What a ready thing waited for was filled in from the chat's form (client/chat.rs): its work's question follows —
    /// what is still left, or, once nothing is, the question any ready thing asks («…: готово. На стол или
    /// примерить?»), said where the work was asked. The work's id, when it was a work's thing.
    pub async fn filled(self: &Arc<Self>, target: &str) -> Option<String> {
        let work = self
            .works
            .all(None, None)
            .into_iter()
            .filter(|work| work.question.as_ref().is_some_and(|question| question.fill.is_some()))
            .find(|work| {
                work.bench_draft().map(|draft| draft.id.as_str()).or(work.target.as_deref()) == Some(target)
            })?;
        let (keeper, view) = self.keeper(&work)?;
        let facts = keeper.facts(&view).await;
        let pack = pack::of(self.lang_of_work(&work));
        let app = work.bench_draft().is_some_and(|draft| draft.kind == super::works::made::APP);
        let theme = view.face == Some(Face::Theme);
        let (line, fills) = ready_ask(&pack.work.say, &work, &facts, &work.title, app, theme);
        let asks = fills.is_none();
        let until = now_ms() + ANSWER_FOR.as_millis() as u64;
        let id = work.id.clone();
        let work = self.works.update(&id, |work| {
            work.question = Some(Question { fill: fills.clone(), ..Question::new(line.clone(), until, Kind::Ready) });
            if let Some(result) = work.result.as_mut() {
                result.line = line.clone();
            }
            work.said_at = None;
        })?;
        if asks {
            self.told(&work, work.state.as_str());
            self.ready_aloud(&work);
        }
        Some(id)
    }

    /// The drafts an agent's work made at the bench, once the work ended with nothing to ask (stopped, cut): their runs
    /// end too, so no tile says «делаю» of a work that is over.
    pub(super) fn settle_made(self: &Arc<Self>, work: &Work) {
        if work.bench_draft().is_none() {
            return;
        }
        let (Some((keeper, _)), Ok(handle)) = (self.keeper(work), tokio::runtime::Handle::try_current()) else {
            return;
        };
        let (state, drafts): (WorkState, Vec<String>) = (
            work.state,
            work.made
                .iter()
                .filter(|made| super::works::made::is_draft(&made.kind))
                .map(|made| made.id.clone())
                .collect(),
        );
        handle.spawn(async move {
            for draft in drafts {
                keeper.settle(&draft, state, None).await;
            }
        });
    }

    /// After a start (docs/plans/always-on.md, section 10): the works the stop cut. One whose executor resumes its own
    /// session goes on by itself, where it was and as the same work, as after a pause (`pause.rs`): an agent in a folder
    /// by `--resume`, an agent of its own by its session, once it is there (`go_on_waiting`). A thing of the workshop is asked about once, as a work not finished is:
    /// «…: работа прервалась. Продолжить?», and «да» finishes it. The rest stay `interrupted`: a background tool's paid
    /// run, an app's task, a work with no thing yet are not run again unasked.
    pub async fn restarted(self: &Arc<Self>) {
        // A start while a move of the hub waits for the new hub: the cut works go on only if the hub stays here.
        while self.held() {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        }
        // The works that wait for their time (talk/due.rs) get their timers again.
        self.due_after_restart();
        // Those whose executors came since the start, then all of them go on. Never by words to them (`add`): nobody said
        // any, and the record does not keep the right of who asked.
        self.hold_cut();
        self.settled.store(true, std::sync::atomic::Ordering::Relaxed);
        self.all_came.store(true, std::sync::atomic::Ordering::Relaxed);
        self.go_on_waiting();
        for work in self.works.cut_at_start() {
            if work.kind == super::works::APP && work.target.is_some() {
                self.ask_after_cut(work);
            }
        }
    }

    /// «…: работа прервалась. Продолжить?»: the cut work waits as one not finished, and its line goes as «Готово» does.
    fn ask_after_cut(self: &Arc<Self>, work: Work) {
        let say = &pack::of(self.lang_of_work(&work)).work.say;
        let line = fill(say.cut_line, &[("title", &work.title)]);
        let question = Question::new(line.clone(), now_ms() + ANSWER_FOR.as_millis() as u64, Kind::Unfinished);
        let Some(work) = self.works.update(&work.id, |work| {
            work.state = WorkState::Unfinished;
            work.result = Some(WorkResult { line: line.clone(), ..WorkResult::default() });
            work.question = Some(question);
            work.said_at = None;
        }) else {
            return;
        };
        tracing::info!(target: "talk", "work {}: cut by the stop, the person is asked to go on", work.id);
        self.told(&work, "unfinished");
        self.ready_aloud(&work);
    }

    /// A background work's «Готово» (docs/plans/long-tools.md, point 3): the frame is the pack's — the name, «готово»
    /// or «не получилось», one pointer — and the result in it is the model's retelling (`done_line`). A retelling with
    /// more behind it asks «Рассказать подробнее?». Nothing to put anywhere: the work is done once it is said.
    fn finish_background(
        self: &Arc<Self>,
        work: Work,
        executor: Arc<dyn super::executor::Executor>,
        told: Told,
        said: EndWords,
    ) {
        let words = &pack::of(self.lang_of_work(&work)).work.background;
        let title = work.title.clone();
        // A work begun outside is quiet unless watched (D1 of docs/plans/work-systems.md): its end is kept, not said.
        let quiet = work.quiet();
        // A system's work that failed or was not finished offers another system that can take it
        // (docs/plans/course-and-lessons.md, section 3): asked, never done by itself.
        let offer = (!quiet
            && work.kind == super::works::SYSTEM
            && matches!(work.state, WorkState::Failed | WorkState::Unfinished))
        .then(|| self.offer_of(&work))
        .flatten();
        let handoff = &pack::of(self.lang_of_work(&work)).work.handoff;
        // A run that ended asking the person waits for them (layer 1 of docs/plans/continuous-talk-b9-fixes.md): the
        // agent's own question still open, or its end text that asks. Their answer goes on in the same work
        // (`go_on_answered`), and it never ends done while it waits (work 617 ended «Готово. Жду город вылета…»).
        let can_wait = !quiet
            && work.state == WorkState::Ready
            && offer.is_none()
            && made_skill(&work).is_none()
            && executor.goes_on_after(&work);
        let open = work.question.clone().filter(|question| question.kind == Some(Kind::Question) && question.waits());
        let open_asks = open.is_some();
        let asked = can_wait
            .then(|| {
                open.or_else(|| {
                    let mut question = Question::new(said.ask.clone()?, u64::MAX, Kind::Question);
                    question.expects = Some(super::system::Expects::Free);
                    Some(question)
                })
            })
            .flatten();
        // How far it came is its doer's to say (docs/plans/home-questions.md): a part done and nothing done are the
        // work's state, as the end of its run is not. A run that waits for the person has not ended yet.
        let how_far = told.how_far.filter(|_| asked.is_none());
        let state = match (work.state, how_far) {
            (WorkState::Ready, Some(HowFar::Part)) => WorkState::Unfinished,
            (WorkState::Ready, Some(HowFar::Not)) => WorkState::Failed,
            (state, _) => state,
        };
        let by_its_word = state != work.state;
        let (line, kind) = match (work.state, said.summary.as_deref()) {
            // What it asks, in its own words: no «Готово», no pointer; the ask after them when they do not hold it.
            (_, summary) if asked.is_some() => {
                let ask = asked.as_ref().map(|question| question.text.trim()).unwrap_or_default();
                let summary = summary.map(str::trim).filter(|summary| !summary.is_empty());
                let held = |summary: &str| summary.contains(ask) || (!open_asks && said.ask_in_summary);
                let line = match summary {
                    Some(summary) if held(summary) => summary.to_string(),
                    Some(summary) => format!("{summary} {ask}"),
                    None => ask.to_string(),
                };
                (line, Some(Kind::Question))
            }
            (WorkState::Unfinished, summary) if offer.is_some() => {
                let line = fill(handoff.unfinished, &[("title", &title), ("summary", summary.unwrap_or_default())]);
                (line.trim_end().to_string(), None)
            }
            (WorkState::Failed, _) => {
                // A system that refused to begin says why in the end it reported (T3 Code «the project has no default
                // model», the hand check of 27.11); «жду ответа сервиса» only when nobody said anything. Why told in
                // another language and not said again is left out: the card has it.
                let line = match &said.why {
                    Some(Some(why)) => fill(words.failed, &[("title", &title), ("why", why)]),
                    Some(None) => fill(pack::of(self.lang_of_work(&work)).work.say.failed_line, &[("title", &title)]),
                    None => {
                        let why = words.waiting_answer.trim_end_matches('.').to_lowercase();
                        fill(words.failed, &[("title", &title), ("why", &why)])
                    }
                };
                (line, None)
            }
            // An agent's own timer's news is its result alone: the task's words are the agent's own note, not the
            // person's (the hand check of 05.12: «Проверь курс биткоина и сообщи его человеку…» in the journal).
            (_, Some(summary)) if agent_source(&work).is_some() => (capitalized(summary.trim()), None),
            // Not finished is never «Готово» (layer 1): what it came to, and it stays not finished.
            (WorkState::Unfinished, summary) => {
                let line = fill(handoff.unfinished, &[("title", &title), ("summary", summary.unwrap_or_default())]);
                (line.trim_end().to_string(), None)
            }
            (_, summary) => {
                let more = told.more.as_deref().is_some_and(|more| !more.trim().is_empty());
                let pointer = match (more, work.card.is_some()) {
                    // A screen work's result is the screen itself, and its steps are in its card: no pointer, and no
                    // «Рассказать подробнее?» to take the talk's next command for its answer (17.12: «Открой страницу
                    // Google» said in a screen's talk went to the conversation).
                    _ if work.kind == super::works::TOUCH => Pointer::None,
                    (true, _) => Pointer::More,
                    // The agent's card stands in the chat: the result is on the screen already, and its words may
                    // say so — no second pointer there.
                    (false, true) => Pointer::None,
                    (false, false) => Pointer::Panel,
                };
                let named = (!super::folder::titled_by_words(&work)).then_some(title.as_str());
                // An agent that did not say how far it came speaks for itself: «Готово» over «Не смогла открыть…» was
                // the home's own guess (29.12). A tool's run that ended well is done.
                let head = match how_far {
                    Some(HowFar::Part) => Head::Part,
                    Some(HowFar::Not) => Head::Not,
                    None if work.kind == super::works::SYSTEM => Head::Unsaid,
                    Some(HowFar::Done) | None => Head::Done,
                };
                let line = done_line(words, head, named, summary, pointer);
                (line, (pointer == Pointer::More).then_some(Kind::More))
            }
        };
        let (line, kind) = match &offer {
            Some(offer) => (format!("{line} {}", fill(handoff.offer, &[("system", &offer.title)])), Some(Kind::Hand)),
            None => (line, kind),
        };
        // A skill the agent wrote for the person's task waits off for their «да» (stage 3): what it can do, «Включить?».
        let skill = made_skill(&work).filter(|_| offer.is_none() && state != WorkState::Failed);
        let (line, kind) = match skill {
            Some(skill) => {
                let say = &pack::of(self.lang_of_work(&work)).work.say;
                let what = in_sentence(skill.title.trim().trim_end_matches('.'));
                let can = if what.is_empty() { String::new() } else { fill(say.can, &[("what", &what)]) };
                (format!("{}{can}{}", line.trim_end(), say.enable_q), Some(Kind::Ready))
            }
            None => (line, kind),
        };
        let until = now_ms() + ANSWER_FOR.as_millis() as u64;
        let waits = asked.is_some();
        let question = match asked {
            Some(asked) => Some(asked),
            None => kind.filter(|_| !quiet).map(|kind| {
                let mut question = Question::new(line.clone(), until, kind);
                question.offers = offer.iter().cloned().collect();
                question
            }),
        };
        let failed = state == WorkState::Failed;
        // An unfinished work stays unfinished, one offered to another system until the answer; one asking «Включить?»
        // ready, and one that waits for the person's answer ready too.
        let keep_state = offer.is_some() || skill.is_some() || waits || state == WorkState::Unfinished;
        let Some(work) = self.works.update(&work.id, |work| {
            work.result = Some(WorkResult {
                line: line.clone(),
                summary: told.summary.clone(),
                data: told.data.clone(),
                ..WorkResult::default()
            });
            work.question = question;
            work.said_at = None;
            if by_its_word {
                work.state = state;
            }
            if !failed && !keep_state {
                work.state = WorkState::Done;
            }
            work.ended_at.get_or_insert(now_ms());
        }) else {
            return;
        };
        if quiet {
            self.told(&work, "quiet");
            return;
        }
        if self.agent_news(&work, &line) {
            return;
        }
        self.told(&work, if failed { "failed" } else { "ready" });
        self.ready_aloud(&work);
    }

    /// An agent's own timer's work (a watch, a rhythm it set itself) is its news (docs/plans/always-on.md, section 5):
    /// it goes to the chat only through the outbox, as the agent's (`agent-<id>`), so its freedom, the quiet hours and
    /// the judge decide and «Журнал» on its sheet shows it. «Рассказать подробнее?» does not make it a question. True:
    /// the outbox took it, and the work's own line is not written.
    fn agent_news(self: &Arc<Self>, work: &Work, line: &str) -> bool {
        let Some(source) = agent_source(work) else { return false };
        let Some(outbox) = self.outbox.get().and_then(std::sync::Weak::upgrade) else { return false };
        use crate::outbox::{fuses, NewItem, Why};
        self.told(work, "quiet");
        // A watch's run with nothing to tell says nothing, in the chat too.
        let summary = work.result.as_ref().and_then(|result| result.summary.as_deref()).unwrap_or(line);
        if super::agent_events::says_nothing(summary) {
            return true;
        }
        let why = if asks_for_real(work) { Why::Question } else { Why::News };
        // A question goes to whoever answers it (docs/plans/projects-board.md, §10).
        let answerer = (why == Why::Question).then(|| self.answerer(work));
        let mut item = NewItem::new(&crate::inbox::keys::work(&work.id), &source, why, crate::door::Urgency::Now, line)
            .device(Some(work.device()))
            .person(answerer.as_ref().and_then(super::people::Answerer::person))
            .card(serde_json::json!({ "work": work.id }));
        if let Some(watch) = super::agent_events::watch_of(&work.origin) {
            item = item.fuse(fuses::watch(watch));
        }
        if let Err(outcome) = outbox.put(item) {
            tracing::info!(target: "talk", "work {}: the agent's news not put in the outbox ({outcome:?})", work.id);
        }
        true
    }

    /// «Готово» on the station where the work was touched last (docs/plans/always-on.md, section 5): through the
    /// outbox when there is one, so rules A keep it off the speaker in quiet hours and under «Не беспокоить», and
    /// «Журнал» shows it; else said at once. Its card is in the chat already. The computer's ear and a phone in a call say
    /// their own (the door's notice, `door_line`); a phone whose call is closed is told by the card alone
    /// (docs/plans/voiced-results.md, rule 3), and «Журнал» says so.
    pub(super) fn ready_aloud(self: &Arc<Self>, work: &Work) {
        let device = self.ear_for(touched_on(work));
        let phone = super::origin::is_phone(&device);
        if device == COMPUTER || (phone && self.ear_open(&device)) {
            return;
        }
        let Some(outbox) = self.outbox.get().and_then(std::sync::Weak::upgrade) else {
            if !phone {
                self.say_on_station(work.id.clone(), true);
            }
            return;
        };
        use crate::outbox::{sources, NewItem, Why};
        let line = work.result.as_ref().map(|result| result.line.clone()).unwrap_or_default();
        // A person's work answers them; one an agent's own timer began is its news.
        let own = super::agent_events::own_timer(&work.origin);
        let why = if own { Why::News } else { Why::Asked };
        let key = crate::inbox::keys::work(&work.id);
        let item = NewItem::new(&key, &sources::work(&work.id), why, crate::door::Urgency::Now, &line)
            .device(Some(&device))
            .card(serde_json::json!({ "work": work.id }))
            .waits(self.waits_until(work, &device))
            .no_chat();
        let taken = if phone { outbox.record(item, "chat") } else { outbox.put(item) };
        if let Err(outcome) = taken {
            tracing::info!(target: "talk", "work {}: «готово» not put in the outbox ({outcome:?})", work.id);
        }
    }

    /// A work's line for a door that says it once its device is free, the computer's or a phone's in a call (layer 5 of
    /// docs/plans/continuous-talk-b9-fixes.md): kept on the work as meant (`Work.lines`, as a station's line is), let
    /// through the outbox's rules (`door_says`), and said until `late` after it was first meant — the same age as a
    /// station's line. Some: the notice as the door may say it, with its age and whether the person waits for it. None:
    /// not now — too old (let go as `line.dropped`; the chat has its words), or the outbox keeps it quiet.
    pub fn door_line(&self, work: &Work, device: &str, notice: Notice) -> Option<Notice> {
        let text = notice.text.as_str();
        self.line_meant(&work.id, device, text);
        let at = self.works.get(&work.id)?.lines.iter().rev().find(|line| open_line(line, device, text))?.at;
        let until = at + super::windows::LATE;
        if until <= now_ms() {
            self.drop_line(&work.id, device, text, super::works::lines::OLD);
            return None;
        }
        let waits = self.waits_until(work, device);
        let says = self.door_says(work, device, text, notice.question.is_some(), at, waits);
        says.then(|| Notice { until: Some(until), waited: waits.is_some(), ..notice })
    }

    /// What became of a work's line at a door (layer 5): said, or let go as too old to say. The work's record and the
    /// outbox's item say so; the chat has the line's words from the work's end.
    pub fn door_told(&self, id: &str, device: &str, told: DoorTold) {
        let Some(work) = self.works.get(id) else { return };
        let open = work
            .lines
            .iter()
            .rev()
            .find(|line| line.device == device && line.said_at.is_none() && line.dropped.is_none());
        let Some(line) = open else { return };
        use crate::outbox::{sources, Reason};
        let outbox = self.outbox.get().and_then(std::sync::Weak::upgrade);
        match told {
            DoorTold::Said => self.line_ended(id, device, &line.text, LineEnd::Said),
            DoorTold::Unsaid => {
                if let Some(outbox) = outbox {
                    outbox.not_heard(&sources::work(id), &door_idem(line.at));
                }
            }
            DoorTold::Late => {
                self.drop_line(id, device, &line.text, super::works::lines::OLD);
                if let Some(outbox) = outbox {
                    outbox.let_go(&sources::work(id), &door_idem(line.at), Reason::Late);
                }
            }
        }
    }

    /// A work's line the ear of `device` says itself (the door's notice, docs/plans/always-on.md, section 5): rules A
    /// decide at once and «Журнал» shows it — one item a line, by when it was first meant (`at`), so that the line said
    /// once more is the same item and a new end of the work a new one. In quiet hours and under «Не беспокоить» it is
    /// not said, unless the person waits for it (`waits`): the work's card is in the chat. An agent's own timer's work
    /// is its news, under its freedom. True: say it.
    pub(super) fn door_says(
        &self,
        work: &Work,
        device: &str,
        line: &str,
        asks: bool,
        at: u64,
        waits: Option<u64>,
    ) -> bool {
        let asks = asks && asks_for_real(work);
        // «Напоминать вслух» off (docs/plans/projects-board.md, §5): a project's timer's lines come into the chat
        // silently. A question is still said: it waits for a person.
        if !asks && work.origin.timer.is_some() && self.rules_for(work).aloud == Some(false) {
            return false;
        }
        let Some(outbox) = self.outbox.get().and_then(std::sync::Weak::upgrade) else { return true };
        use crate::outbox::{sources, NewItem, Why};
        let own = super::agent_events::own_timer(&work.origin);
        let why = if asks {
            Why::Question
        } else if own {
            Why::News
        } else {
            Why::Asked
        };
        let key = crate::inbox::keys::work(&work.id);
        // A question goes to whoever answers it (docs/plans/projects-board.md, §10).
        let answerer = asks.then(|| self.answerer(work));
        let item = NewItem::new(&key, &sources::work(&work.id), why, crate::door::Urgency::Now, line)
            .device(Some(device))
            .person(answerer.as_ref().and_then(super::people::Answerer::person))
            .card(serde_json::json!({ "work": work.id }))
            .waits(waits)
            .idem(&door_idem(at))
            .no_chat();
        outbox.said_by(item, crate::outbox::Channel::Aloud, &format!("door:{device}")).is_ok()
    }

    /// Whether nothing goes aloud now (the outbox's quiet hours, «Не беспокоить»): a line said again waits.
    pub fn hushed(&self) -> bool {
        self.outbox.get().and_then(std::sync::Weak::upgrade).is_some_and(|outbox| outbox.hushed())
    }

    /// Whether a work's line is kept back on the device now: nothing goes aloud, and nobody waits for it.
    pub fn holds_back(&self, work: &Work, device: &str) -> bool {
        self.hushed() && self.waits_until(work, device).is_none()
    }

    /// «Верни как было» may undo this one: the device's voice put a new version of `target` on the desk now.
    pub(super) fn edited(&self, device: &str, target: &str) {
        let mut edits = self.edits.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        edits.insert(device.to_string(), (target.to_string(), now_ms()));
    }

    /// The thing whose new version a device's voice put on the desk in the last minutes, for «верни как было».
    pub fn recent_edit(&self, device: &str) -> Option<String> {
        let edits = self.edits.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        edits.get(device).filter(|(_, at)| now_ms().saturating_sub(*at) < UNDO_MS).map(|(target, _)| target.clone())
    }

    /// The stations, for «Готово», once the session registry stands (a test puts its own).
    pub fn set_turns(&self, turns: Arc<dyn crate::ear::TurnStation>) {
        *self.turns.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(turns);
    }

    /// The device's next conversation ends: a line a work could not say there in time (kept on the work's `lines`) is
    /// said once more — unless it is stale by now (`stale_line`), then it is dropped and written as `line.dropped`.
    pub fn follow_requests(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        self.events.on("talk.unsaid", move |event| {
            let Some(layer) = me.upgrade() else { return };
            let GatewayEvent::RequestUpdated { request } = event.as_ref() else { return };
            if request.status == RequestStatus::Active || request.kind == RequestKind::Say {
                return;
            }
            if let Some(work) = layer.late_line(&request.device, now_ms()) {
                layer.say_on_station(work, false);
            }
        });
    }

    /// The work whose line waits on the device to be said late, once the stale ones are dropped: the newest line that
    /// is still the news. An older one waiting beside it is dropped as well — one late line after a talk at most.
    pub(super) fn late_line(&self, device: &str, now: u64) -> Option<String> {
        use super::works::lines;
        let all = self.works.all(None, None);
        let mut waiting: Vec<(&Work, &super::works::WorkLine)> = all
            .iter()
            .flat_map(|work| {
                work.lines.iter().filter(|line| line.device == device && line.waits()).map(move |line| (work, line))
            })
            .collect();
        waiting.sort_by_key(|(_, line)| std::cmp::Reverse(line.at));
        let mut said = None;
        for (work, line) in waiting {
            let reason = match stale_line(&all, work, line, now) {
                Some(reason) => reason,
                None if said.is_none() => {
                    said = Some(work.id.clone());
                    continue;
                }
                None => lines::NEWER_LINE,
            };
            self.drop_line(&work.id, device, &line.text, reason);
        }
        said
    }

    /// The line a work means to say on a device, kept on the work until it is said (`Work.lines`): the one waiting
    /// already with these words, else a new one.
    fn line_meant(&self, id: &str, device: &str, text: &str) {
        self.works.change_lines(id, |lines| {
            let known = lines.iter().any(|line| {
                line.device == device && line.text == text && line.said_at.is_none() && line.dropped.is_none()
            });
            if !known {
                lines.push(super::works::WorkLine {
                    device: device.to_string(),
                    text: text.to_string(),
                    at: now_ms(),
                    said_at: None,
                    missed: None,
                    dropped: None,
                });
            }
        });
    }

    /// The work's line on the device: said now, not said in time (`missed`, it waits for the device's next talk), or
    /// dropped for good.
    fn line_ended(&self, id: &str, device: &str, text: &str, end: LineEnd) {
        if let LineEnd::Dropped(reason) = end {
            self.drop_line(id, device, text, reason);
            return;
        }
        self.works.change_lines(id, |lines| {
            let open = |line: &&mut super::works::WorkLine| {
                line.device == device && line.text == text && line.said_at.is_none() && line.dropped.is_none()
            };
            if let Some(line) = lines.iter_mut().rev().find(open) {
                match end {
                    LineEnd::Said => line.said_at = Some(now_ms()),
                    LineEnd::Missed(reason) => line.missed = Some(reason.to_string()),
                    LineEnd::Dropped(_) => {}
                }
            }
        });
    }

    /// A line of a work that will not be said: kept on the work with the reason, and written as `line.dropped`.
    fn drop_line(&self, id: &str, device: &str, text: &str, reason: &str) {
        let mut missed = None;
        let work = self.works.change_lines(id, |lines| {
            let open = |line: &&mut super::works::WorkLine| {
                line.device == device && line.text == text && line.said_at.is_none() && line.dropped.is_none()
            };
            if let Some(line) = lines.iter_mut().rev().find(open) {
                line.dropped = Some(reason.to_string());
                missed = line.missed.clone();
            }
        });
        tracing::info!(target: "talk", "work {id}: its line on {device} is not said late ({reason})");
        let (Some(work), Some(db)) = (work, self.works.db()) else { return };
        use crate::course::{self, kinds, Event, How};
        let mut event = Event::new(
            work.course.clone().unwrap_or_else(|| course::NONE.into()),
            kinds::LINE_DROPPED,
            course::DUOWAVE,
            How::Seen,
        )
        .work(work.id.clone())
        .text(text.to_string())
        .data(serde_json::json!({ "device": device, "reason": reason, "missed": missed }));
        if let Some(system) = &work.system {
            event = event.system(system.clone());
        }
        db.course().write(event);
    }

    /// `said_on_station` on its own: nobody waits for what came of it.
    pub fn say_on_station(self: &Arc<Self>, id: String, again: bool) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        let layer = self.clone();
        handle.spawn(async move { layer.said_on_station(id, again).await });
    }

    /// The work's line on its station, once the station is free: whether it was heard to its end there, or was said
    /// before. `again` — not said in time, it waits on the work for the device's next conversation (once). A late one
    /// (`again` false) not said is dropped.
    pub async fn said_on_station(self: Arc<Self>, id: String, again: bool) -> bool {
        use super::works::lines;
        let turns = self.turns.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let (Some(turns), Some(work)) = (turns, self.works.get(&id)) else { return false };
        if work.said_at.is_some() {
            return true;
        }
        let layer = self;
        // Where it was touched last (Н1): the device its last phrase came from, else where it began.
        let device = touched_on(&work).to_string();
        let line = work.result.as_ref().map(|result| result.line.clone()).unwrap_or_default();
        layer.line_meant(&id, &device, &line);
        let not_said = |reason: &'static str| match again {
            true => LineEnd::Missed(reason),
            false => LineEnd::Dropped(lines::UNSAID_AGAIN),
        };
        let began = Instant::now();
        while turns.busy(&device) {
            if began.elapsed() > READY_WAITS {
                tracing::info!(target: "talk", "work {id}: {device} was busy for 10 minutes — the tile waits");
                layer.line_ended(&id, &device, &line, not_said(lines::BUSY));
                return false;
            }
            tokio::time::sleep(BUSY_POLL).await;
        }
        // Still the same line when the station calls back: not decided, not said meanwhile.
        let still = {
            let (layer, id, line) = (layer.clone(), id.clone(), line.clone());
            Arc::new(move || {
                layer.works.get(&id).is_some_and(|work| {
                    work.said_at.is_none() && work.result.as_ref().is_some_and(|result| result.line == line)
                })
            }) as Arc<dyn Fn() -> bool + Send + Sync>
        };
        let Some(intent) = super::rules::TalkRules::intent_of(&super::rules::Heard::Ready { work: id.clone() }) else {
            return false;
        };
        let spoken = turns.ask(&device, intent.intent, format!("«готово» · работа {id}"), still).await;
        if spoken {
            layer.line_ended(&id, &device, &line, LineEnd::Said);
            if let Some(work) = layer.works.update(&id, |work| work.said_at = Some(now_ms())) {
                layer.told(&work, "said");
            }
            if let Some(outbox) = layer.outbox.get().and_then(std::sync::Weak::upgrade).filter(|_| !again) {
                outbox.said_late(&crate::outbox::sources::work(&id), &format!("speaker:{device}"));
            }
        } else {
            if again {
                tracing::info!(target: "talk", "work {id}: «готово» was not said to its end on {device}: once more after its next talk");
            }
            layer.line_ended(&id, &device, &line, not_said(lines::UNSAID));
        }
        spoken
    }

    /// The station calls back for a work's line: the line, and its question opens on the device.
    pub(super) fn ready_said(&self, id: &str, device: &str) -> Option<String> {
        let work = self.works.get(id)?;
        // A going work's question that waited long enough (aloud.rs).
        let line = match work.question.as_ref().filter(|question| work.going() && question.kind.is_some()) {
            Some(question) => question.voice().to_string(),
            None => work.result.as_ref().map(|result| result.line.clone()).filter(|line| !line.is_empty())?,
        };
        self.ask_aloud(&work, device, false);
        Some(line)
    }

    /// The thing on the desk, by voice: what became of it, in the pack's words.
    pub(super) async fn desk(&self, origin: &Origin, work: &Work) -> Result<String, Refusal> {
        let say = &pack::of(self.lang(&origin.device)).work.say;
        // Still being made, or waiting for its turn: not the template now — the thing, once it is ready (finish).
        if work.going() || work.state.queued() {
            self.planned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(work.id.clone(), origin.home);
            return Ok(say.desk_later.to_string());
        }
        // A skill an agent wrote for this work: «да» switches it on (stage 3).
        if let Some(skill) = made_skill(work).filter(|_| work.bench_draft().is_none()) {
            self.switch_skill(&skill.id).map_err(Refusal::Failed)?;
            if let Some(work) = self.works.update(&work.id, |work| {
                work.question = None;
                work.state = WorkState::Done;
            }) {
                self.told(&work, "decided");
            }
            return Ok(say.switched_on.to_string());
        }
        // The thing's keeper: an agent's draft is the Workshop's to put (stage 3).
        let (executor, work) = self.keeper(work).ok_or_else(|| Refusal::Failed("its executor is gone".into()))?;
        let by = ByVoice { device: origin.device.clone(), who: origin.who.clone(), home: origin.home };
        let put = executor.put(&work, End::Desk, by).await.map_err(Refusal::Failed)?;
        Ok(desk_words(say, put, work.face == Some(Face::Theme)).0)
    }

    /// The answer to the device's question.
    pub async fn answer(&self, origin: Origin, id: &str, kind: Kind, again: bool, answer: Answer) -> String {
        let device = origin.device.clone();
        let pack = pack::of(self.lang(&device));
        let say = &pack.work.say;
        // A yes that named the act is a yes from here on, with the proof beside it.
        let (answer, yes) = match answer {
            Answer::Allow { by } => (Answer::Yes, Yes { named: Some(by), always: false }),
            answer => (answer, Yes::default()),
        };
        // A yes to a dangerous question that does not count leaves it asked: a no counts from everywhere. Where one more
        // try may do, the person is told how, and the device listens for it.
        if let Some(refused) = self.risky_refused(&origin, id, kind, &answer, yes) {
            if refused.again {
                self.one_more_try(&device, id);
            }
            return refused.said;
        }
        // The device's question is the one answered when it is about this work — by voice it always is (rules.rs
        // answers the question open); a button on the page «Работы» answers its own work and leaves another be.
        let pending = self.asked.take_from(&origin, id).and_then(|question| question.pending);
        // «Нет» is the person's «not now»: what was named for it, nothing more; any other answer goes where it was meant.
        // The course keeps the person's yes or no as they gave it (`Question::reply`); other answers are the work's own.
        let reply = match answer {
            Answer::Yes | Answer::Fit => Some(super::system::Reply::Yes),
            Answer::No => Some(super::system::Reply::No),
            _ => None,
        };
        // Who may answer, and how, is decided before anything of the answer is kept: a refused answer leaves the
        // work's question waiting, and the course says nothing of it.
        if let Some(refused) = self.answer_refused(&origin, id, kind, &answer) {
            return refused;
        }
        // The gate `publish` is the hub's own question: no executor holds it, and it ends in its own answer.
        if kind == Kind::Permission && self.works.get(id).is_some_and(|work| Self::asks_publish(&work)) {
            let said = self.publish_answer(id, matches!(answer, Answer::Yes | Answer::Fit));
            return said.unwrap_or_else(|| pack.work.system.gone.to_string());
        }
        // A question asked of the device about the work («Удалить черновик?», «Добавить туда или начать новую?») is
        // never one a work keeps (`asked::Kind::answers`: only a phrase answers it): its answer leaves a question the
        // work holds waiting. The kinds a work keeps are its question's.
        let of_work = self.works.get(id).is_some_and(|work| kind.answers(work.face) != super::asked::Answers::Voice);
        if of_work {
            self.ended_answered(id, if answer == Answer::No { Outcome::Declined } else { Outcome::Answered }, reply);
        }
        let refused = |refusal: Refusal| refusal.for_person(pack);
        // A wish or a change that waited for this answer: it is done now.
        match (kind, answer.clone()) {
            // «Разбудить?» — any agreement wakes the Турбо; anything else leaves it to the person (owner 20.11, 5).
            (Kind::Wake, answer) => {
                let yes = matches!(answer, Answer::Yes | Answer::Fit);
                let helper = pending.as_ref().and_then(|pending| pending.thing.clone()).unwrap_or_default();
                return self.wake_answer(&helper, yes).await;
            }
            // «Запуск платный: … Запускать?» — `id` is the run's key.
            (Kind::Run, answer) => {
                let yes = answer.agrees_to_run();
                return match self.background() {
                    Some(executor) => executor.answer_paid(origin, id, yes),
                    None => say.what.to_string(),
                };
            }
            // «… спрашивает: …. Разрешить?» — a work system's question of rights: «да» allows, «нет» refuses; only the
            // home's admin answers, and a dangerous one as `core::danger` says (talk/allow.rs). A system's own question
            // (finding 24 of the hand check of 11.12) goes the same way: its answer is passed on.
            (Kind::Permission | Kind::Question, answer) => {
                let words = &pack.work.system;
                let Some(work) = self.works.get(id) else { return words.gone.to_string() };
                let yes = matches!(answer, Answer::Yes | Answer::Fit);
                let Some(executor) = self.executor(&work.executor) else { return words.gone.to_string() };
                return match executor.answer_question(&work, yes) {
                    Ok(()) => {
                        let reply = if yes { super::system::Reply::Yes } else { super::system::Reply::No };
                        if let Some(work) = self.works.update(id, |work| work.answered(Some(&reply))) {
                            self.told(&work, "answered");
                        }
                        let said = match (kind, yes) {
                            (Kind::Question, _) => words.answered,
                            (_, true) => words.allowed,
                            (_, false) => words.denied,
                        };
                        said.to_string()
                    }
                    Err(super::executor::NotAnswered::Dangerous) => words.tap_only.to_string(),
                    Err(super::executor::NotAnswered::Gone) => {
                        if let Some(work) = self.works.update(id, |work| work.question = None) {
                            self.told(&work, "answered");
                        }
                        words.gone.to_string()
                    }
                };
            }
            (Kind::More, Answer::Yes | Answer::Details | Answer::Fit) => {
                let words = &pack.work.background;
                let more = self.works.get(id).and_then(|work| self.more_of(&work));
                return more.unwrap_or_else(|| words.no_more.to_string());
            }
            (Kind::More, _) => return pack.work.background.fine.to_string(),
            // «Что-то ещё добавить?»: only a stop stops; «нет, не надо» lets the work go on; the rest goes into it.
            (Kind::Extra, Answer::Drop) => {
                let label = format!("{}{id}", pack.work.label);
                return self.act(&origin, "stop", Some(&label)).await.unwrap_or_else(refused);
            }
            (Kind::Extra, Answer::Yes) => {
                let asked = Pending { question: Some(say.extra_what.to_string()), ..Pending::default() };
                self.asked.ask_with(&device, id, Kind::Extra, asked);
                return say.extra_what.to_string();
            }
            (Kind::Extra, Answer::Redo { text }) => {
                let label = format!("{}{id}", pack.work.label);
                return self.add(origin, &text, Some(&label), false).await.unwrap_or_else(refused);
            }
            (Kind::Extra, _) => return say.going_on.to_string(),
            // A plan's limit holds a work in a folder: «подождать» — it waits and goes on by itself; «остановить».
            // A limit's question with more than waiting (stage 5): a cheaper set, another system.
            (Kind::Wait, Answer::Switch) => {
                return self.folder_switch(id).unwrap_or_else(|| pack.work.folder.no_switch.to_string());
            }
            (Kind::Wait | Kind::Budget | Kind::Hand, Answer::HandTo { to }) => {
                return self.hand_over(origin, id, &to).await.unwrap_or_else(refused);
            }
            // «…: не получилось. Передать bb?» (docs/plans/course-and-lessons.md, section 3): «да» hands the work to
            // the system offered, «подробнее» reads the agent's last message, «нет» leaves it.
            (Kind::Hand, Answer::Yes | Answer::Fit | Answer::Edit | Answer::New) => {
                let offered = self.works.get(id).and_then(|work| work.question).and_then(|question| {
                    question.offers.into_iter().find(|offer| offer.kind == "hand").map(|offer| offer.id)
                });
                let Some(to) = offered else { return say.what.to_string() };
                return self.hand_over(origin, id, &to).await.unwrap_or_else(refused);
            }
            (Kind::Hand, Answer::Details) => {
                let more = self.works.get(id).and_then(|work| self.more_of(&work));
                return more.unwrap_or_else(|| pack.work.background.no_more.to_string());
            }
            (Kind::Hand, _) => {
                if let Some(work) = self.works.update(id, |work| work.question = None) {
                    self.told(&work, "answered");
                }
                return pack.work.handoff.kept.to_string();
            }
            // «В облако уйдут задача и изменения. Отдать работу …?»: «да» hands it over, anything else keeps it home.
            (Kind::Cloud, answer) => {
                let to = pending.as_ref().map(|pending| pending.text.clone()).unwrap_or_default();
                if to.is_empty() || !matches!(answer, Answer::Yes | Answer::Fit | Answer::Edit | Answer::New) {
                    return pack.work.handoff.cloud_kept.to_string();
                }
                return self.hand(origin, id, Some(&to), true).await.unwrap_or_else(refused);
            }
            // «С планом»: «да» — by the plan; «нет» — stop.
            (Kind::Plan, Answer::Yes | Answer::Fit | Answer::Edit) => {
                return self.folder_plan_go(id).unwrap_or_else(|| say.what.to_string());
            }
            (Kind::Plan, Answer::No | Answer::Drop | Answer::Stop) => {
                let label = format!("{}{id}", pack.work.label);
                return self.act(&origin, "stop", Some(&label)).await.unwrap_or_else(refused);
            }
            (Kind::Plan, _) => return say.what.to_string(),
            // «… просит войти. Открыть вход?»: «да» opens it on the computer the work is at; «остановить»; the rest waits.
            (Kind::Signin, Answer::Yes | Answer::Fit | Answer::Edit) => {
                return self.folder_open_signin(id).unwrap_or_else(|| say.what.to_string());
            }
            (Kind::Signin, Answer::Drop | Answer::Stop) => {
                let label = format!("{}{id}", pack.work.label);
                return self.act(&origin, "stop", Some(&label)).await.unwrap_or_else(refused);
            }
            (Kind::Signin, _) => {
                if let Some(work) = self.works.update(id, |work| work.question = None) {
                    self.told(&work, "answered");
                }
                return pack.work.folder.signin_waiting.to_string();
            }
            // «Папку … я нашла сама. Работать в ней?» (step 2 of docs/plans/works-context.md).
            (Kind::Project, answer) => {
                let Some(waited) = pending else { return say.what.to_string() };
                let yes = matches!(answer, Answer::Yes | Answer::Fit | Answer::Edit | Answer::New);
                return self.project_answer(origin, &waited, yes).unwrap_or_else(refused);
            }
            (Kind::Wait, Answer::No | Answer::Drop | Answer::Stop) => {
                let label = format!("{}{id}", pack.work.label);
                return self.act(&origin, "stop", Some(&label)).await.unwrap_or_else(refused);
            }
            (Kind::Wait, _) => {
                if let Some(work) = self.works.update(id, |work| work.question = None) {
                    self.told(&work, "answered");
                }
                return pack.work.folder.waiting.to_string();
            }
            // The account at DuoWave holds the work (talk/account.rs): the person's own key, waiting, or a stop.
            (Kind::Account, Answer::OwnKey) => {
                return self.account_answer(&origin, id, crate::core::account::Choice::Own);
            }
            (Kind::Account, Answer::Wait) => {
                return self.account_answer(&origin, id, crate::core::account::Choice::Wait);
            }
            (Kind::Account, Answer::Buy | Answer::Raise) => return self.account_buy(id),
            (Kind::Account, Answer::No | Answer::Drop | Answer::Stop) => {
                let label = format!("{}{id}", pack.work.label);
                return self.act(&origin, "stop", Some(&label)).await.unwrap_or_else(refused);
            }
            (Kind::Account, _) => return say.what.to_string(),
            // A work's budget is used up: «добавить» — as much again, and it goes on; «остановить».
            (Kind::Budget, Answer::No | Answer::Drop | Answer::Stop) => {
                let label = format!("{}{id}", pack.work.label);
                return self.act(&origin, "stop", Some(&label)).await.unwrap_or_else(refused);
            }
            (Kind::Budget, Answer::Yes | Answer::Raise) => {
                return self.folder_raise(id).unwrap_or_else(|| say.what.to_string());
            }
            (Kind::Budget, _) => return say.what.to_string(),
            (Kind::Similar, Answer::New | Answer::No) => {
                let Some(wish) = pending else { return say.what.to_string() };
                // «Добавить туда или начать новую?» of a work system: the new work begins in that system and folder.
                if let Some(begin) = &wish.in_system {
                    let task = super::folder::NamedTask { words: &wish.text, title: wish.title.as_deref() };
                    return self
                        .start_in_system(origin, &begin.system, &begin.folder, &begin.folder_name, task, true)
                        .unwrap_or_else(refused);
                }
                return self.start(origin, &wish.text, wish.face, wish.title.as_deref(), true).unwrap_or_else(refused);
            }
            (Kind::Similar, Answer::Edit | Answer::Yes | Answer::Raise | Answer::Redo { .. }) => {
                let text = match (answer, pending) {
                    (Answer::Redo { text }, _) => text,
                    (_, Some(wish)) => wish.text,
                    _ => return say.what.to_string(),
                };
                let label = format!("{}{id}", pack.work.label);
                return self.add(origin, &text, Some(&label), false).await.unwrap_or_else(refused);
            }
            (Kind::Copy, Answer::Yes | Answer::Edit) => {
                let Some(change) = pending else { return say.what.to_string() };
                return self.add(origin, &change.text, change.thing.as_deref(), true).await.unwrap_or_else(refused);
            }
            (Kind::Copy, Answer::No | Answer::Drop | Answer::New) => return say.not_copied.to_string(),
            // «Какую?»: the action that waited, on the thing chosen («новую» — the newest, named first).
            (Kind::Which, Answer::Choice(_) | Answer::New) => {
                let Some(waited) = pending else { return say.what.to_string() };
                let at = match answer {
                    Answer::Choice(usize::MAX) => waited.choices.len().saturating_sub(1),
                    Answer::Choice(at) => at,
                    _ => 0,
                };
                let Some(chosen) = waited.choices.get(at) else { return say.what.to_string() };
                let label = format!("{}{chosen}", pack.work.label);
                return match waited.act.as_deref() {
                    Some("add") => self.add(origin, &waited.text, Some(&label), false).await,
                    Some(MAKE_PROJECT) => {
                        let title = Some(waited.text.as_str()).filter(|title| !title.is_empty());
                        self.make_project(&origin, Some(&label), title).await
                    }
                    Some(act) => self.act(&origin, act, Some(&label)).await,
                    None => Ok(say.what.to_string()),
                }
                .unwrap_or_else(refused);
            }
            // «Сделать заново?» about a thing that is gone: its wish, as a new thing.
            (Kind::Remake, Answer::Yes | Answer::New | Answer::Edit) => {
                let Some(wish) = pending else { return say.what.to_string() };
                return self.start(origin, &wish.text, wish.face, wish.title.as_deref(), true).unwrap_or_else(refused);
            }
            (Kind::Remake, Answer::No | Answer::Drop) => return say.not_remade.to_string(),
            // «Это к «…»?»: a yes takes the words into the work, whoever said them.
            (Kind::Meant, Answer::Yes | Answer::Fit | Answer::Edit | Answer::Raise) => {
                let Some(waited) = pending else { return say.what.to_string() };
                let label = format!("{}{id}", pack.work.label);
                let origin = Origin { voice: None, ..origin };
                return self.add(origin, &waited.text, Some(&label), false).await.unwrap_or_else(refused);
            }
            (Kind::Meant, _) => return say.not_meant.to_string(),
            // «Codex выключен. … Сделать без него?» (turned_off.rs).
            (Kind::Off, answer) => {
                let Some(waited) = pending else { return say.what.to_string() };
                let yes = matches!(answer, Answer::Yes | Answer::Fit | Answer::Edit | Answer::New);
                return self.without_it(origin, waited, yes).await.unwrap_or_else(refused);
            }
            (Kind::Similar | Kind::Copy | Kind::Which | Kind::Remake, _) => return say.what.to_string(),
            _ => {}
        }
        let Some(work) = self.works.get(id) else { return say.nothing.to_string() };
        let label = format!("{}{}", pack.work.label, work.id);
        let decided = |end: End| {
            self.works.update(id, |work| {
                let line = work.result.take().map(|result| result.line).unwrap_or_default();
                work.result = Some(WorkResult { line, end: Some(end), ..WorkResult::default() });
                work.question = None;
            })
        };
        match (kind, answer) {
            (Kind::Delete, Answer::Yes) => match self.put_by(&work, &device, End::Declined).await {
                Ok(_) => say.deleted.to_string(),
                Err(refusal) => refused(refusal),
            },
            (Kind::Delete, _) => say.not_deleted.to_string(),
            (Kind::Unfinished, Answer::Yes) => {
                self.add(origin, say.finish_brief, Some(&label), false).await.unwrap_or_else(refused)
            }
            (Kind::Unfinished, Answer::No) => say.not_deleted.to_string(),
            (_, Answer::Yes) => self.desk(&origin, &work).await.unwrap_or_else(refused),
            (_, Answer::Fit) => match self.put_by(&work, &device, End::Fitting).await {
                Ok(Put::Shown { open }) => {
                    decided(End::Fitting);
                    if open { say.shown } else { say.tile_waits }.to_string()
                }
                Ok(_) => say.tile_waits.to_string(),
                Err(refusal) => refused(refusal),
            },
            (_, Answer::No) => {
                decided(End::Fitting);
                say.kept.to_string()
            }
            (_, Answer::Park) => match self.put_by(&work, &device, End::Parked).await {
                Ok(_) => say.parked.to_string(),
                Err(refusal) => refused(refusal),
            },
            (_, Answer::Details) => {
                let details = self
                    .executor(&work.executor)
                    .and_then(|executor| executor.details(&work))
                    .unwrap_or_else(|| say.no_details.to_string());
                // The question once more, once.
                match work.question.as_ref().and_then(|question| question.kind) {
                    Some(_) if !again => {
                        self.ask_aloud(&work, &device, true);
                        let question = work.result.as_ref().map(|result| result.line.clone()).unwrap_or_default();
                        let ask = question.rsplit_once(". ").map(|(_, ask)| ask.to_string()).unwrap_or(question);
                        format!("{details} {ask}")
                    }
                    _ => details,
                }
            }
            (_, Answer::Redo { text }) => self.add(origin, &text, Some(&label), false).await.unwrap_or_else(refused),
            (_, Answer::Drop) => {
                self.asked.ask(&device, id, Kind::Delete, false);
                say.delete_q.to_string()
            }
            // «Новую», «поправь», «первая» without saying what, to a question about a ready thing.
            (
                _,
                Answer::New
                | Answer::Edit
                | Answer::Choice(_)
                | Answer::Wait
                | Answer::Stop
                | Answer::Raise
                | Answer::Switch
                | Answer::HandTo { .. }
                | Answer::OwnKey
                | Answer::Buy
                | Answer::Allow { .. },
            ) => say.what.to_string(),
        }
    }

    /// Whether an answer to the work `id`'s question is refused by who gives it and how (`answer`, before any of it is
    /// kept): a system's question, of rights or its own, as far as the origin reaches the work (`may_not_answer`); an
    /// answer that hands the work over as far as a hand-over may (`hand_refused`). Whether a dangerous yes counts is
    /// asked before (`risky_refused`). The words of the refusal; None — it may be taken.
    fn answer_refused(&self, origin: &Origin, id: &str, kind: Kind, answer: &Answer) -> Option<String> {
        let work = self.works.get(id)?;
        let hands = |answer: &Answer| matches!(answer, Answer::Yes | Answer::Fit | Answer::Edit | Answer::New);
        match (kind, answer) {
            (Kind::Permission | Kind::Question, answer) => {
                // Judged by what it asks: a permission as one, the work's own question as words to the work.
                self.may_not_answer(origin, &work, kind, matches!(answer, Answer::Yes | Answer::Fit))
            }
            (Kind::Wait | Kind::Budget | Kind::Hand, Answer::HandTo { .. }) => self.hand_refused(origin, &work),
            (Kind::Hand | Kind::Cloud, answer) if hands(answer) => self.hand_refused(origin, &work),
            (Kind::Account, answer) => self.account_refused(origin, answer),
            _ => None,
        }
    }

    /// A yes to a dangerous question that does not count from where it came, or as it was said (talk/allow.rs), before
    /// anything is taken: a work's question of this kind, and «Запуск платный: … Запускать?», whose `id` is the run's.
    fn risky_refused(&self, origin: &Origin, id: &str, kind: Kind, answer: &Answer, yes: Yes) -> Option<Refused> {
        if kind == Kind::Run {
            return answer.agrees_to_run().then(|| self.run_refused(origin, id, yes))?;
        }
        if !matches!(answer, Answer::Yes | Answer::Fit | Answer::Raise) {
            return None;
        }
        let work = self.works.get(id)?;
        // The device's own question about the work («Удалить черновик?») is not the one the work keeps.
        (work.question.as_ref()?.kind == Some(kind)).then_some(())?;
        // Somebody who may not answer here at all hears that, not how to say it.
        if self.may_not_answer(origin, &work, kind, true).is_some() {
            return None;
        }
        self.yes_refused(origin, &work, yes)
    }

    /// A work's question answered by a button on the page «Работы» (docs/plans/router-and-works.md, decision 17): the
    /// same answer as one said aloud — «да», «примерить», «в черновики», «подробнее», «нет» — to the question its
    /// record waits on. None — the work asks nothing a button answers: the questions that wait for words (which one,
    /// a new one or this one) are answered aloud.
    pub async fn answer_work(&self, origin: Origin, id: &str, answer: Answer) -> Option<String> {
        let work = self.works.get(id)?;
        // A gate kept on a paused work (by «Не сейчас» or by silence, docs/plans/projects-board.md §4): the answer goes
        // to it as words, and it goes on. Who may answer and from where is asked as for any other.
        if work.state.paused() && work.question.as_ref().is_some_and(super::works::Question::kept) {
            let kind = work.question.as_ref().and_then(|question| question.kind).unwrap_or(Kind::Permission);
            let yes = matches!(answer, Answer::Yes | Answer::Fit);
            if let Some(refused) = self.may_not_answer(&origin, &work, kind, yes) {
                return Some(refused);
            }
            if let Some(refused) = yes.then(|| self.yes_refused(&origin, &work, Yes::default())).flatten() {
                return Some(refused.said);
            }
            if !matches!(answer, Answer::Yes | Answer::Fit | Answer::No) {
                return None;
            }
            self.acted_on(&origin.device, id);
            let reply = if yes { super::system::Reply::Yes } else { super::system::Reply::No };
            return self.answer_kept(id, &reply, &who_of(&origin));
        }
        // The gate `publish` of an ended folder work (docs/plans/projects-board.md, §5): the hub's own question.
        if Self::asks_publish(&work) {
            let yes = answer == Answer::Yes;
            if let Some(refused) = self.may_not_answer(&origin, &work, Kind::Permission, yes) {
                return Some(refused);
            }
            if let Some(refused) = yes.then(|| self.yes_refused(&origin, &work, Yes::default())).flatten() {
                return Some(refused.said);
            }
            self.acted_on(&origin.device, id);
            return match answer {
                Answer::Yes => self.publish_answer(id, true),
                Answer::No => self.publish_answer(id, false),
                _ => None,
            };
        }
        let question = work.question.as_ref().filter(|question| question.waits())?;
        // The kind says when a work's question of it takes a tap (`asked::Kind::answers`): a system's permission, a
        // limit or a plan while the work goes, «Готово»'s question once it ended, «Передать bb?» while it does not go.
        let kind = question.kind.filter(|kind| kind.answers(work.face).taken_by(&work))?;
        self.acted_on(&origin.device, id);
        // Its agent's own question is a talk of the two: a pressed «Да» stands there as the person's word.
        let word = (kind == Kind::Question).then(|| kind.answers(work.face).word_of(&answer)).flatten();
        let said = self.answer(origin.clone(), id, kind, false, answer).await;
        let waits = |work: Work| work.question.as_ref().is_some_and(Question::waits);
        if let (Some(word), Some(chat), false) = (word, self.chat(), self.works.get(id).is_some_and(waits)) {
            chat.pressed_line(&origin, &work, &word);
        }
        Some(said)
    }

    /// A reply to a work system's question that expects a choice or words (docs/plans/onboarding-computer.md, part I),
    /// given by its button or its field: it goes to the work's executor as it is, and its words stand in the task's talk
    /// as the person's own. Who may answer, and whether a dangerous «yes» counts from there, is asked as for any other.
    /// None — the work asks nothing of the kind now.
    pub async fn reply_work(&self, origin: Origin, id: &str, reply: super::system::Reply) -> Option<String> {
        let words = &pack::of(self.lang(&origin.device)).work.system;
        // Once answered, the question is gone with what its options said.
        let asked = self.works.get(id)?;
        let expects = asked.question.as_ref().and_then(|question| question.expects.as_ref());
        let given = super::layer::answer_words(&reply, expects).0;
        Some(match self.reply_to_question(origin.clone(), id, reply)? {
            Replied::Answered(said) => {
                if let (Some(chat), Some(given)) = (self.chat(), given) {
                    chat.pressed_line(&origin, &asked, &given);
                }
                said
            }
            Replied::Refused(said) => said,
            Replied::Not(super::executor::NotAnswered::Dangerous) => words.tap_only.to_string(),
            Replied::Not(super::executor::NotAnswered::Gone) => words.gone.to_string(),
        })
    }

    /// The same, with what became of it. The question is answered — its reply kept for the course's one
    /// `work.answer` — only once its executor took the reply. None — the work asks nothing of the kind now.
    fn reply_to_question(&self, origin: Origin, id: &str, reply: super::system::Reply) -> Option<Replied> {
        let work = self.works.get(id)?;
        let question = work.question.as_ref().filter(|question| question.waits())?;
        // A system's question, of rights or its own, while its kind says the work holds it (`asked::Kind::answers`): a
        // permission while the work goes, its own question while it waits. A gate kept past its wait holds a paused one.
        let kind = question.kind.filter(|kind| matches!(kind, Kind::Permission | Kind::Question))?;
        let kept = Self::keeps_a_gate(&work);
        if !kept && !kind.answers(work.face).taken_by(&work) {
            return None;
        }
        self.acted_on(&origin.device, id);
        let pack = pack::of(self.lang(&origin.device));
        let words = &pack.work.system;
        // Judged by what it asks (the hand check of 11.12, R1): the household's voice answers the work's own question
        // as the admin's «Поручать агенту» lets it reach the work, and a permission only as one.
        let agrees = question.agrees(&reply);
        if let Some(refused) = self.may_not_answer(&origin, &work, kind, agrees) {
            return Some(Replied::Refused(refused));
        }
        if agrees {
            let yes = Yes { named: None, always: question.for_good(&reply) };
            if let Some(refused) = self.yes_refused(&origin, &work, yes) {
                return Some(Replied::Refused(refused.said));
            }
        }
        let Some(executor) = self.executor(&work.executor) else {
            return Some(Replied::Refused(words.gone.to_string()));
        };
        if kept {
            return self.answer_kept(id, &reply, &who_of(&origin)).map(Replied::Answered);
        }
        let took = match executor.answer_reply(&work, reply.clone()) {
            // Its run ended asking (layer 1's waiting) and nothing of it holds the question now: the answer goes on in
            // the same work, as a new turn of its talk.
            Err(super::executor::NotAnswered::Gone) if !work.going() && executor.goes_on_after(&work) => {
                let said = super::layer::answer_words(&reply, question.expects.as_ref()).0.unwrap_or_default();
                let ask = question.text.trim();
                let note = format!("(The person answered your question «{ask}»: {said}.)");
                let who = who_of(&origin);
                // Answered before it goes on: the course's `work.answer` comes before its new turn.
                self.ended_answered(id, Outcome::Answered, Some(reply.clone()));
                self.works.update(id, |work| work.answered(Some(&reply)));
                if let Err(why) = self.go_on_answered(id, &who, &note) {
                    // Words go where they would without the question: a follow-up of the ended work.
                    tracing::warn!(target: "talk", "work {id}: did not go on with the answer: {why}");
                    return Some(Replied::Not(super::executor::NotAnswered::Gone));
                }
                return Some(Replied::Answered(words.answered.to_string()));
            }
            took => took,
        };
        Some(match took {
            Ok(()) => {
                self.ended_answered(id, Outcome::Answered, Some(reply.clone()));
                if let Some(work) = self.works.update(id, |work| work.answered(Some(&reply))) {
                    self.told(&work, "answered");
                }
                Replied::Answered(words.answered.to_string())
            }
            Err(not) => Replied::Not(not),
        })
    }

    /// Words said or typed to a work that waits on its own question which takes words (a choice or words, not a
    /// dangerous one): they are its answer, whatever way they came — «Чутьё», the reader, the face, the work's
    /// field — and go the way of the button (the re-check of 11.12, N49: «из Москвы» typed to «Из какого города?»
    /// was added as words, the question stayed open and the agent's call waited out its time). Words that are one of
    /// its options are that option; any others are the answer in the person's words, which the agent reads. The words
    /// for the person; None — the work waits on no such question, or its executor took no answer: the words are added
    /// as before.
    pub(super) fn words_answer(&self, origin: &Origin, work: &Work, text: &str) -> Option<String> {
        let question = work.question.as_ref().filter(|question| question.waits() && question.takes_words())?;
        let reply = super::works::reply_of_words(text, question.expects.as_ref());
        match self.reply_to_question(origin.clone(), &work.id, reply)? {
            Replied::Answered(said) => {
                // The phrase went into the work, as words added do.
                self.touch(origin, &work.id);
                Some(said)
            }
            Replied::Refused(said) => Some(said),
            Replied::Not(why) => {
                tracing::info!(target: "talk", "work {}: its question took no words ({why:?}): they are added", work.id);
                None
            }
        }
    }

    /// Puts a work's thing where the person said, by the device's voice.
    async fn put_by(&self, work: &Work, device: &str, end: End) -> Result<Put, Refusal> {
        let (executor, work) = self.keeper(work).ok_or_else(|| Refusal::Failed("its executor is gone".into()))?;
        executor
            .put(&work, end, ByVoice { device: device.to_string(), who: None, home: false })
            .await
            .map_err(Refusal::Failed)
    }
}

/// What became of a reply to a work's question.
enum Replied {
    /// Its executor took it: the words that say so.
    Answered(String),
    /// The person may not give it (the home's admin answers), or nobody leads the work: why, in words.
    Refused(String),
    /// Its executor took no answer.
    Not(super::executor::NotAnswered),
}

/// What became of a work's line at a door (layer 5 of docs/plans/continuous-talk-b9-fixes.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorTold {
    /// Said to its end.
    Said,
    /// Not heard to its end: shown, cut, or the ear closed first. It may be said once more.
    Unsaid,
    /// It waited longer than `late` to be said: let go.
    Late,
}

/// The outbox's key of a door's line: the door, and when the line was first meant.
pub(super) fn door_idem(at: u64) -> String {
    format!("door:{at}")
}

/// A work's line on a device not said and not let go yet, with these words.
fn open_line(line: &super::works::WorkLine, device: &str, text: &str) -> bool {
    line.device == device && line.text == text && line.said_at.is_none() && line.dropped.is_none()
}

/// How a work's line on a station ended this time.
#[derive(Debug, Clone, Copy)]
enum LineEnd {
    Said,
    /// Not said in time: it waits for the device's next talk.
    Missed(&'static str),
    /// It will not be said.
    Dropped(&'static str),
}

/// Why a line not said in time is not said late (the hand check of 09.12, findings 17, 18): it is older than a few
/// minutes; a later work with the same words began since (it is answered, or being answered, another way — «Основной
/// агент недоступен» and the next agent's result); or the work changed meanwhile (decided, said, a new line). None:
/// it is still the news.
pub(super) fn stale_line(works: &[Work], work: &Work, line: &super::works::WorkLine, now: u64) -> Option<&'static str> {
    use super::works::{lines, same_words};
    if now.saturating_sub(line.at) > lines::LATE_MS {
        return Some(lines::OLD);
    }
    if work.said_at.is_some() || work.result.as_ref().is_none_or(|result| result.line != line.text) {
        return Some(lines::CHANGED);
    }
    let words = |work: &Work| work.said.clone().unwrap_or_else(|| work.brief.clone());
    let newer = works
        .iter()
        .filter(|later| later.id != work.id && later.started_at > work.started_at)
        .any(|later| same_words(&words(later), &words(work)));
    newer.then_some(lines::NEWER_WORK)
}

/// The device a work was touched on last (docs/plans/audio-interface-3.md, «Н1»): where its last phrase came from —
/// its start, a note, «и ещё…» —, so that its «Готово» is said there; where it began, when nothing came after.
pub fn touched_on(work: &Work) -> &str {
    super::thinking::last_device(work)
}

/// The skill an agent's work wrote last, kept off until the person's «да» (stage 3 of
/// docs/plans/agent-first-decisions.md): its name is the id, what it can do the title.
fn made_skill(work: &Work) -> Option<&super::works::Made> {
    (work.kind == super::works::SYSTEM)
        .then(|| work.made.iter().rev().find(|made| made.kind == super::works::made::SKILL))
        .flatten()
}

/// The first letter in upper case.
/// Who answers, as the course names them: the person, else the household.
fn who_of(origin: &Origin) -> String {
    origin.who.as_deref().map(crate::course::person).unwrap_or_else(|| crate::course::HOUSEHOLD.into())
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The agent whose own timer began the work: `agent-<id>`, the source its freedom and «Журнал» go by.
pub(crate) fn agent_source(work: &Work) -> Option<String> {
    let own = super::agent_events::own_timer(&work.origin);
    work.system.clone().filter(|system| own && crate::outbox::sources::agent_of(system).is_some())
}

/// The signs that end a question, in the scripts of the packs and beyond: «?», the full-width «？» of Chinese and
/// Japanese, the Arabic and Urdu «؟», the Greek «;», the Armenian «՞», the Ethiopic «፧».
const QUESTION_MARKS: &[char] = &['?', '？', '؟', '\u{37e}', '՞', '፧'];

/// The question an agent's end text asks the person (layer 1 of docs/plans/continuous-talk-b9-fixes.md): its last
/// sentence, when it ends with a question mark of any script, past closing quotes and brackets. None: no sign shows
/// one. An end that asks with no sign («…напишите, откуда лететь.», work 617) is «Чутьё»'s to read (layer 4's line
/// classifier), never a list of words.
pub(super) fn end_asks(text: &str) -> Option<String> {
    let closers: &[char] = &['"', '\'', '»', '”', '’', ')', ']', '}', '*', '_', '`'];
    let text = text.trim_end().trim_end_matches(|c: char| closers.contains(&c) || c.is_whitespace());
    let last = text.chars().next_back()?;
    if !QUESTION_MARKS.contains(&last) {
        return None;
    }
    // The sentence it ends: from the end of the one before it, or the line before it.
    let body = &text[..text.len() - last.len_utf8()];
    let ends: &[char] = &['.', '!', '…', '。', '！', '।', '۔', '\n'];
    let start = body
        .char_indices()
        .rev()
        .find(|(_, c)| ends.contains(c) || QUESTION_MARKS.contains(c))
        .map_or(0, |(at, c)| at + c.len_utf8());
    let sentence = text[start..].trim().trim_start_matches(['-', '*', '•', ' ', '«', '“', '„', '"']).trim();
    (sentence.chars().count() > 1).then(|| sentence.to_string())
}

/// Whether the work's question waits for an answer: «Рассказать подробнее?» (`More`) only offers more, it is no
/// question that may pass the quiet hours or an agent's freedom.
fn asks_for_real(work: &Work) -> bool {
    work.question.as_ref().and_then(|question| question.kind).is_some_and(|kind| kind != Kind::More)
}

/// What of a background work's end is said (layer 6's gate for outside text, retold.rs): its summary, the question its
/// end asks by its sign, why it failed — each in the work's language, as it came, said again, or left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct EndWords {
    /// The summary as said: none — there is none, or it is left out.
    summary: Option<String>,
    /// The question the end asks by the sign of its last sentence (`end_asks`), as said. Never left out.
    ask: Option<String>,
    /// Whether the summary held that question as it came: then the summary alone is said.
    ask_in_summary: bool,
    /// Why a failed work failed (the executor's error, else the line it reported): none — nothing told; `Some(None)`
    /// — told, and left out.
    why: Option<Option<String>>,
}

impl TalkLayer {
    /// The words of a background work's end, through the gate for outside text: each line in another language than
    /// the work's is said again by the model, or left out (retold.rs).
    pub(super) async fn end_words(&self, work: &Work, told: &Told) -> EndWords {
        let summary = told.summary.as_deref().map(str::trim).filter(|summary| !summary.is_empty());
        let text = told.more.as_deref().filter(|more| !more.trim().is_empty()).or(told.summary.as_deref());
        let ask = text.and_then(end_asks);
        let ask_in_summary = matches!((summary, ask.as_deref()), (Some(summary), Some(ask)) if summary.contains(ask));
        let why = (work.state == WorkState::Failed).then(|| {
            let reported = work.result.as_ref().map(|result| result.line.trim()).filter(|line| !line.is_empty());
            told.error.clone().or(reported.map(str::to_string))
        });
        let mut said = EndWords { ask_in_summary, ..EndWords::default() };
        if let Some(summary) = summary {
            said.summary = self.in_work_language(work, Outside::End, summary).await;
        }
        if let Some(ask) = ask {
            said.ask = self.in_work_language(work, Outside::Ask, &ask).await;
        }
        if let Some(why) = why.flatten() {
            said.why = Some(self.in_work_language(work, Outside::Why, &why).await);
        }
        said
    }
}

impl TalkLayer {
    /// What an ended work says beside its name and its state, which a row and a card have already: why it did not come
    /// out, or what it came to (docs/plans/task-threads.md, section 1). Its record keeps the line as it was said aloud,
    /// with both of them in it («{title}: готово.»), so the reason is taken out of it, and a line of the state alone says
    /// nothing here, whatever the task is called by now. A run stopped while it waited for an answer says nothing either.
    pub fn came_to(&self, work: &Work) -> Option<String> {
        beside_its_state(pack::of(self.lang_of_work(work)), work)
    }
}

fn beside_its_state(pack: &Pack, work: &Work) -> Option<String> {
    let result = work.result.as_ref().filter(|_| !work.let_go())?;
    let words = &pack.work;
    let line = result.line.trim();
    let whys = [words.say.failed_why_line, words.background.failed, words.folder.failed, words.folder.unfinished];
    if let Some(why) = whys.iter().find_map(|frame| pack::unfill(frame, line, "why")) {
        return Some(capitalized(&why));
    }
    if let Some(summary) = result.summary.as_deref().map(str::trim).filter(|summary| !summary.is_empty()) {
        return Some(summary.to_string());
    }
    let states = [words.say.ready_line, words.background.done, words.say.failed_line, words.say.unfinished_line];
    let states = states.map(super::recent::first_phrase);
    if line.starts_with(words.background.done_plain)
        || states.iter().any(|state| pack::unfill(state, line, "title").is_some())
    {
        return None;
    }
    // The name at its head, in quotes or without.
    let after_name = line.split_once(work.title.trim()).filter(|(head, _)| !head.contains(char::is_alphanumeric));
    let left = after_name.map_or(line, |(_, rest)| rest.trim_start_matches(|mark: char| !mark.is_alphanumeric()));
    Some(capitalized(left)).filter(|left| !left.is_empty())
}

/// The one pointer a spoken «done» may end with (the hand check of 11.12, R2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pointer {
    /// More is told aloud on a «да»: «Рассказать подробнее?».
    More,
    /// The rest is in the panel: «Подробности в чате.»
    Panel,
    /// None: the result stands on a screen already (the agent's card in the chat).
    None,
}

/// The first word of a spoken end: how far the work came, by whoever did it (`HowFar`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Head {
    Done,
    Part,
    Not,
    /// Its doer did not say: its own words come first, with no word of the home's before them.
    Unsaid,
}

/// A background work's spoken «done», put together of parts (the hand check of 11.12, R2: «Пусть агент составит три
/// варианта ужина и спросит меня, како…: готово. Вот три варианта ужина … Подробности в чате. Рассказать
/// подробнее?»): what tells which work it was, the retelling, one pointer at most.
///
/// Decided by what the parts are, never by what their words say, so it holds in every language:
/// - A retelling (the agent's own words, written to be said) names the work itself: «Готово. {retelling}».
/// - No retelling: the work's name, when it has one (`named`: given by a model or a card, not only the task's words,
///   `folder::titled_by_words`) — «{name}: готово.»; the person's own words are no name to say back to them: «Готово.».
/// - «Готово» is only for what its doer said is done (`head`): a part done or nothing done has its own first word, and a
///   doer that did not say is quoted alone.
/// - The pointer is the one `pointer` says.
pub(super) fn done_line(
    words: &pack::BackgroundWords,
    head: Head,
    named: Option<&str>,
    summary: Option<&str>,
    pointer: Pointer,
) -> String {
    let summary = summary.map(str::trim).filter(|summary| !summary.is_empty());
    let named = named.map(str::trim).filter(|name| !name.is_empty());
    let own;
    let (head, summary) = match (head, summary, named) {
        (Head::Part, summary, _) => (words.part_plain.to_string(), summary),
        (Head::Not, summary, _) => (words.not_plain.to_string(), summary),
        (Head::Unsaid, Some(summary), _) => {
            own = capitalized(summary);
            (String::new(), Some(own.as_str()))
        }
        (_, None, Some(name)) => (fill(words.done, &[("title", name)]), None),
        (_, summary, _) => (words.done_plain.to_string(), summary),
    };
    let tail = match pointer {
        Pointer::More => words.more_q,
        Pointer::Panel => words.in_panel,
        Pointer::None => "",
    };
    // The one composer (layer 5): «Готово.» is not put before a summary that begins with it.
    pack::line(&head, &[summary.unwrap_or_default(), tail])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::talk::origin::Activator;
    use crate::talk::works::{lines, NewWork, WorkLine, FOLDER};

    /// What a card's button may not say: a press sends it as the person's own words.
    #[test]
    fn a_button_may_not_say_what_a_question_hears_as_its_answer() {
        for answer in ["Да", "да!", "Yes", "Давай", "Нет", "Да, отправляй", "Второй", "Продолжай", "Ok"]
        {
            assert!(answers_a_question(answer), "{answer}");
        }
        for phrase in ["Сеансы", "Сравнить цены", "Ещё фильмы", "Только сегодня", "More films", "Сеансы: Тихий берег"]
        {
            assert!(!answers_a_question(phrase), "{phrase}");
        }
    }

    /// An end asks by the sign its last sentence ends with, in any script, never by its words (layer 1): the
    /// sentence that asks, past quotes and a list's mark; an end with no sign asks nothing a rule can tell.
    #[test]
    fn an_end_asks_by_the_sign_of_its_last_sentence() {
        assert_eq!(end_asks("Нашла три отеля. Какой забронировать?").as_deref(), Some("Какой забронировать?"));
        assert_eq!(end_asks("Found three.\nWhich one should I book?\n").as_deref(), Some("Which one should I book?"));
        assert_eq!(end_asks("Вот так. «Какой взять?»").as_deref(), Some("Какой взять?"));
        assert_eq!(end_asks("- Какой выбрать?").as_deref(), Some("Какой выбрать?"));
        assert_eq!(end_asks("找到三家酒店。要订哪一家？").as_deref(), Some("要订哪一家？"));
        assert_eq!(end_asks("تین ہوٹل ملے۔ کون سا بک کروں؟").as_deref(), Some("کون سا بک کروں؟"));
        assert_eq!(end_asks("Готово."), None);
        assert_eq!(end_asks("Жду город вылета: напишите, откуда лететь (по умолчанию ближайшие выходные)."), None);
        assert_eq!(end_asks("?"), None);
    }

    /// 29.12: «Готово. Не смогла открыть сеанс…». «Готово» is for what its doer said is done, a part done and nothing
    /// done have words of their own, and a doer that did not say is quoted alone: in every pack.
    #[test]
    fn the_first_word_is_what_the_doer_said_of_it() {
        let ru = &pack::of(crate::memory::text::Lang::Ru).work.background;
        let summary = "не смогла открыть сеанс в папке сайта.";
        let said = |head| done_line(ru, head, Some("Сеанс"), Some(summary), Pointer::None);
        assert_eq!(said(Head::Done), format!("Готово. {summary}"));
        assert_eq!(said(Head::Part), format!("Сделано не всё. {summary}"));
        assert_eq!(said(Head::Not), format!("Не получилось. {summary}"));
        assert_eq!(said(Head::Unsaid), "Не смогла открыть сеанс в папке сайта.");
        for file in ["de", "tr", "vi"] {
            let path = format!("{}/../../gateway/locales/talk/{file}.json", env!("CARGO_MANIFEST_DIR"));
            let pack = Pack::read(&std::fs::read_to_string(path).unwrap()).unwrap();
            let words = &pack.work.background;
            for head in [Head::Part, Head::Not, Head::Unsaid] {
                let line = done_line(words, head, Some("X"), Some("Y."), Pointer::None);
                assert!(line.ends_with("Y.") && !line.contains(words.done_plain), "{file}: {line}");
            }
        }
    }

    /// R2 of the hand check of 11.12: the spoken «done» is the retelling when there is one, else the work's name when
    /// it has one, and one pointer at most — decided by what the parts are, in every pack.
    #[test]
    fn the_spoken_done_is_the_retelling_else_the_name_and_one_pointer() {
        let ru = &pack::of(crate::memory::text::Lang::Ru).work.background;
        // Work 408: its title was the person's own words; the agent's retelling says what it is.
        let dinner = "Вот три варианта ужина: паста с креветками, куриная грудка с овощами и веган-карри.";
        assert_eq!(
            done_line(ru, Head::Done, None, Some(dinner), Pointer::More),
            format!("Готово. {dinner} Рассказать подробнее?")
        );
        // A work with a name and a retelling: the retelling tells which work it was, whatever its words.
        let films = "Карточка уже в чате.";
        assert_eq!(
            done_line(ru, Head::Done, Some("Три страшных фильма на вечер"), Some(films), Pointer::None),
            format!("Готово. {films}")
        );
        assert_eq!(
            done_line(ru, Head::Done, Some("Медленное дело"), Some("Найдено три позиции."), Pointer::Panel),
            "Готово. Найдено три позиции. Подробности в чате."
        );
        // No retelling: the name, when the work has one; the person's own words are never said back.
        assert_eq!(
            done_line(ru, Head::Done, Some("Медленное дело"), None, Pointer::Panel),
            "Медленное дело: готово. Подробности в чате."
        );
        assert_eq!(done_line(ru, Head::Done, None, None, Pointer::Panel), "Готово. Подробности в чате.");
        assert_eq!(done_line(ru, Head::Done, None, Some("  "), Pointer::None), "Готово.");
        assert_eq!(done_line(ru, Head::Done, Some(" "), None, Pointer::None), "Готово.", "a blank name is none");
        // The same parts in English, and in a pack read from its file.
        let en = &pack::of(crate::memory::text::Lang::En).work.background;
        assert_eq!(
            done_line(en, Head::Done, Some("Three films"), Some("Here are three films."), Pointer::More),
            "Done. Here are three films. Shall I tell you more?"
        );
        for file in ["de", "tr", "vi"] {
            let text = std::fs::read_to_string(format!(
                "{}/../../gateway/locales/talk/{file}.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let pack = Pack::read(&text).unwrap();
            let words = &pack.work.background;
            let line = done_line(words, Head::Done, Some("X"), Some("Y."), Pointer::Panel);
            assert_eq!(line, format!("{} Y. {}", words.done_plain, words.in_panel), "{file}");
            let line = done_line(words, Head::Done, Some("X"), None, Pointer::None);
            assert_eq!(line, fill(words.done, &[("title", "X")]), "{file}");
        }
    }

    /// Layer 5 (the owner's check 94 of 20.12, work 615: «Готово. Готово: в Заметках создана заметка…»): a retelling
    /// that begins with the pack's «Готово» gets no «Готово.» before it, in every pack; a name with its own full stop
    /// gives one full stop.
    #[test]
    fn a_retelling_that_begins_with_done_gets_no_done_before_it() {
        let ru = &pack::of(crate::memory::text::Lang::Ru).work.background;
        let made = "Готово: в Заметках создана заметка «Покупки» с молоком, хлебом и яйцами.";
        assert_eq!(done_line(ru, Head::Done, None, Some(made), Pointer::None), made);
        assert_eq!(done_line(ru, Head::Done, None, Some("Готово."), Pointer::None), "Готово.");
        assert_eq!(
            done_line(ru, Head::Done, Some("Ответить по почте."), None, Pointer::None),
            "Ответить по почте: готово."
        );
        let en = &pack::of(crate::memory::text::Lang::En).work.background;
        assert_eq!(
            done_line(en, Head::Done, None, Some("Done: the note is made."), Pointer::More),
            "Done: the note is made. Shall I tell you more?"
        );
        for file in ["de", "tr", "vi", "uk"] {
            let text = std::fs::read_to_string(format!(
                "{}/../../gateway/locales/talk/{file}.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let pack = Pack::read(&text).unwrap();
            let words = &pack.work.background;
            let summary = format!("{} Y.", words.done_plain.trim_end_matches(['.', '!']));
            assert_eq!(done_line(words, Head::Done, None, Some(&summary), Pointer::None), summary, "{file}");
        }
    }

    fn work(timer: bool, system: Option<&str>, kind: Option<Kind>) -> Work {
        let layer = TalkLayer::new(Some(Arc::new(crate::storage::Db::memory())), EventBus::new());
        let mut origin = Origin::computer(Activator::Text);
        if timer {
            origin.name = Some(super::super::agent_events::TIMER.to_string());
        }
        let mut work = layer.works.create(NewWork {
            kind: FOLDER,
            face: None,
            executor: "folder".into(),
            target: None,
            title: "Курс биткоина".into(),
            brief: "Проверь курс биткоина".into(),
            origin,
            again: false,
        });
        work.system = system.map(str::to_string);
        work.question = kind.map(|kind| {
            serde_json::from_value::<Question>(serde_json::json!({ "text": "Рассказать подробнее?", "until": 0 }))
                .map(|question| Question { kind: Some(kind), ..question })
                .unwrap()
        });
        work
    }

    /// The hand check of 23.12: a row under a task's name said «Готово · Отели в Лиссабоне: готово.». A row has the name
    /// and the state already, in every language: it gets what they do not say, and nothing when there is nothing else.
    #[test]
    fn a_row_gets_what_its_name_and_its_state_do_not_say() {
        let mut work = work(false, None, None);
        let mut came_to = |pack: &Pack, line: &str, summary: Option<&str>| {
            work.result =
                Some(WorkResult { line: line.into(), summary: summary.map(str::to_string), ..WorkResult::default() });
            beside_its_state(pack, &work)
        };
        let packs = format!("{}/../../gateway/locales/talk", env!("CARGO_MANIFEST_DIR"));
        let mut read = 0;
        for file in std::fs::read_dir(packs).unwrap() {
            let pack = Pack::read(&std::fs::read_to_string(file.unwrap().path()).unwrap()).unwrap();
            let words = &pack.work;
            read += 1;
            // A later run's line is told by the title it had then, whatever the task is called.
            let line = |frame: &str, why: &str| fill(frame, &[("title", "Отели"), ("why", why), ("summary", "")]);
            let done = done_line(&words.background, Head::Done, Some("Отели"), None, Pointer::More);
            for said in [
                line(words.say.ready_line, ""),
                line(words.say.failed_line, ""),
                line(words.say.unfinished_line, ""),
                words.background.done_plain.to_string(),
                done,
            ] {
                assert_eq!(came_to(&pack, &said, None), None, "{said}");
            }
            for frame in
                [words.say.failed_why_line, words.background.failed, words.folder.failed, words.folder.unfinished]
            {
                let said = line(frame, "нет связи с сайтом");
                assert_eq!(came_to(&pack, said.trim(), None).as_deref(), Some("Нет связи с сайтом"), "{said}");
            }
            let told = done_line(&words.background, Head::Done, None, Some("Нашла три отеля."), Pointer::More);
            assert_eq!(came_to(&pack, &told, Some("Нашла три отеля.")).as_deref(), Some("Нашла три отеля."));
        }
        assert!(read > 10, "{read}");
        let ru = pack::of(crate::memory::text::Lang::Ru);
        assert_eq!(came_to(ru, "«Курс биткоина»: поменяла цвет.", None).as_deref(), Some("Поменяла цвет."));
        assert_eq!(came_to(ru, "Поменяла курс биткоина.", None).as_deref(), Some("Поменяла курс биткоина."));
        assert_eq!(came_to(ru, "  ", None), None);
    }

    /// Hand check 05.12: what an agent's own timer brought is the agent's news, under its freedom, the quiet hours and
    /// its «Журнал»; a person's task given to the agent is not.
    #[test]
    fn an_agents_timer_work_is_its_own_news() {
        assert_eq!(agent_source(&work(true, Some("agent-k1"), None)).as_deref(), Some("agent-k1"));
        assert_eq!(agent_source(&work(false, Some("agent-k1"), None)), None, "a person's task");
        assert_eq!(agent_source(&work(true, None, None)), None, "no agent");
    }

    /// A station that says nothing to its end (no callback in 5 s): how often it was asked.
    struct Mute(std::sync::atomic::AtomicUsize);

    impl crate::ear::TurnStation for Mute {
        fn ask(
            &self,
            _: &str,
            _: crate::core::capabilities::Intent,
            _: String,
            _: Arc<dyn Fn() -> bool + Send + Sync>,
        ) -> futures::future::BoxFuture<'static, bool> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::pin(async { false })
        }

        fn hearing(&self, _: &str) -> bool {
            false
        }

        fn ringing(&self, _: &str) -> bool {
            false
        }
    }

    /// A work's line as a door's notice; said until when.
    fn at_door(layer: &TalkLayer, work: &Work, text: &str) -> Option<u64> {
        layer.door_line(work, COMPUTER, line_notice(work, text))?.until
    }

    fn line_notice(work: &Work, text: &str) -> Notice {
        use crate::door::{Expects, NoticeWhy, Urgency};
        Notice {
            notice: format!("work:{}", work.id),
            text: text.into(),
            speaker: None,
            why: NoticeWhy::WorkReady,
            work: Some(work.id.clone()),
            question: None,
            urgency: Urgency::Now,
            to: None,
            until: None,
            expects: Expects::Free,
            waited: false,
        }
    }

    fn agent_task(layer: &TalkLayer, brief: &str, state: WorkState, line: &str) -> Work {
        let work = layer.works.create(NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: brief.into(),
            brief: brief.into(),
            origin: Origin::station("kitchen", true),
            again: false,
        });
        layer
            .works
            .update(&work.id, |work| {
                work.state = state;
                work.result = Some(WorkResult { line: line.into(), ..WorkResult::default() });
            })
            .unwrap()
    }

    async fn until(what: &str, check: impl Fn() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while !check() {
            assert!(std::time::Instant::now() < end, "timed out waiting: {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Phones' calls as a test says them.
    #[derive(Default)]
    struct Calls(std::sync::Mutex<Option<&'static str>>);

    impl crate::talk::PhoneEars for Calls {
        fn open(&self, device: &str) -> bool {
            self.0.lock().unwrap().is_some_and(|open| open == device)
        }

        fn computer_moved(&self) -> Option<String> {
            self.0.lock().unwrap().map(str::to_string)
        }
    }

    /// docs/plans/voiced-results.md, rules 2–4: a phone in a call says its line itself, so nothing else is put for it;
    /// with the call over the line is in the chat alone and «Журнал» says so. What the computer's person asked goes to
    /// the phone they talk on, waited for even at night.
    #[tokio::test]
    async fn a_phone_hears_its_result_in_the_call_and_has_it_in_the_chat_after() {
        const PHONE: &str = "phone:p1";
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        let settings = Arc::new(crate::settings::service::SettingsService::new(db.clone(), EventBus::new()));
        let hours = crate::settings::definitions::QuietHours { from: 0, to: 24 * 60 - 1 };
        settings.set(&crate::settings::definitions::QUIET_HOURS, &hours, None).unwrap();
        let outbox = crate::outbox::Outbox::new(db, settings, false, Arc::new(|| chrono_tz::UTC), Arc::new(|| None));
        layer.set_outbox(&outbox);
        let calls = Arc::new(Calls::default());
        layer.set_phones(calls.clone());
        let made = |device: &str, title: &str| {
            let work = agent_task(&layer, title, WorkState::Done, "Борщ: полтора часа.");
            layer.works.update(&work.id, |work| work.origin = Origin::station(device, true)).unwrap()
        };

        *calls.0.lock().unwrap() = Some(PHONE);
        let on_phone = made(PHONE, "Рецепт борща");
        layer.ready_aloud(&on_phone);
        assert!(outbox.journal(None, 10).is_empty(), "the phone's door says it: no copy");
        let said = layer
            .door_line(&on_phone, PHONE, line_notice(&on_phone, "Борщ: полтора часа."))
            .expect("said into the call");
        assert!(said.waited, "they are in the call: at night too");
        assert_eq!(outbox.journal(None, 10)[0].via.as_deref(), Some("door:phone:p1"));
        assert_eq!(layer.ear_for(COMPUTER), PHONE, "the computer's person talks on the phone");

        *calls.0.lock().unwrap() = None;
        assert_eq!(layer.ear_for(COMPUTER), COMPUTER);
        let after = made(PHONE, "Меню на неделю");
        layer.ready_aloud(&after);
        let source = crate::outbox::sources::work(&after.id);
        let kept = outbox.journal(Some(&source), 10);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].via.as_deref(), Some("chat"), "the call is over: the chat has it");
    }

    /// docs/plans/voiced-results.md, rule 4: a station that did not say the line to its end did not say it.
    #[tokio::test]
    async fn a_station_that_was_not_heard_did_not_say_it() {
        let layer = TalkLayer::new(Some(Arc::new(crate::storage::Db::memory())), EventBus::new());
        layer.set_turns(Arc::new(Mute(Default::default())));
        let work = agent_task(&layer, "Рецепт борща", WorkState::Done, "Борщ: полтора часа.");
        assert!(!layer.clone().said_on_station(work.id.clone(), true).await);
        layer.works.update(&work.id, |work| work.said_at = Some(now_ms())).unwrap();
        assert!(layer.clone().said_on_station(work.id, true).await, "said before");
    }

    /// Findings 17 and 18 of the hand check of 09.12: a failure the station did not say (no callback) stays on the
    /// work as a line with the reason; after the device's next talk it is not said, since a later work with the same
    /// words began meanwhile — it is dropped and written as `line.dropped`.
    #[tokio::test]
    async fn a_line_not_said_in_time_is_kept_and_dropped_once_a_later_work_has_the_same_words() {
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        let station = Arc::new(Mute(Default::default()));
        layer.set_turns(station.clone());
        let failed = agent_task(&layer, "Найди три фильма на вечер", WorkState::Failed, "не получилось");
        layer.say_on_station(failed.id.clone(), true);
        let line = || layer.works.get(&failed.id).unwrap().lines.first().cloned();
        until("kept as missed", || line().is_some_and(|line| line.missed.as_deref() == Some(lines::UNSAID))).await;
        assert!(line().unwrap().waits());
        assert_eq!(layer.late_line("hall", now_ms()), None, "another device has nothing to say");

        // The task said again went to the next agent, and its result came.
        agent_task(&layer, "найди три фильма на вечер", WorkState::Done, "готово");
        assert_eq!(layer.late_line("kitchen", now_ms()), None, "the old failure is not said");
        assert_eq!(line().unwrap().dropped.as_deref(), Some(lines::NEWER_WORK));
        let updated = layer.works.get(&failed.id).unwrap().updated_at;
        assert_eq!(updated, failed.updated_at, "a dropped line brings the old work into no focus");
        crate::course::flush(&db);
        let filter =
            crate::course::Filter { kinds: vec![crate::course::kinds::LINE_DROPPED.into()], ..Default::default() };
        let dropped = crate::course::read(&db, &filter).unwrap();
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].event.work.as_deref(), Some(failed.id.as_str()));
        assert_eq!(dropped[0].event.data.as_ref().unwrap()["reason"], "newer_work");
        assert_eq!(dropped[0].event.data.as_ref().unwrap()["missed"], "unsaid");
        assert_eq!(station.0.load(std::sync::atomic::Ordering::SeqCst), 1, "asked once, not late");
    }

    /// Layer 5 (the owner's check 94 of 20.12: work 615's «Готово» waited in the computer's queue and was said 19
    /// minutes late): the computer's door keeps a work's line on the work as meant, with a station's age. Asked again
    /// (the other Thinking, the line said once more after a turn) it is the same line with the same age; said, it is
    /// marked said; first meant longer than `late` ago, it is let go as `line.dropped` and is not said. Its words are
    /// the chat's already, from the work's end.
    #[tokio::test]
    async fn a_door_line_is_said_until_late_after_it_was_first_meant() {
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        let made = agent_task(&layer, "Создай заметку покупки", WorkState::Done, "Готово: заметка «Покупки».");
        let text = "Готово: заметка «Покупки».";
        let until = at_door(&layer, &made, text).expect("a fresh line is said");
        assert!(until > now_ms() && until <= now_ms() + crate::talk::windows::LATE);
        assert_eq!(at_door(&layer, &made, text), Some(until), "the same line, the same age");
        assert_eq!(layer.works.get(&made.id).unwrap().lines.len(), 1);
        layer.door_told(&made.id, COMPUTER, DoorTold::Said);
        assert!(layer.works.get(&made.id).unwrap().lines[0].said_at.is_some());

        let late = agent_task(&layer, "Ответь по почте", WorkState::Done, "Готово: письмо отправлено.");
        let old = now_ms() - crate::talk::windows::LATE - 1_000;
        let text = "Готово: письмо отправлено.";
        layer.works.update(&late.id, |work| {
            let line = WorkLine {
                device: COMPUTER.into(),
                text: text.into(),
                at: old,
                said_at: None,
                missed: None,
                dropped: None,
            };
            work.lines.push(line);
        });
        assert_eq!(at_door(&layer, &late, text), None, "too old to say");
        assert_eq!(layer.works.get(&late.id).unwrap().lines[0].dropped.as_deref(), Some(lines::OLD));
        // A line the ear let go as it waited: the same record.
        let waited = agent_task(&layer, "Найди рецепт", WorkState::Done, "Готово: рецепт.");
        assert!(at_door(&layer, &waited, "Готово: рецепт.").is_some());
        layer.door_told(&waited.id, COMPUTER, DoorTold::Late);
        assert_eq!(layer.works.get(&waited.id).unwrap().lines[0].dropped.as_deref(), Some(lines::OLD));
        crate::course::flush(&db);
        let filter =
            crate::course::Filter { kinds: vec![crate::course::kinds::LINE_DROPPED.into()], ..Default::default() };
        let dropped = crate::course::read(&db, &filter).unwrap();
        let works: Vec<_> = dropped.iter().filter_map(|row| row.event.work.clone()).collect();
        assert!(works.contains(&late.id) && works.contains(&waited.id), "{works:?}");
    }

    /// A line not said in time is said after the next talk while it is the news; one older than five minutes, or of a
    /// work decided meanwhile, is not; of two waiting on a device only the newer is said.
    #[test]
    fn a_late_line_is_said_only_while_it_is_the_news() {
        let layer = TalkLayer::new(None, EventBus::new());
        let wait = |work: &Work, at: u64| {
            layer.works.update(&work.id, |work| {
                let text = work.result.as_ref().unwrap().line.clone();
                let missed = Some(lines::UNSAID.to_string());
                let line = WorkLine { device: "kitchen".into(), text, at, said_at: None, missed, dropped: None };
                work.lines.push(line);
            });
        };
        let now = now_ms();
        let weather = agent_task(&layer, "Погода на выходные", WorkState::Done, "Погода: готово");
        wait(&weather, now - 1_000);
        let all = layer.works.all(None, None);
        let fresh = layer.works.get(&weather.id).unwrap();
        assert_eq!(stale_line(&all, &fresh, &fresh.lines[0], now), None);
        assert_eq!(stale_line(&all, &fresh, &fresh.lines[0], now + lines::LATE_MS + 2_000), Some(lines::OLD));
        let mut decided = fresh.clone();
        decided.said_at = Some(now);
        assert_eq!(stale_line(&all, &decided, &fresh.lines[0], now), Some(lines::CHANGED));

        let films = agent_task(&layer, "Три фильма", WorkState::Done, "Фильмы: готово");
        wait(&films, now - 500);
        assert_eq!(layer.late_line("kitchen", now).as_deref(), Some(films.id.as_str()), "the newer one");
        let weather = layer.works.get(&weather.id).unwrap();
        assert_eq!(weather.lines[0].dropped.as_deref(), Some(lines::NEWER_LINE));
    }

    /// The stage's hand check of 11.12, finding 9: a tap reaches a work's question only as its kind says
    /// (`asked::Kind::answers`), in the state it names; a kind only a phrase answers takes no tap at all.
    #[tokio::test]
    async fn a_tap_answers_a_question_only_as_its_kind_says() {
        let layer = TalkLayer::new(Some(Arc::new(crate::storage::Db::memory())), EventBus::new());
        let admin =
            crate::core::identity::principal::user_principal("u1", "Админ", crate::core::identity::Role::Admin, None);
        for kind in Kind::ALL {
            for state in [WorkState::Working, WorkState::Ready, WorkState::Failed] {
                let work = agent_task(&layer, "Курс биткоина", state, "Курс биткоина: готово.");
                let work = layer
                    .works
                    .update(&work.id, |work| work.question = Some(Question::new("Ну что?".into(), u64::MAX, *kind)))
                    .unwrap();
                let taken = kind.answers(None).taken_by(&work);
                let origin = Origin::computer(Activator::Text).of(&admin);
                let said = layer.answer_work(origin, &work.id, Answer::Details).await;
                assert_eq!(said.is_some(), taken, "{kind:?} on a work {}", state.as_str());
            }
        }
    }

    /// The hand check of 11.12, finding 24, and the hub's leftover of finding 9: «Ждёт вас» reads the same source as a
    /// tap — a work's question waits as its kind says (`asked::Kind::answers`). A hand-over on a failed work waits; a
    /// system's own question waits whether its work goes or ended; a permission waits only while its work goes, in its
    /// time.
    #[test]
    fn waiting_is_what_a_questions_kind_says_its_work_holds() {
        let layer = TalkLayer::new(Some(Arc::new(crate::storage::Db::memory())), EventBus::new());
        let asking = |kind: Kind, state: WorkState, until: u64| {
            let work = agent_task(&layer, "Меню на неделю", state, "Меню на неделю: готово.");
            let work = layer
                .works
                .update(&work.id, |work| work.question = Some(Question::new("Какой вариант?".into(), until, kind)))
                .unwrap();
            let waits = layer.waiting().iter().any(|waiting| waiting.id == work.id);
            (work, waits)
        };
        for kind in Kind::ALL {
            for state in [WorkState::Working, WorkState::Ready, WorkState::Failed] {
                let (work, waits) = asking(*kind, state, u64::MAX);
                assert_eq!(waits, kind.answers(None).taken_by(&work), "{kind:?} on a work {}", state.as_str());
            }
        }
        assert!(asking(Kind::Hand, WorkState::Failed, u64::MAX).1, "a hand-over on a failed work");
        assert!(asking(Kind::Question, WorkState::Working, now_ms() - 1).1, "an own question past the call");
        assert!(asking(Kind::Question, WorkState::Ready, u64::MAX).1, "an own question after the turn's end");
        assert!(!asking(Kind::Permission, WorkState::Working, now_ms() - 1).1, "a permission past its time");
        assert!(!asking(Kind::Permission, WorkState::Ready, u64::MAX).1, "a permission of an ended work");
    }

    /// «Рассказать подробнее?» only offers more: it passes no quiet hours and no freedom as a question would.
    #[test]
    fn tell_more_is_no_real_question() {
        assert!(!asks_for_real(&work(true, Some("agent-k1"), Some(Kind::More))));
        assert!(asks_for_real(&work(true, Some("agent-k1"), Some(Kind::Unfinished))));
        assert!(!asks_for_real(&work(true, Some("agent-k1"), None)));
    }

    /// The owner's word of 12.12: a ready thing asked in the chat that waits for keys says so first — no «На стол»
    /// yet, the board says «Ждёт ключа» — and once they are filled in, its question asks to put it on the desk. A
    /// station's thing is asked at once, as before: its «да» puts it on the desk waiting for the key.
    #[tokio::test]
    async fn a_ready_thing_waits_for_its_keys_in_the_chat_and_then_asks() {
        use futures::future::BoxFuture;

        use crate::talk::executor::{Closed, Doing, Executor, Facts, Reporter, Started};

        #[derive(Default)]
        struct Bench(std::sync::Mutex<Facts>);
        impl Executor for Bench {
            fn name(&self) -> &'static str {
                crate::talk::works::WORKSHOP
            }
            fn listen(&self, _reports: Reporter) {}
            fn start(&self, work: &Work) -> Result<Started, String> {
                Ok(Started { target: format!("thing-{}", work.id), title: work.title.clone(), note: None })
            }
            fn add(&self, _work: &Work, _text: &str) -> bool {
                false
            }
            fn thing(&self, _name: &str) -> Option<Started> {
                None
            }
            fn open<'a>(&'a self, target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
                Box::pin(async move { Ok(Started { target: target.into(), title: target.into(), note: None }) })
            }
            fn status(&self, _work: &Work) -> Option<Doing> {
                None
            }
            fn details(&self, _work: &Work) -> Option<String> {
                None
            }
            fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
                let facts = self.0.lock().unwrap().clone();
                Box::pin(async move { facts })
            }
            fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
                Box::pin(async { Ok(Put::Parked) })
            }
            fn stop(&self, _work: &Work) -> bool {
                true
            }
        }

        let layer = TalkLayer::new(None, EventBus::new());
        let bench = Arc::new(Bench::default());
        *bench.0.lock().unwrap() =
            Facts { needs: vec!["API-токен Hetzner".into()], needs_keys: true, ready: true, ..Facts::default() };
        layer.add_executor(bench.clone());
        let ready = |origin: Origin| {
            let work = layer.works.create(NewWork {
                kind: crate::talk::works::APP,
                face: Some(Face::Widget),
                executor: crate::talk::works::WORKSHOP.into(),
                target: None,
                title: "Hetzner: серверы".into(),
                brief: "серверы Hetzner".into(),
                origin,
                again: false,
            });
            layer
                .works
                .update(&work.id, |work| {
                    work.target = Some(format!("thing-{}", work.id));
                    work.state = WorkState::Ready;
                })
                .unwrap()
        };

        let typed = ready(Origin::computer(Activator::Text));
        layer.clone().finish(typed.clone()).await;
        let asked = layer.works.get(&typed.id).unwrap();
        let question = asked.question.clone().unwrap();
        assert!(question.text.contains("Сначала впишите API-токен Hetzner"), "{}", question.text);
        assert!(!question.text.contains("На стол"), "{}", question.text);
        let fill = question.fill.clone().unwrap();
        assert_eq!((fill.needs, fill.keys), (vec!["API-токен Hetzner".to_string()], true));
        assert_eq!(super::super::board::waits_of(&asked).as_deref(), Some("Ждёт ключа"));

        // The key is in: the question asks as any ready thing asks.
        *bench.0.lock().unwrap() = Facts { ready: true, ..Facts::default() };
        assert_eq!(layer.filled(&format!("thing-{}", typed.id)).await, Some(typed.id.clone()));
        let asked = layer.works.get(&typed.id).unwrap();
        let question = asked.question.clone().unwrap();
        assert_eq!(question.fill, None);
        assert!(question.text.ends_with("На стол или примерить?"), "{}", question.text);
        assert_eq!(super::super::board::waits_of(&asked), None);
        assert_eq!(layer.filled("thing-none").await, None, "no work waits for that thing");

        // A station cannot type a key: asked at once.
        *bench.0.lock().unwrap() =
            Facts { needs: vec!["API-токен Hetzner".into()], needs_keys: true, ready: true, ..Facts::default() };
        let spoken = ready(Origin::station("kitchen", true));
        layer.clone().finish(spoken.clone()).await;
        let question = layer.works.get(&spoken.id).unwrap().question.unwrap();
        assert_eq!(question.fill, None);
        assert!(question.text.contains("На стол или примерить?"), "{}", question.text);
    }

    /// A screen work's end says its result and asks nothing (the hand check of 17.12): «Рассказать подробнее?» took
    /// the screen talk's next command for its answer and sent it to the conversation. Its steps stay in its card.
    #[tokio::test]
    async fn a_screen_works_end_says_its_result_and_asks_nothing() {
        use futures::future::BoxFuture;

        use crate::talk::executor::{Closed, Doing, Executor, Facts, Reporter, Started, Told};

        struct Screen;
        impl Executor for Screen {
            fn name(&self) -> &'static str {
                "touch"
            }
            fn listen(&self, _reports: Reporter) {}
            fn start(&self, work: &Work) -> Result<Started, String> {
                Ok(Started { target: format!("touch{}", work.id), title: work.title.clone(), note: None })
            }
            fn add(&self, _work: &Work, _text: &str) -> bool {
                false
            }
            fn thing(&self, _name: &str) -> Option<Started> {
                None
            }
            fn open<'a>(&'a self, target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
                Box::pin(async move { Ok(Started { target: target.into(), title: target.into(), note: None }) })
            }
            fn status(&self, _work: &Work) -> Option<Doing> {
                None
            }
            fn details(&self, _work: &Work) -> Option<String> {
                None
            }
            fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
                Box::pin(async { Facts::default() })
            }
            fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
                Box::pin(async { Ok(Put::Parked) })
            }
            fn stop(&self, _work: &Work) -> bool {
                true
            }
            fn told(&self, _work: &Work) -> Option<Told> {
                Some(Told {
                    summary: Some("Открыла страницу в Dia.".into()),
                    more: Some("Услышал «открой страницу»\nОткрыл Dia, 0.9 с".into()),
                    ..Told::default()
                })
            }
        }

        let layer = TalkLayer::new(None, EventBus::new());
        layer.add_executor(Arc::new(Screen));
        let work = layer.works.create(NewWork {
            kind: crate::talk::works::TOUCH,
            face: None,
            executor: "touch".into(),
            target: None,
            title: "Открой страницу".into(),
            brief: "открой страницу".into(),
            origin: Origin::computer(Activator::Button),
            again: false,
        });
        let work = layer
            .works
            .update(&work.id, |work| {
                work.target = Some(format!("touch{}", work.id));
                work.state = WorkState::Ready;
            })
            .unwrap();
        layer.clone().finish(work.clone()).await;
        let done = layer.works.get(&work.id).unwrap();
        assert_eq!(done.result.as_ref().map(|result| result.line.as_str()), Some("Готово. Открыла страницу в Dia."));
        assert_eq!(done.question, None);
    }

    /// Layer 6's gate for outside text: an end told in another language than the work's is said again in it by the
    /// model, or left out — here no model stands. The summary is left out and the pointer says where the rest is;
    /// why a work failed, told in English in a Russian work, is left out of «не получилось»; the result keeps the
    /// original.
    #[tokio::test]
    async fn an_end_told_in_another_language_is_left_out_with_no_model() {
        use futures::future::BoxFuture;

        use crate::talk::executor::{Closed, Doing, Executor, Facts, Reporter, Started, Told};

        struct Teller(std::sync::Mutex<Told>);
        impl Executor for Teller {
            fn name(&self) -> &'static str {
                "teller"
            }
            fn listen(&self, _reports: Reporter) {}
            fn start(&self, work: &Work) -> Result<Started, String> {
                Ok(Started { target: format!("t{}", work.id), title: work.title.clone(), note: None })
            }
            fn add(&self, _work: &Work, _text: &str) -> bool {
                false
            }
            fn thing(&self, _name: &str) -> Option<Started> {
                None
            }
            fn open<'a>(&'a self, target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
                Box::pin(async move { Ok(Started { target: target.into(), title: target.into(), note: None }) })
            }
            fn status(&self, _work: &Work) -> Option<Doing> {
                None
            }
            fn details(&self, _work: &Work) -> Option<String> {
                None
            }
            fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
                Box::pin(async { Facts::default() })
            }
            fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
                Box::pin(async { Ok(Put::Parked) })
            }
            fn stop(&self, _work: &Work) -> bool {
                true
            }
            fn told(&self, _work: &Work) -> Option<Told> {
                Some(self.0.lock().unwrap().clone())
            }
        }

        let summary = "Ich habe drei Hotels in Lissabon gefunden, das günstigste kostet 80 Euro pro Nacht.";
        let teller = Arc::new(Teller(std::sync::Mutex::new(Told {
            summary: Some(summary.into()),
            more: Some(format!("{summary}\nHotel Avenida, 80 Euro.\nHotel Baixa, 95 Euro.")),
            ..Told::default()
        })));
        let layer = TalkLayer::new(None, EventBus::new());
        layer.add_executor(teller.clone());
        let ended = |state: WorkState| {
            let work = layer.works.create(NewWork {
                kind: crate::talk::works::TASK,
                face: None,
                executor: "teller".into(),
                target: None,
                title: "найди отели в Лиссабоне".into(),
                brief: "найди отели в Лиссабоне".into(),
                origin: Origin::computer(Activator::Button),
                again: false,
            });
            layer
                .works
                .update(&work.id, |work| {
                    work.target = Some(format!("t{}", work.id));
                    work.state = state;
                })
                .unwrap()
        };
        let work = ended(WorkState::Ready);
        assert_eq!(layer.lang_of_work(&work), "ru");
        layer.clone().finish(work.clone()).await;
        let done = layer.works.get(&work.id).unwrap();
        let result = done.result.clone().unwrap();
        assert_eq!(
            result.line, "найди отели в Лиссабоне: готово. Рассказать подробнее?",
            "the summary left out, the rest on «да»"
        );
        assert_eq!(result.summary.as_deref(), Some(summary), "the result keeps the original");

        *teller.0.lock().unwrap() = Told { error: Some("the project has no default model".into()), ..Told::default() };
        let work = ended(WorkState::Failed);
        layer.clone().finish(work.clone()).await;
        let failed = layer.works.get(&work.id).unwrap().result.unwrap().line;
        assert_eq!(failed, "найди отели в Лиссабоне: не получилось. Подробности в чате.");

        *teller.0.lock().unwrap() =
            Told { error: Some("в проекте не выбрана модель".into()), ..Told::default() };
        let work = ended(WorkState::Failed);
        layer.clone().finish(work.clone()).await;
        let failed = layer.works.get(&work.id).unwrap().result.unwrap().line;
        assert!(failed.contains("не получилось — в проекте не выбрана модель"), "{failed}");
    }
}
