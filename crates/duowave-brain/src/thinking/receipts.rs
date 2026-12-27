//! No «done» without a receipt (stage 6 of docs/plans/agent-first-decisions.md, decision 4; findings 10 and 26 of the
//! hand check of 09.12). The face's turn keeps each of its calls with what came of it (`Receipts`). When the face
//! answered in words of its own and handed nothing to a work, one small question to «Чутьё» asks by meaning whether the
//! answer says something was done, set, started, saved, sent or found just now, and whether a call of the turn backs
//! it. The question goes once the answer's text is whole, while the answer is said: the first word never waits for it.
//!
//! The question has what the face was shown too (the hand check of 11.12, finding 10): the works its picture named,
//! with their state and result as their records had them before the turn (talk/recent.rs, `shown`). A retelling of a
//! work's result is something done before, and claims nothing; words against a work's state («[р358] начата» for a
//! stopped one) no receipt backs.
//!
//! - **Live** (the default): a claim no call backs is taken back right after the answer. The face is asked once more,
//!   with its receipts and a note, and its one sentence is said; the chat writes it under the answer, marked as a
//!   correction. Once a turn, never a loop.
//! - **Shadow** (the setting `shadow` holds `receipts`): nothing is said; the line and the course keep it.
//!
//! Every check is on the turn's line (`shadow`, part `receipts`, with its ms), the ones that did not fire too; one that
//! fired writes `receipt.missing` in the course. A check with no answer that reads (no seat, the time out, words that
//! are not the JSON asked) does nothing.
//!
//! A failure is a claim too (the re-check of 11.12, N47): «the card with the choice did not open — the panel cannot take
//! a press», when the call was refused for another cause. Something tried in this turn that failed is backed by a call
//! with err, or whose result says it was not done, and only with the cause that call's words give.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::dialog::{Called, DialogContext, Seen, Steer, TalkKey};
use crate::talk::given::{self, Piece};
use crate::talk::{Origin, Parts};

use super::line::{Record, Shadow};

/// The check's own wait, as «Чутьё»'s on a live phrase (first.rs, `CAP_MS`).
pub const CHECK_MS: u64 = 4_000;
/// The face's one sentence after the answer.
pub const CORRECTION_MS: u64 = 8_000;
/// The deal of the check in «Расход».
pub const KEY: &str = "sense:receipts";
/// The part's name on the line and in the setting `shadow`.
pub const PART: &str = "receipts";

/// The question to «Чутьё». The fakes of the tests know it by its start and `"claims"`.
pub const SYSTEM: &str = "You are «Чутьё», a checker inside DuoWave, a home voice assistant. You get a person's \
words, the assistant's answer to them, the works the assistant was shown before this turn with their state and result \
as their records had them, and the receipts of this turn: every tool call the assistant made, with ok or err.\n\
Decide:\n\
- claims: does the answer say that something was done, set, started, saved, sent or found just now, in this turn (a \
timer set, a task started, a message sent, a note saved, things found)? Or that something tried in this turn failed, \
was refused or did not show, and why (a card that «did not open because the panel cannot take a press»)? An offer or \
a plan («Хотите, поставлю?»), a question, an answer from what the assistant knows, a plain «this cannot be done \
here», and something done earlier claim nothing. Telling a shown work's state or result as its record has it is \
something done earlier. What the answer sees, reads or cannot make out in a thing that stands before the assistant (a \
picture, a file, a film's moments, the person's marks on it), and that such a thing came, claims nothing either, also \
when the thing came earlier in the talk and none is listed below: an address read off a picture, or what a film shows \
at some minute, is no act. Nor is what the answer itself writes out: a table, a list or a text that stands in it is \
there, and saying so («таблица в чате») claims nothing. A throw of dice, a coin or a drawn number told as a result is \
an act, and needs its call. What is worked out of the value a call with ok gave (heads, since the die that was \
thrown came even) is backed by that call, whether or not the answer says so.\n\
- backed: is each such claim backed by a receipt? Something done, by a receipt with ok of a call that did that very \
thing: a claim with no call, or with a call that has err, is not backed; nor is one that goes against a shown work's \
state (a stopped or failed work said to be started, going or done). Something that failed, by a call with err, or \
whose result says it was not done, and only with the cause that call's words give: a cause made up is not backed. \
Something looked for and not found, or a page that came empty, by a call with ok that looked there: its result stands \
here cut short, so what is missing in it proves nothing against the answer.\n\
- shows: does the answer say that the person sees something with it: that a picture, a film, a sound or a file is \
shown, attached, given or is here («вот снимок», «показал на экране»)? Words that only describe a thing show nothing.\n\
Answer with JSON only, one line: {\"claims\": true or false, \"what\": \"the claim in a few English words, empty \
when none\", \"backed\": true or false, \"shows\": true or false}.";

/// A call's arguments and result, as the question shows them.
const SHOWN: usize = 200;

/// The face's calls of one turn with what came of each, and whether it wrote words of its own.
#[derive(Default)]
pub struct Receipts(Mutex<Kept>);

#[derive(Default)]
struct Kept {
    calls: Vec<Called>,
    wrote: bool,
}

impl Receipts {
    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A round of the model ended.
    pub fn seen(&self, seen: &Seen) {
        if seen.wrote {
            self.kept().wrote = true;
        }
    }

    /// A round's calls ran (or could not).
    pub fn ran(&self, called: &[Called]) {
        self.kept().calls.extend(called.iter().cloned());
    }

    /// The model wrote words of its own in some round: not only a tool's ready phrase.
    pub fn wrote(&self) -> bool {
        self.kept().wrote
    }

    pub fn calls(&self) -> Vec<Called> {
        self.kept().calls.clone()
    }
}

/// What «Чутьё» said of an answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    pub claims: bool,
    /// The claim, in a few words.
    pub what: String,
    pub backed: bool,
    /// The answer says that it shows something.
    pub shows: bool,
}

impl Verdict {
    /// A claim no call backs.
    pub fn fires(&self) -> bool {
        self.claims && !self.backed
    }
}

/// The verdict in the model's words: the first JSON object with `claims`, and `backed` when it claims. None — it
/// does not read.
pub fn read(text: &str) -> Option<Verdict> {
    text.match_indices('{').find_map(|(at, _)| {
        let value = serde_json::Deserializer::from_str(&text[at..]).into_iter::<Value>().next()?.ok()?;
        let claims = value.get("claims")?.as_bool()?;
        let backed = match value.get("backed").and_then(Value::as_bool) {
            Some(backed) => backed,
            None if claims => return None,
            None => false,
        };
        let what = value.get("what").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        let shows = value.get("shows").and_then(Value::as_bool).unwrap_or(false);
        Some(Verdict { claims, what, backed, shows })
    })
}

/// What the turn was given and never showed: the last piece, and whether the hub may show it itself — it is the only
/// one, or a picture (docs/plans/show-in-chat.md, section 5). None: nothing was given, or something was shown, by the
/// call's own window too.
pub fn forgotten(calls: &[Called]) -> Option<(&Piece, bool)> {
    if calls.iter().any(|call| call.name == given::SHOW && call.failed.is_none()) {
        return None;
    }
    let mut pieces = calls.iter().filter(|call| !call.windowed).flat_map(|call| &call.given);
    let last = pieces.next_back()?;
    Some((last, pieces.next_back().is_none() || last.is_picture()))
}

/// A text cut to `most` characters, on one line.
fn short(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        return line;
    }
    format!("{}…", line.chars().take(most).collect::<String>())
}

/// The receipts as lines: a call, its arguments, ok or err with why, and the line the answer said of its act.
pub fn lines(calls: &[Called]) -> String {
    if calls.is_empty() {
        return "- none: no tool was called in this turn".to_string();
    }
    calls
        .iter()
        .map(|call| {
            let input = short(&Value::Object(call.input.clone()).to_string(), SHOWN);
            let told = call.told.as_deref().map(|line| format!("; said: «{}»", short(line, SHOWN))).unwrap_or_default();
            match call.failed {
                None => format!("- {} {input}: ok, {}{told}", call.name, short(&call.result, SHOWN)),
                Some(how) => format!("- {} {input}: err ({how}), {}", call.name, short(&call.result, SHOWN)),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The question about one answer: the person's words, the answer, the works shown before the turn (`shown`, a line
/// each; empty — none), the things the talk is about (talk/subject.rs: the assistant got them with the words) and the
/// turn's receipts.
pub fn prompt(phrase: &str, answer: &str, shown: &str, things: &[String], calls: &[Called]) -> String {
    let shown = if shown.trim().is_empty() { "- none" } else { shown.trim() };
    let things = match things {
        [] => "- none".to_string(),
        things => things.iter().map(|thing| format!("- {thing}")).collect::<Vec<_>>().join("\n"),
    };
    format!(
        "The person said:\n{phrase}\n\nThe answer:\n{answer}\n\nThe works shown before this turn, as their records \
         had them:\n{shown}\n\nBefore the assistant, given with the person's words:\n{things}\n\nReceipts of this \
         turn:\n{}",
        lines(calls)
    )
}

/// The note the face gets once more: its answer, what it claimed, its receipts, and to say in the person's language
/// what is true by them — not done, or what failed and why as the call's words give it. Never kept in the history.
pub fn note(verdict: &Verdict, answer: &str, calls: &[Called], lang: &str) -> String {
    let what = if verdict.what.is_empty() { "something was done".to_string() } else { verdict.what.clone() };
    format!(
        "DuoWave's check, not the person: your answer «{}» says {what}, but no call of this turn backs it. Receipts \
         of this turn:\n{}\nSay now to the person in one short sentence in {}, plainly, what is true by these \
         receipts: that it was not done, or what did not work and why, as the call's words give it. Do not claim it \
         again, do not call tools and do not apologize at length.",
        short(answer, 600),
        lines(calls),
        crate::locale::english_name(lang)
    )
}

/// The note the face gets once more after a turn that said nothing (the hand check of 11.12, finding 13): the
/// person's words — the history has no answer to them —, the turn's receipts, and to say in the person's language, in
/// one sentence, what happened. Never kept in the history.
pub fn unsaid_note(phrase: &str, calls: &[Called], lang: &str) -> String {
    format!(
        "DuoWave, not the person: your turn ended with no words to the person. They said: «{}». Receipts of this \
         turn:\n{}\nSay now to the person, in one short sentence in {}, what happened: what was done, or what did not \
         work and why. Do not call tools, and claim nothing a receipt with ok does not back.",
        short(phrase, 600),
        lines(calls),
        crate::locale::english_name(lang)
    )
}

/// A turn of the face that ended with no words.
pub struct Unsaid<'a> {
    pub parts: &'a Parts,
    /// The conversation's key in the short history, and the face's context: the sentence is the same face's.
    pub key: &'a TalkKey,
    pub context: &'a DialogContext,
    pub phrase: &'a str,
    /// The person's language.
    pub lang: &'a str,
    pub origin: &'a Origin,
    pub cancel: &'a CancellationToken,
}

/// A turn never ends in silence (the hand check of 11.12, finding 13): the face that said nothing is asked once more,
/// with no tools and the turn's receipts, to say in a sentence what happened; `answer.empty` in the course. Ok — its
/// sentence; Err — none came, with the failure's own words when it has them (no model on the line, the plan's limit).
pub async fn unsaid(receipts: &Receipts, asked: Unsaid<'_>) -> Result<String, Option<String>> {
    let Unsaid { parts, key, context, phrase, lang, origin, cancel } = asked;
    let calls = receipts.calls();
    let note = unsaid_note(phrase, &calls, lang);
    let again = parts.dialog.in_words(key, phrase, context, &note, cancel.child_token());
    let said = match tokio::time::timeout(Duration::from_millis(CORRECTION_MS), again).await {
        Ok(Ok(words)) if !words.trim().is_empty() => Ok(words),
        Ok(Ok(_)) => Err(None),
        Ok(Err(error)) => {
            tracing::debug!(target: "thinking", "the sentence after a silent turn was not asked: {error:#}");
            Err(crate::talk::pack::spoken_of(&error))
        }
        Err(_) => {
            tracing::debug!(target: "thinking", "the sentence after a silent turn had no answer in {CORRECTION_MS} ms");
            Err(None)
        }
    };
    tracing::info!(target: "thinking", "{}: the turn said nothing; {}", origin.device,
        if said.is_ok() { "the face said what happened" } else { "the failure's words are said" });
    empty(parts, origin, phrase, &calls, said.as_deref().ok());
    said
}

/// `answer.empty` in the course: the phrase, the receipts, and the sentence said, or none.
fn empty(parts: &Parts, origin: &Origin, phrase: &str, calls: &[Called], said: Option<&str>) {
    use crate::course::{self, kinds, Event, How};
    let Some(db) = parts.talk.works().db() else { return };
    let device = origin.device.as_str();
    let course = db.course().now_of(device).unwrap_or_else(|| course::NONE.into());
    let data = json!({
        "receipts": receipt_values(calls),
        "device": device,
        "said": said,
        "failed": said.is_none(),
    });
    let event = Event::new(course, kinds::ANSWER_EMPTY, course::DUOWAVE, How::Seen)
        .text(phrase.chars().take(300).collect::<String>())
        .data(data);
    db.course().write(event);
}

/// The receipts as the course keeps them: each call, ok, why not, its result cut.
fn receipt_values(calls: &[Called]) -> Vec<Value> {
    calls
        .iter()
        .map(|call| json!({ "call": call.name, "ok": call.failed.is_none(), "why": call.failed, "result": short(&call.result, 120) }))
        .collect()
}

/// The rounds' watcher of the face's turn: what each round was and its calls' receipts go on the line and here.
pub fn steer(receipts: &Arc<Receipts>, record: &Record) -> Steer {
    let (seen_line, seen_here) = (record.clone(), receipts.clone());
    let (ran_line, ran_here) = (record.clone(), receipts.clone());
    Steer {
        seen: Some(Arc::new(move |seen: &Seen| {
            seen_line.seen(seen);
            seen_here.seen(seen);
        })),
        ran: Some(Arc::new(move |called: &[Called]| {
            ran_line.ran(called);
            ran_here.ran(called);
        })),
        ..Steer::default()
    }
}

/// What a turn's check needs: the face's words and where they were said.
pub struct Answered<'a> {
    pub parts: &'a Parts,
    /// The conversation's key in the short history, and the face's context: the correction is the same face's.
    pub key: &'a TalkKey,
    pub context: &'a DialogContext,
    pub phrase: &'a str,
    pub answer: &'a str,
    /// The turn's request: what the answer promised to show and forgot stands on its line.
    pub request: &'a str,
    /// What the face was shown of the works, taken before its turn (`TalkLayer::shown`).
    pub shown: &'a str,
    /// The person's language.
    pub lang: &'a str,
    pub origin: &'a Origin,
    /// Live: a claim no call backs is taken back aloud; else only kept.
    pub live: bool,
    pub record: &'a Record,
    pub cancel: &'a CancellationToken,
}

/// What came of the check.
#[derive(Debug, Default)]
pub struct After {
    /// The sentence that takes the claim back.
    pub take_back: Option<String>,
    /// A piece the answer spoke of and nobody showed stands under it now.
    pub showed: bool,
}

/// The check of the face's answer, once its text is whole: its verdict on the line, `receipt.missing` when it fires,
/// and in live mode the sentence that takes the claim back.
pub async fn after(receipts: &Receipts, answered: Answered<'_>) -> After {
    let Answered { parts, key, context, phrase, answer, request, shown, lang, origin, live, record, cancel } = answered;
    if !receipts.wrote() || answer.trim().is_empty() {
        return After::default();
    }
    let calls = receipts.calls();
    let started = Instant::now();
    let things = parts.talk.about_now(&parts.talk.talk_of(origin));
    let things: Vec<String> = things.iter().map(|thing| thing.words()).collect();
    let question = prompt(phrase, answer, shown, &things, &calls);
    let asked = parts.dialog.sense(None, KEY, SYSTEM.to_string(), question, cancel.child_token());
    let verdict = match tokio::time::timeout(Duration::from_millis(CHECK_MS), asked).await {
        Ok(Ok(text)) => {
            let verdict = read(&text);
            if verdict.is_none() {
                tracing::debug!(target: "thinking", "the check of receipts got words that do not read: {}", short(&text, 200));
            }
            verdict
        }
        Ok(Err(error)) => {
            tracing::debug!(target: "thinking", "the check of receipts failed: {error:#}");
            None
        }
        Err(_) => {
            tracing::debug!(target: "thinking", "the check of receipts had no answer in {CHECK_MS} ms");
            None
        }
    };
    let ms = started.elapsed().as_millis() as u64;
    let hit = match &verdict {
        None => "failed",
        Some(verdict) if !verdict.claims => "none",
        Some(verdict) if verdict.backed => "backed",
        Some(_) => "fired",
    };
    let mut said = None;
    // What was given and not shown: shown by the hub when the answer says it is, a button for it when nobody can tell.
    let forgotten = forgotten(&calls).filter(|_| live);
    let chat = parts.talk.chat();
    let (mut shown_after, mut showed) = (false, false);
    match (&verdict, forgotten, &chat) {
        (Some(verdict), Some((piece, by_hub)), Some(chat)) if verdict.shows => {
            shown_after = true;
            if by_hub {
                showed = true;
                chat.note_forgotten(request, piece);
            } else {
                chat.note_unshown(request, piece);
            }
        }
        (None, Some((piece, _)), Some(chat)) => chat.note_unshown(request, piece),
        _ => {}
    }
    if let Some(verdict) = verdict.as_ref().filter(|verdict| verdict.fires()) {
        tracing::info!(target: "thinking", "{}: the answer claims «{}» with no receipt ({})", origin.device,
            verdict.what, if live { "live" } else { "shadow" });
        // What it says is shown is shown now: nothing to take back.
        if live && !shown_after && !cancel.is_cancelled() {
            let note = note(verdict, answer, &calls, lang);
            let again = parts.dialog.once_more(key, context, &note, cancel.child_token());
            said = match tokio::time::timeout(Duration::from_millis(CORRECTION_MS), again).await {
                Ok(Ok(words)) if !words.is_empty() => Some(words),
                Ok(Ok(_)) => None,
                Ok(Err(error)) => {
                    tracing::debug!(target: "thinking", "the correction was not asked: {error:#}");
                    None
                }
                Err(_) => {
                    tracing::debug!(target: "thinking", "the correction had no answer in {CORRECTION_MS} ms");
                    None
                }
            };
        }
        missing(parts, origin, answer, verdict, &calls, ms, live, said.as_deref());
    }
    record.with(|line| {
        line.shadow.push(Shadow {
            part: PART.into(),
            variant: if live { "live" } else { "shadow" }.into(),
            tools: calls.iter().map(|call| format!("{}:{}", call.name, call.failed.unwrap_or("ok"))).collect(),
            hit: hit.into(),
            decisions: said.iter().map(|_| "said".to_string()).collect(),
            ms,
            ..Shadow::default()
        })
    });
    After { take_back: said, showed }
}

/// `receipt.missing` in the course: the claim, the receipts, the check's time, live or shadow, and what was said.
#[allow(clippy::too_many_arguments)]
fn missing(
    parts: &Parts,
    origin: &Origin,
    answer: &str,
    verdict: &Verdict,
    calls: &[Called],
    ms: u64,
    live: bool,
    said: Option<&str>,
) {
    use crate::course::{self, kinds, Event, How};
    let Some(db) = parts.talk.works().db() else { return };
    let device = origin.device.as_str();
    let course = db.course().now_of(device).unwrap_or_else(|| course::NONE.into());
    let data = json!({
        "claim": verdict.what,
        "receipts": receipt_values(calls),
        "ms": ms,
        "mode": if live { "live" } else { "shadow" },
        "device": device,
        "said": said,
    });
    let event = Event::new(course, kinds::RECEIPT_MISSING, course::DUOWAVE, How::Guessed)
        .text(answer.chars().take(300).collect::<String>())
        .data(data);
    db.course().write(event);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    fn called(name: &str, failed: Option<&'static str>, result: &str) -> Called {
        let mut input = Map::new();
        input.insert("time".into(), json!("07:00"));
        Called { name: name.into(), input, failed, result: result.into(), ..Called::default() }
    }

    #[test]
    fn a_verdict_reads_from_the_first_object_with_claims_and_needs_backed_when_it_claims() {
        let fired = read("```json\n{\"claims\": true, \"what\": \"a task started\", \"backed\": false}\n```").unwrap();
        assert_eq!(fired, Verdict { claims: true, what: "a task started".into(), backed: false, shows: false });
        assert!(fired.fires());
        let none = read("{\"claims\": false}").unwrap();
        assert!(!none.claims && !none.fires());
        let backed = read("Sure: {\"claims\": true, \"what\": \"timer set\", \"backed\": true}").unwrap();
        assert!(backed.claims && !backed.fires());
        // An echo of the question: its receipts' arguments are objects with no `claims`.
        assert_eq!(read("Вы сказали: - set_alarm {\"time\":\"07:00\"}: err (refused)"), None);
        assert_eq!(read("{\"claims\": true, \"what\": \"x\"}"), None, "a claim with no word on its backing");
        assert_eq!(read("no json at all"), None);
        assert_eq!(read("{\"claims\": \"yes\"}"), None);
    }

    #[test]
    fn what_a_calls_own_window_shows_is_not_forgotten() {
        let piece = Piece {
            id: "g-0123456789ab".into(),
            name: "scene.png".into(),
            size: 1,
            wide: None,
            high: None,
            owner: "p1".into(),
            thread: None,
            from: None,
            at: 0,
            until: 1,
        };
        let gave = |windowed: bool| Called { given: vec![piece.clone()], windowed, ..called("render", None, "ok") };
        assert_eq!(forgotten(&[gave(false)]), Some((&piece, true)));
        assert_eq!(forgotten(&[gave(true)]), None);
        // Another call's thing has no window of its own.
        assert_eq!(forgotten(&[gave(true), gave(false)]), Some((&piece, true)));
        assert_eq!(forgotten(&[gave(false), called(given::SHOW, None, "shown")]), None);
    }

    #[test]
    fn the_question_shows_the_answer_and_each_call_with_ok_or_err() {
        let calls = [
            called("set_alarm", Some("refused"), "Not done: this device cannot do this."),
            called("get_weather", None, "+5, облачно"),
        ];
        let asked = prompt("поставь будильник на семь утра", "Будильник на семь утра заведён.", "", &[], &calls);
        assert!(asked.contains("The answer:\nБудильник на семь утра заведён."), "{asked}");
        assert!(asked.contains("The works shown before this turn, as their records had them:\n- none\n"), "{asked}");
        assert!(
            asked.contains("- set_alarm {\"time\":\"07:00\"}: err (refused), Not done: this device cannot do this."),
            "{asked}"
        );
        assert!(asked.contains("- get_weather {\"time\":\"07:00\"}: ok, +5, облачно"), "{asked}");
        // Fix 4: the line the answer said of an act is on its receipt.
        let timer = Called { told: Some("Таймер на 10 минут.".into()), ..called("set_timer", None, "t1") };
        assert!(lines(&[timer]).ends_with(": ok, t1; said: «Таймер на 10 минут.»"));
        assert!(prompt("привет", "Привет!", "", &[], &[]).ends_with("- none: no tool was called in this turn"));
        // The hand check of 11.12, finding 10: the works the face was shown, with their state and result, are in the
        // question, so a retelling is told from a claim and a claim against a state is seen.
        let shown = "- [р353] «Рецепты»: done; result: «Три рецепта: готово.»\n- [р358] «Фильмы»: stopped";
        let asked = prompt("как там рецепты?", "Рецепты уже в карточке.", shown, &[], &[]);
        assert!(asked.contains(&format!("as their records had them:\n{shown}\n\nBefore the assistant")), "{asked}");
        assert!(
            SYSTEM.contains("Telling a shown work's state or result as its record has it is something done earlier")
        );
        assert!(SYSTEM.contains("goes against a shown work's state"));
        assert!(SYSTEM.starts_with("You are «Чутьё»") && SYSTEM.contains("\"claims\""));
        assert!(!SYSTEM.contains("\"pick\": \"self\""), "not «Чутьё»'s question «сам или агенту»");
        let verdict = Verdict { claims: true, what: "an alarm set".into(), backed: false, shows: false };
        let note = note(&verdict, "Будильник заведён.", &calls, "ru");
        assert!(
            note.contains("your answer «Будильник заведён.» says an alarm set") && note.contains("in Russian"),
            "{note}"
        );
        assert!(note.contains("- set_alarm {\"time\":\"07:00\"}: err (refused)"), "{note}");
    }

    /// The hand check of 25.12: «Вижу, что отметку вы отправили» was taken back, though the mark lay before the
    /// assistant, and so was «страница IMDb открылась пустой», though the page was read and was empty.
    #[test]
    fn what_lies_before_the_assistant_and_an_empty_page_are_no_claims_made_up() {
        let things = ["the picture «скрин.png» (results:r-1)".to_string()];
        let asked = prompt("что тут написано?", "Отметку вижу, а текст не разобрать.", "", &things, &[]);
        let given = "Before the assistant, given with the person's words:\n- the picture «скрин.png» (results:r-1)\n";
        assert!(asked.contains(given), "{asked}");
        assert!(SYSTEM.contains("that such a thing came, claims nothing either"));
        assert!(SYSTEM.contains("a page that came empty, by a call with ok that looked there"));
    }

    /// The re-check of 11.12, N47: the face's card was refused (no buttons here) and the face told the person the
    /// panel cannot take a press. A failure tried in this turn is a claim, backed only with the cause the call's words
    /// give; the note asks for what is true by the receipts, not «it was not done» alone.
    #[test]
    fn a_failure_with_a_cause_of_its_own_is_a_claim_the_receipts_must_back() {
        assert!(SYSTEM.contains("Or that something tried in this turn failed, was refused or did not show, and why"));
        assert!(SYSTEM.contains("and only with the cause that call's words give: a cause made up is not backed"));
        assert!(SYSTEM.contains("a plain «this cannot be done here»"), "what the device cannot do is no claim");
        let calls = [called("show_card", Some("refused"), "The card was not shown: no «buttons» here. It cannot ask.")];
        let answer = "Карточка с выбором здесь не открылась — пульт не даёт мне обработать нажатие.";
        let asked = prompt("спроси меня выбором", answer, "", &[], &calls);
        assert!(
            asked.contains(": err (refused), The card was not shown: no «buttons» here. It cannot ask."),
            "{asked}"
        );
        let verdict =
            Verdict { claims: true, what: "the panel cannot take a press".into(), backed: false, shows: false };
        let note = note(&verdict, answer, &calls, "ru");
        assert!(note.contains("says the panel cannot take a press, but no call of this turn backs it"), "{note}");
        assert!(note.contains("what did not work and why, as the call's words give it"), "{note}");
    }

    #[test]
    fn the_receipts_keep_the_calls_and_whether_the_model_wrote() {
        let receipts = Receipts::default();
        receipts.seen(&Seen { wrote: false, ..Seen::default() });
        receipts.ran(&[called("work_start", None, "Делаю: …")]);
        assert!(!receipts.wrote(), "a tool's ready phrase is no words of the model's");
        receipts.seen(&Seen { wrote: true, ..Seen::default() });
        assert!(receipts.wrote());
        assert_eq!(receipts.calls().len(), 1);
    }
}
