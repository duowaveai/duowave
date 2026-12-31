//! «Чутьё»'s `act` before the face (docs/plans/continuous-talk-b9.md, step 2; Б4 of docs/plans/continuous-talk-b.md
//! before it). A phrase said by voice on the computer or a phone, or typed in a chat, while the device's works go, are
//! held or wait, reaches here once no boundary took it: the screen's session keeps its phrases (its part), a named
//! agent its own, the screen's call words theirs. The words answer what they are sure of against the device's moment
//! — nothing said, a stop, a cancel, a resume, a status of the one work it can be —, and «записи работ» do it with no
//! model (`TalkLayer::apply`): the executor's hold and its line, the work's «Сейчас: …». The small model answers in
//! shadow beside them, or decides once its check passed. Anything else goes to the face, as before; its work tools
//! write what it did into the same row of the journal (`acted`, Б5), so the small model is measured against what was
//! done.
//!
//! Voice and typed messages go one way (Б9): a typed «стоп» while a work goes is the same act as a said one. Typed
//! words are no sound, so nothing typed is let go as one.
//!
//! A stop said over the device's own voice stops the voice only (audio stage 3, К7): the moment knows the phrase was
//! said over it, and makes no act on a work of it. A phrase in a window that answers a question is that question's.
//!
//! A second look (Б9, «Along the way»): in a talk, a stop or a correction said to a work waits `SECOND_LOOK_MS` before
//! it acts. The ear listens while the turn thinks; words said meanwhile stop this turn, and its phrase goes on with
//! them («стоп… нет, не эту, а письмо» is one phrase), read afresh. Typed words and phrases outside a talk act at once.

use crate::dialog::TalkKey;
use crate::door::{Expects, Kind as Place, Outcome};
use crate::sense::{act, Act, By, Choice, Kind};
use crate::talk::acts::ActBy;
use crate::talk::origin::{Origin, Via};

use super::fast::Ctx;
use super::out::{ask_and_end, Ended, Out};

/// How long the cascade may take: the words answer at once; a small model that decides waits this long at most (one
/// in shadow waits for nobody).
const DEADLINE_MS: u64 = 2_000;

/// How long a stop or a correction said in a talk waits for more words before it acts on its work.
pub const SECOND_LOOK_MS: u64 = 800;

/// The work an act goes to: the model's pick, unless the focus means another — the work talked about here just now
/// that the act fits — and the phrase does not name the model's (layer 2 of docs/plans/continuous-talk-b9-fixes.md: a
/// model's pick against the focus does not win; the owner's checks 84 and 85 of 20.12, where an old held work of the
/// same title was picked).
fn focused(parts: &crate::talk::Parts, device: &str, origin: &Origin, text: &str, what: Act, picked: String) -> String {
    let crate::sense::Pick::Near(near) = parts.talk.meant(origin, Some(what)) else { return picked };
    if near.id == picked {
        return picked;
    }
    let named = parts.talk.works.get(&picked).is_some_and(|work| {
        let wanted = crate::talk::work_tools::stems(text);
        !wanted.is_empty() && crate::talk::work_tools::alike(&crate::talk::work_tools::stems(&work.title), &wanted)
    });
    if named {
        return picked;
    }
    tracing::info!(target: "thinking", "«{text}» on {device}: the model picked work {picked}, the focus means {}", near.id);
    near.id
}

/// The phrase as «Чутьё»'s `act` reads it: the question with the device's moment, and whether it was typed and said
/// by voice where a voice talk of ours is. None — `act` does not read it: said elsewhere, an answer to a question of
/// ours, or no work of the device's moment.
struct Asked {
    question: crate::sense::Question,
    moment: crate::sense::Moment,
    spoken: bool,
}

/// `cut`: whether the phrase cut the answer before it, when the caller knows it before the phrase is marked (a reading
/// planned at the door); None — as the phrase's mark says.
fn asked_of(
    parts: &crate::talk::Parts,
    phrase: &crate::door::Phrase,
    turn: &crate::talk::Turn,
    cut: Option<bool>,
) -> Option<Asked> {
    let typed = turn.origin.via == Via::Text;
    let spoken = turn.origin.via == Via::Voice && matches!(phrase.place.kind, Place::Computer | Place::Phone);
    if !(typed || spoken) || phrase.context.answer_to.is_some() {
        return None;
    }
    let device = turn.origin.device.as_str();
    // Said over our voice, a stop quiets it. Over a turn stopped before its first word (the ear's join, Б1) no voice
    // was cut: «стоп… стоп» is a stop of the work.
    let cut = cut.unwrap_or_else(|| parts.talk.asked.mark_of(device, &turn.text).cut);
    let over = phrase.context.over.is_some() && cut;
    let moment = parts.talk.moment(&turn.origin, over, false);
    if moment.works.is_empty() {
        return None;
    }
    let pack = crate::talk::pack::of(parts.talk.lang(device));
    let lang = phrase.lang.clone().unwrap_or_else(|| pack.language.to_string());
    let mut question = act::question(&turn.text, Some(&lang), &moment, typed);
    question.device = Some(device.to_string());
    question.about = Some(phrase.turn.clone());
    question.deadline_ms = Some(DEADLINE_MS);
    Some(Asked { question, moment, spoken })
}

/// The question `act` will be asked of a phrase in its turn, made at the door for a reading (stage Б2 of
/// docs/plans/sense-decision-models.md), with whether the phrase cut the answer before it. The turn asks this very
/// one while the device's moment is the same for an act (`at_door`); a moment that changed meanwhile is asked alone.
pub fn planned(
    parts: &crate::talk::Parts,
    phrase: &crate::door::Phrase,
    turn: &crate::talk::Turn,
    cut: bool,
) -> Option<crate::sense::Question> {
    asked_of(parts, phrase, turn, Some(cut)).map(|asked| asked.question)
}

/// A moment without what moves while nothing happens to the works: how long ago each was talked about, counted in
/// seconds, and the line of what it does now.
fn steady(moment: &crate::sense::Moment) -> crate::sense::Moment {
    let mut steady = moment.clone();
    for work in &mut steady.works {
        work.ago = None;
        work.line = None;
    }
    steady
}

/// The question of `act` the turn asks: the one planned at the door for this phrase, as it stands there, while the
/// device's moment is the same for an act — the same works with the same labels in the same states, the same voice
/// and question open — and the same acts can be done; else the turn's own. Asked as it was planned, its answer comes
/// with the reading's (talk/reading.rs); it is read against the moment as it is now, which has the same works.
fn at_door(
    readings: &crate::talk::reading::Readings,
    lane: &str,
    own: crate::sense::Question,
    moment: &crate::sense::Moment,
) -> crate::sense::Question {
    let planned = readings.planned(lane, Kind::Act, &own.text).filter(|planned| {
        planned.lang == own.lang
            && planned.options == own.options
            && act::typed(planned) == act::typed(&own)
            && steady(&act::moment_of(planned)) == steady(moment)
    });
    match planned {
        Some(planned) => crate::sense::Question { about: own.about, deadline_ms: own.deadline_ms, ..planned },
        None => own,
    }
}

/// The reflexes first (М1 of docs/plans/continuous-talk-b9-fixes.md): what «Чутьё»'s words alone read in the phrase,
/// before anyone else is asked. An act on a work, «какую?» of several, or a phrase let go (a sound, a nod, our voice
/// stopped) is decided here and by nobody else: «сам или агенту» is not asked of it (the recheck of 21.12, fix 14:
/// «Продолжай.» resumed a held work by the words while «Чутьё»'s `agent` began a new work with it), and a stop is
/// read before the router (fix 15). None — the words do not decide it, and the cascade, the router and the face go on.
/// `cut`: as for `planned`.
pub fn reflex(
    parts: &crate::talk::Parts,
    phrase: &crate::door::Phrase,
    turn: &crate::talk::Turn,
    cut: Option<bool>,
) -> Option<Choice> {
    let asked = asked_of(parts, phrase, turn, cut)?;
    let answer = parts.talk.sense().ask(&asked.question);
    match act::read(&answer, &asked.moment) {
        choice @ (Choice::Which(..) | Choice::Do(Act::Empty | Act::Nod | Act::Quiet | Act::NotUs, _)) => Some(choice),
        Choice::Do(what, Some(id)) if what.on_work() => Some(Choice::Do(what, Some(id))),
        _ => None,
    }
}

/// A yes to the face's open offer (М1, fix 3 of the recheck of 21.12): the offer is a pending act, and the yes runs it
/// here, in code — no face, no router. The exchange goes into the history as any answer's. None — no offer open on the
/// device, or the phrase is no bare yes.
pub async fn offer(ctx: &Ctx<'_>, out: &Out, record: &super::line::Record, key: &TalkKey) -> Option<Ended> {
    let (parts, turn) = (ctx.parts, ctx.turn);
    let device = turn.origin.device.as_str();
    if !parts.talk.asked.mark_of(device, &turn.text).yes {
        return None;
    }
    let origin = turn.origin.clone().of(ctx.principal);
    let done = parts.talk.run_offer(&origin, &turn.text).await?;
    let (line, work) = match done {
        Ok((said, work)) => (said, Some(work)),
        Err(refusal) => (refusal.for_person(crate::talk::pack::of(parts.talk.lang(device))), None),
    };
    let trip = crate::talk::journal(parts, turn, &origin, "works", "offer");
    out.begun(&trip.id(), "home");
    crate::talk::spoken(parts, &trip, turn.voice, &line);
    let done = work.as_ref().map(|work| format!("the offer was taken: work {work}"));
    parts.dialog.remember(key, &turn.text, &line, crate::dialog::AnsweredBy::Skill, done.as_deref());
    record.with(|line| line.fast = Some("offer".into()));
    if let Some(work) = &work {
        out.send(super::out::work_of(parts, work));
    }
    out.say(&line);
    out.end_said(Outcome::Answered, None, line.clone(), None);
    Some(Ended { outcome: Outcome::Answered, said: line, work, error: None })
}

/// The turn of a phrase `act` answered with no face: nothing said, an act on a work, «какую?» of several. None — the
/// phrase goes on to the fast steps and the face (it was passed: the face's tools write what they do with it).
pub async fn turn(
    ctx: &Ctx<'_>,
    out: &Out,
    record: &super::line::Record,
    stopped: &tokio_util::sync::CancellationToken,
) -> Option<Ended> {
    let (parts, phrase, turn) = (ctx.parts, ctx.phrase, ctx.turn);
    let Asked { question, moment, spoken } = asked_of(parts, phrase, turn, None)?;
    let (device, lane) = (turn.origin.device.as_str(), turn.origin.lane());
    let question = at_door(parts.talk.readings(), lane, question, &moment);
    let sense = parts.talk.sense();
    let answer = sense.ask_async(&question).await;
    record.with(|line| line.sense.push(super::sense::sensed(Kind::Act, &answer)));
    let acted = |what: &str| {
        if let Some(journal) = sense.journal() {
            journal.acted(Kind::Act, &phrase.turn, what);
        }
    };
    let by = if answer.by == By::Words { ActBy::Words } else { ActBy::Small };
    match act::read(&answer, &moment) {
        // A sound, a hesitation, a listener's nod, our voice stopped, words to someone else: let go — nothing goes into
        // a work and nothing is said.
        Choice::Do(what @ (Act::Empty | Act::Nod | Act::Quiet | Act::NotUs), _) => {
            tracing::info!(target: "thinking", "«{}» on {device} is {}: let go", turn.text, what.as_str());
            acted(what.as_str());
            record.with(|line| line.fast = Some("act".into()));
            out.end_said(Outcome::Dropped, None, String::new(), None);
            Some(Ended { outcome: Outcome::Dropped, said: String::new(), work: None, error: None })
        }
        Choice::Do(what, Some(id)) if what.on_work() => {
            let id = focused(parts, device, &turn.origin, &turn.text, what, id);
            let Some(work) = parts.talk.works.get(&id) else {
                parts.talk.aim_passed(lane, &phrase.turn);
                return None;
            };
            // One phrase, one act: «Чутьё»'s `agent` handed it over already — the face says its line.
            if !parts.talk.claim(lane, &phrase.turn, "act") {
                parts.talk.aim_passed(lane, &phrase.turn);
                return None;
            }
            let origin = turn.origin.clone().of(ctx.principal);
            // Every turn is a request of the journal (step 5 of docs/plans/continuous-talk-b9.md): the person's words
            // and the line said stand in the chat, and the words that went into the work carry the request, so their
            // line is marked by what became of them.
            let trip = crate::talk::journal(parts, turn, &origin, "works", what.as_str());
            out.begun(&trip.id(), "home");
            // The second look: more words said meanwhile stop this turn, and the ear sends this phrase again with them
            // (Б1); its request ends as stopped, as the ear ends its own.
            let looks =
                spoken && matches!(what, Act::Pause | Act::Cancel | Act::Correct) && parts.talk.talks_on(device);
            if looks {
                out.wait(crate::door::WaitWhy::Look, Some(SECOND_LOOK_MS), None);
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_millis(SECOND_LOOK_MS)) => {}
                    _ = stopped.cancelled() => {
                        let text = &turn.text;
                        tracing::info!(target: "thinking", "«{text}» on {device}: more words came, read with them");
                        trip.finish_unclaimed(crate::core::requests::RequestStatus::Cancelled, None);
                        return Some(Ended { outcome: Outcome::Other, said: String::new(), work: None, error: None });
                    }
                }
            }
            // As it stands after the look.
            let work = parts.talk.works.get(&id).unwrap_or(work);
            let label = parts.talk.label_of(device, &work);
            let asked_before = parts.talk.asked.open(device).is_some();
            parts.talk.aim_by_words(lane, &phrase.turn);
            let since = crate::utils::time::now_ms();
            let line = match parts.talk.apply(&origin, what, &work, &turn.text, by).await {
                Ok(line) => line,
                Err(refusal) => refusal.for_person(crate::talk::pack::of(parts.talk.lang_of_work(&work))),
            };
            parts.talk.notes_said_in(device, since, &trip.id());
            crate::talk::spoken(parts, &trip, turn.voice, &line);
            tracing::info!(target: "thinking", "«{}» on {device}: {} of work {} by {}", turn.text, what.as_str(), work.id, by.as_str());
            acted(&format!("{}:{label}", what.as_str()));
            record.with(|line| line.fast = Some("act".into()));
            out.send(super::out::work_of(parts, &work.id));
            out.say(&line);
            // A status that asked the work's question aloud opens the window for its answer.
            let asks = !asked_before && parts.talk.asked.open(device).is_some();
            let why = asks.then_some(crate::talk::origin::Why::Ready);
            let outcome = ask_and_end(out, why, Expects::Free, line.clone());
            Some(Ended { outcome, said: line, work: Some(work.id.clone()), error: None })
        }
        // Several works the act fits and none named: «какую?» is asked here, by the code, of three at most, the one
        // talked about last first — never a model's own pick, never passed on for another reader to choose (М1, fix 15
        // of the recheck of 21.12). The answer does the act to the work chosen.
        Choice::Which(what, ids) => {
            if !parts.talk.claim(lane, &phrase.turn, "act") {
                parts.talk.aim_passed(lane, &phrase.turn);
                return None;
            }
            // The row of the act journal is this phrase's, asked (`aim_asked`), never the face's `home`.
            parts.talk.aim_by_words(lane, &phrase.turn);
            let Some(line) = parts.talk.ask_which(&turn.origin, &ids, what, &turn.text) else {
                parts.talk.aim_passed(lane, &phrase.turn);
                return None;
            };
            let origin = turn.origin.clone().of(ctx.principal);
            let trip = crate::talk::journal(parts, turn, &origin, "works", "which");
            out.begun(&trip.id(), "home");
            crate::talk::spoken(parts, &trip, turn.voice, &line);
            tracing::info!(target: "thinking", "«{}» on {device}: {} of which work? asked of {ids:?}", turn.text, what.as_str());
            acted(&format!("which:{}", what.as_str()));
            parts.talk.picked(&origin, &turn.text, crate::talk::address::Pick::nowhere("sense", "which"));
            record.with(|line| line.fast = Some("act".into()));
            out.say(&line);
            let outcome = ask_and_end(out, Some(crate::talk::origin::Why::Question), Expects::Free, line.clone());
            Some(Ended { outcome, said: line, work: None, error: None })
        }
        // A new task, the face's own, nothing sure: the face reads it.
        choice => {
            // What a reading at the door was sure of stands in the face's picture (stage Б5 of
            // docs/plans/sense-decision-models.md): no act on the works, or a new task apart from them.
            let read =
                answer.model.as_deref().is_some_and(|model| model.ends_with(crate::dialog::sense_models::READING));
            if let (Choice::Do(what @ (Act::Home | Act::New), None), true) = (&choice, read) {
                let told = crate::talk::reading::Told {
                    text: turn.text.trim().to_string(),
                    act: what.as_str().to_string(),
                    p: answer.sureness().unwrap_or(0.0),
                    works: moment.works.iter().map(|work| work.id.clone()).collect(),
                };
                parts.talk.readings().tell(lane, told);
            }
            parts.talk.aim_passed(lane, &phrase.turn);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde::Deserialize;
    use serde_json::{json, Value};

    use crate::sense::{Kind, Moment, Now, Question, Step, WordsStep, WorkNow};

    /// The live phrases (docs/plans/continuous-talk-b.md, Б8; docs/plans/continuous-talk-b9.md, step 3): uneven speech
    /// per case — each act of a phrase about works (pause, cancel, resume, quiet, status, correct, add, new, home,
    /// empty, nod) and «Разговор» on and off —, each with its moment (the works going or held, whether our voice
    /// sounds) and its right answer. Russian and English written here (`checked`), the other languages drafted. Only
    /// the tests read them.
    const LIVE_PHRASES: &str = include_str!("../dialog/live_phrases.json");

    /// The cases, in the order of the tables.
    const CASES: [&str; 13] = [
        "pause", "cancel", "resume", "quiet", "status", "correct", "add", "new", "home", "empty", "nod", "talk_on",
        "talk_off",
    ];

    #[derive(Deserialize)]
    struct Live {
        status: String,
        works: BTreeMap<String, Value>,
        cases: BTreeMap<String, Vec<Phrase>>,
    }

    #[derive(Deserialize)]
    struct Phrase {
        text: String,
        works: String,
        /// Said over our voice.
        #[serde(default)]
        speaking: bool,
        pick: String,
        #[serde(default)]
        to: Option<String>,
    }

    impl Phrase {
        /// The right answer as the journal writes it: `pause:р3`, `home`, `talk_on`.
        fn right(&self) -> String {
            match &self.to {
                Some(to) => format!("{}:{to}", self.pick),
                None => self.pick.clone(),
            }
        }

        /// The words are for it: a reflex of one work (a stop, a cancel, a resume, a status), our voice stopped, a
        /// sound, a nod, «Разговор» begun. The rest is the face's or the small model's.
        fn the_words(&self, works: &Value) -> bool {
            let one = works.as_array().is_some_and(|works| works.len() == 1);
            match self.pick.as_str() {
                "pause" | "cancel" | "resume" | "status" => one,
                "quiet" | "empty" | "nod" | "talk_on" => true,
                _ => false,
            }
        }
    }

    /// What the words did with one case's phrases.
    #[derive(Default)]
    struct Tally {
        all: usize,
        taken: usize,
        wrong: Vec<String>,
        theirs: usize,
        theirs_taken: usize,
        /// The words' own phrases they did not take: where a language's lists may grow.
        missed: Vec<String>,
    }

    impl Tally {
        fn count(&mut self, phrase: &Phrase, works: &Value, lang: &str) {
            let (pick, talk) = by_words(lang, phrase, works);
            self.all += 1;
            let mine = phrase.the_words(works);
            self.theirs += usize::from(mine);
            if pick.is_some() || talk {
                self.taken += 1;
                self.theirs_taken += usize::from(mine);
            } else if mine {
                self.missed.push(phrase.text.clone());
            }
            if let Some(pick) = pick.as_deref().filter(|pick| !same(pick, &phrase.right())) {
                self.wrong.push(format!("«{}» with {} → {pick}", phrase.text, phrase.works));
            }
            if talk && phrase.pick != "talk_on" {
                self.wrong.push(format!("«{}» → talk_on", phrase.text));
            }
        }
    }

    /// The table of one language: per case, the phrases, what the words took, where they were wrong, what they left
    /// to the face or the small model.
    fn table(lang: &str, status: &str, tallies: &BTreeMap<String, Tally>) -> String {
        let mut out = format!("{lang} ({status}): case       all taken wrong  left  their own\n");
        for case in CASES {
            let Some(tally) = tallies.get(case) else { continue };
            out.push_str(&format!(
                "  {case:18} {:4} {:5} {:5} {:5}  {}/{}\n",
                tally.all,
                tally.taken,
                tally.wrong.len(),
                tally.all - tally.taken,
                tally.theirs_taken,
                tally.theirs
            ));
        }
        out
    }

    fn tallies(lang: &str, set: &Live) -> BTreeMap<String, Tally> {
        let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
        for (case, phrases) in &set.cases {
            let tally = tallies.entry(case.clone()).or_default();
            for phrase in phrases {
                let works = set.works.get(&phrase.works).unwrap_or_else(|| panic!("{lang}: {}", phrase.works));
                tally.count(phrase, works, lang);
            }
        }
        tallies
    }

    fn live() -> BTreeMap<String, Live> {
        serde_json::from_str(LIVE_PHRASES).expect("the live phrases read")
    }

    /// A pick is the right answer: a sound and a nod are the same — nothing happens (Б9).
    fn same(pick: &str, right: &str) -> bool {
        pick == right || matches!((pick, right), ("empty", "nod") | ("nod", "empty"))
    }

    /// `act`'s question of a phrase said by voice in its moment: the works going or held (`now`), each holds and takes
    /// words; our voice sounding when the phrase is said over it.
    fn question(lang: &str, phrase: &Phrase, works: &Value) -> Question {
        let works = works
            .as_array()
            .into_iter()
            .flatten()
            .map(|work| {
                let text = |key: &str| work[key].as_str().unwrap_or_default().to_string();
                WorkNow {
                    id: text("label"),
                    label: text("label"),
                    title: text("title"),
                    now: if work["now"] == "held" { Now::Held } else { Now::Going },
                    holds: true,
                    takes: true,
                    line: Some(text("line")),
                    step: None,
                    steps: Vec::new(),
                    near: false,
                    ago: None,
                }
            })
            .collect();
        let moment = Moment { works, speaking: phrase.speaking, ..Moment::default() };
        crate::sense::act::question(&phrase.text, Some(lang), &moment, false)
    }

    /// What the words do with a phrase: `act`'s pick with its work, and whether the talk's words begin «Разговор».
    fn by_words(lang: &str, phrase: &Phrase, works: &Value) -> (Option<String>, bool) {
        let text = phrase.text.as_str();
        let answer = WordsStep.ask(&question(lang, phrase, works)).unwrap_or_default();
        let to = answer.detail.as_ref().and_then(|detail| detail.get("to")).and_then(Value::as_str);
        let pick = answer.pick.map(|pick| match to {
            Some(to) => format!("{pick}:{to}"),
            None => pick,
        });
        let talk = crate::sense::words::of(lang).says_one_of(crate::talk::pack::of(lang).talk.begin, text);
        (pick, talk)
    }

    /// The act's question at the door and in the turn (stage Б2 of docs/plans/sense-decision-models.md): the turn asks
    /// the one planned at the door, as it stands there, while only the clock moved — how long ago a work was talked
    /// about, the line of what it does now —, so that its answer comes with the reading's; what the journal's row is
    /// about and how long the turn waits stay the turn's own. A work that ended or was held meanwhile, another phrase,
    /// other acts possible, a phrase typed in place of said: the turn asks its own question, alone.
    #[test]
    fn the_turn_asks_the_act_question_planned_at_the_door_while_the_moment_is_the_same() {
        use crate::dialog::sense_decisions::Asking;
        use crate::sense::act;
        use crate::talk::reading::{Planned, Readings};
        let work = |now: Now, ago: u64, line: &str| WorkNow {
            id: "w-1".into(),
            label: "р3".into(),
            title: "Отели в Лиссабоне".into(),
            now,
            holds: true,
            takes: true,
            line: Some(line.into()),
            step: None,
            steps: Vec::new(),
            near: true,
            ago: Some(ago),
        };
        let moment = |now: Now, ago: u64, line: &str| Moment { works: vec![work(now, ago, line)], ..Moment::default() };
        let asked = |text: &str, moment: &Moment, typed: bool, about: &str| {
            let mut question = act::question(text, Some("ru"), moment, typed);
            question.device = Some("computer".into());
            question.about = Some(about.into());
            question.deadline_ms = Some(super::DEADLINE_MS);
            question
        };
        let door = moment(Now::Going, 4, "Ищет отели");
        let planned = asked("добавь завтрак", &door, false, "door");
        let readings = Readings::default();
        let reading = readings.plan(Planned {
            turn: "t1".into(),
            lane: "computer".into(),
            text: "добавь завтрак".into(),
            questions: vec![planned.clone()],
            asking: Asking { state: Vec::new(), questions: Vec::new() },
        });

        // Two seconds later, with another line of what the work does: the door's question, word for word, with the
        // turn's own row and wait. The reading answers it.
        let later = moment(Now::Going, 6, "Сравнивает цены");
        let own = asked("добавь завтрак", &later, false, "turn");
        assert_ne!(own.state, planned.state, "the clock moved the turn's own question");
        let taken = super::at_door(&readings, "computer", own.clone(), &later);
        assert_eq!(taken.state, planned.state);
        assert_eq!((taken.about.as_deref(), taken.deadline_ms), (Some("turn"), Some(super::DEADLINE_MS)));
        assert!(reading.covers(&taken) && readings.of(&taken).is_some());
        assert!(readings.of(&own).is_none(), "its own question would have been asked alone");

        // The work was held meanwhile: other acts can be done, the turn's own question is asked.
        let held = moment(Now::Held, 6, "Ищет отели");
        let own = asked("добавь завтрак", &held, false, "turn");
        assert_eq!(super::at_door(&readings, "computer", own.clone(), &held), own);
        // Our voice began to sound meanwhile.
        let sounding = Moment { speaking: true, ..moment(Now::Going, 6, "Ищет отели") };
        let own = asked("добавь завтрак", &sounding, false, "turn");
        assert_eq!(super::at_door(&readings, "computer", own.clone(), &sounding), own);
        // Typed in place of said, another phrase, another lane: another device's, or one written beside it.
        let own = asked("добавь завтрак", &later, true, "turn");
        assert_eq!(super::at_door(&readings, "computer", own.clone(), &later), own);
        let own = asked("добавь ужин", &later, false, "turn");
        assert_eq!(super::at_door(&readings, "computer", own.clone(), &later), own);
        let own = asked("добавь завтрак", &later, false, "turn");
        assert_eq!(super::at_door(&readings, "kitchen", own.clone(), &later), own);
        assert_eq!(super::at_door(&readings, "t-2", own.clone(), &later), own);
        // The device's next phrase takes the reading's place.
        readings.drop_of("computer");
        assert_eq!(super::at_door(&readings, "computer", own.clone(), &later), own);
    }

    /// The bar of Б8 for every act (Б9, step 3): the words are never wrong — a phrase they take is taken as its right
    /// answer says; a miss is allowed (the face or a model reads it) —, and they take most of their own. Over the
    /// languages written by hand; the table shows per case what the words took.
    #[test]
    fn the_words_are_never_wrong_on_the_live_phrases() {
        let sets = live();
        for lang in ["ru", "en"] {
            let set = &sets[lang];
            assert_eq!(set.status, "checked", "{lang}");
            // The cases of Б8 have about a hundred phrases each, the acts of Б9 fewer.
            let enough = |case: &str| if matches!(case, "pause" | "add" | "new" | "home" | "empty") { 90 } else { 20 };
            assert!(CASES.iter().all(|case| set.cases.contains_key(*case)), "{lang}: a case missing");
            assert!(set.cases.iter().all(|(case, phrases)| phrases.len() >= enough(case)), "{lang}");
            let tallies = tallies(lang, set);
            eprint!("{}", table(lang, &set.status, &tallies));
            for (case, tally) in &tallies {
                assert!(tally.wrong.is_empty(), "{lang} {case}: {:?}", tally.wrong);
                // A list that lost its words shows here: most of what is the words' own, they take.
                assert!(
                    tally.theirs_taken * 10 >= tally.theirs * 6,
                    "{lang} {case}: the words took {} of {}",
                    tally.theirs_taken,
                    tally.theirs
                );
            }
        }
    }

    /// Every language's live phrases hold together: a case of the thirteen, works that are in its set, a target
    /// among them, and no phrase with two answers in the same moment (a drafting model wrote «salut» for «hi» and for
    /// «bye», 19.12).
    #[test]
    fn no_live_phrase_has_two_answers() {
        for (lang, set) in live() {
            assert!(set.cases.keys().all(|case| CASES.contains(&case.as_str())), "{lang}");
            let mut seen: BTreeMap<(String, String, bool), String> = BTreeMap::new();
            for (case, phrases) in &set.cases {
                for phrase in phrases {
                    let works = set.works.get(&phrase.works).and_then(Value::as_array);
                    let works = works.unwrap_or_else(|| panic!("{lang} {case}: no works «{}»", phrase.works));
                    if let Some(to) = &phrase.to {
                        assert!(works.iter().any(|work| work["label"] == **to), "{lang} {case}: {to} not acting");
                    }
                    let said: String = phrase
                        .text
                        .to_lowercase()
                        .chars()
                        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
                        .collect::<String>()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    // A sound and a nod are the same answer: nothing happens. A question mark is said too: «Fine?» is
                    // asked of us, «fine» is a nod.
                    let right = if phrase.pick == "nod" { "empty".to_string() } else { phrase.right() };
                    let asked = phrase.text.trim_end().ends_with(['?', '？', '؟']);
                    let said = if asked { format!("{said} ?") } else { said };
                    let moment = (said, phrase.works.clone(), phrase.speaking);
                    let before = seen.entry(moment).or_insert_with(|| right.clone());
                    assert_eq!(*before, right, "{lang} {case}: «{}» with {}", phrase.text, phrase.works);
                }
            }
        }
    }

    /// The drafted languages' live phrases through the words, by hand (no model): per language, what the words took
    /// and where they were wrong — a wrong word in a drafted pack, or a phrase the drafting model got wrong. A speaker
    /// going through a language's pack starts here.
    #[test]
    #[ignore = "a report on the drafted languages, by hand"]
    fn the_words_on_the_drafted_live_phrases() {
        use duowave_base::locale::packs::{global, Kind as Pack};
        // Only Russian and English are built in; the others come as packs: taken here from their files.
        let _ = (crate::sense::words::of("ru"), crate::talk::pack::of("ru"));
        let file = |kind: &str, lang: &str| {
            let path = format!("{}/../../gateway/locales/{kind}/{lang}.json", env!("CARGO_MANIFEST_DIR"));
            std::fs::read_to_string(path).unwrap_or_default()
        };
        for (lang, set) in live().iter().filter(|(_, set)| set.status == "draft") {
            for (kind, pack) in [("sense", Pack::Sense), ("talk", Pack::Talk)] {
                if let Err(refused) = global().offer(pack, lang, &file(kind, lang)) {
                    println!("{lang}: the {kind} pack not taken: {refused:?}");
                }
            }
            let tallies = tallies(lang, set);
            print!("{}", table(lang, &set.status, &tallies));
            for (case, tally) in &tallies {
                for line in &tally.wrong {
                    println!("  wrong, {case}: {line}");
                }
                for text in &tally.missed {
                    println!("  missed, {case}: «{text}»");
                }
            }
        }
    }

    /// A made-up work of the live set as the face's «Сейчас» shows it: going (or held), begun a few minutes ago.
    fn work_of(shown: &Value, lang: &str, now: u64) -> crate::talk::works::Work {
        use crate::talk::works::{Face, Tokens, Work, WorkState, APP, TASK};
        let text = |key: &str| shown[key].as_str().unwrap_or_default().to_string();
        let (kind, face) = match shown["kind"].as_str() {
            Some("task") => (TASK, None),
            Some("workshop") => (APP, Some(Face::Widget)),
            _ => (APP, Some(Face::Skill)),
        };
        Work {
            id: text("label").chars().filter(char::is_ascii_digit).collect(),
            kind: kind.into(),
            face,
            executor: if kind == TASK { "agent" } else { "workshop" }.into(),
            system: None,
            target: None,
            title: text("title"),
            state: if shown["now"] == "held" { WorkState::Paused } else { WorkState::Working },
            brief: text("title"),
            again: false,
            outside: false,
            watched: false,
            notes: Vec::new(),
            result: None,
            question: None,
            card: None,
            origin: crate::talk::Origin::computer(crate::talk::Activator::Button),
            said_at: None,
            tokens: Tokens::default(),
            started_at: now - 4 * 60_000,
            updated_at: now - 10_000,
            ended_at: None,
            course: None,
            from_work: None,
            task: String::new(),
            said: None,
            language: lang.into(),
            due_at: None,
            asked: Default::default(),
            made: Vec::new(),
            lines: Vec::new(),
            plan: None,
            rules: None,
            paused_from: (shown["now"] == "held").then(|| WorkState::Working.as_str().to_string()),
        }
    }

    /// The face as it reads a phrase while works act: the built-in character, «Сейчас» with the works, the works
    /// console's tools and `talk_mode` as they are; the home's other tools (timers, apps, music, answers) stand in one,
    /// `home_other`. An approximation: the real face has the memory, the recent talk and every tool.
    fn face_request(lang: &str, works: &[Value], model: &str) -> Value {
        use crate::talk::work_tools::{add_tool, do_tool, open_tool, start_tool, talk_tool};
        let now = 1_800_000_000_000;
        let works: Vec<_> = works.iter().map(|shown| work_of(shown, lang, now)).collect();
        let doing = |_: &crate::talk::works::Work| Some(crate::talk::executor::Doing::Thinking);
        let sources = crate::talk::now::Sources {
            works: &works,
            doing: &doing,
            desk: &[],
            written: &[],
            about: &|_| None,
            projects: &[],
            seen: &[],
            now,
        };
        let block = crate::talk::now::block(crate::talk::pack::of(lang), &sources);
        let system = format!("{}\n\n{block}", crate::dialog::system_prompt::default_system_prompt());
        let other = json!({
            "type": "function",
            "function": {
                "name": "home_other",
                "description": "Anything of the home that is not a work: a timer, a reminder, music, the lights, an \
                                app on the desk, a fact to look up.",
                "parameters": { "type": "object", "properties": { "what": { "type": "string" } }, "required": ["what"] }
            }
        });
        let tools: Vec<Value> = [start_tool(), add_tool(), do_tool(), open_tool(), talk_tool()]
            .into_iter()
            .map(|tool| {
                json!({ "type": "function", "function": {
                    "name": tool.name, "description": tool.description, "parameters": tool.parameters
                } })
            })
            .chain(std::iter::once(other))
            .collect();
        json!({
            "model": model,
            "temperature": 0,
            "messages": [{ "role": "system", "content": system }],
            "tools": tools,
        })
    }

    /// What the face did, as the journal writes `acted`: its first works tool with the work it named, `talk_on` /
    /// `talk_off`, else `home`.
    fn face_did(reply: &Value, works: &[Value]) -> Option<String> {
        let message = &reply["choices"][0]["message"];
        if message.is_null() {
            return None;
        }
        let label_of = |thing: Option<&str>| -> String {
            let thing = thing.unwrap_or_default().trim().trim_matches(['[', ']', '«', '»']).to_lowercase();
            let label = |work: &Value| work["label"].as_str().unwrap_or_default().to_lowercase();
            let title = |work: &Value| work["title"].as_str().unwrap_or_default().to_lowercase();
            works
                .iter()
                .find(|work| {
                    !thing.is_empty()
                        && (thing == label(work)
                            || label(work).ends_with(&thing) && thing.chars().all(|c| c.is_ascii_digit())
                            || title(work).contains(&thing)
                            || thing.contains(&title(work)))
                })
                .or_else(|| (thing.is_empty() && works.len() == 1).then(|| &works[0]))
                .map(|work| work["label"].as_str().unwrap_or_default().to_string())
                .unwrap_or_else(|| "?".into())
        };
        let Some(call) = message["tool_calls"].as_array().and_then(|calls| calls.first()) else {
            return Some("home".into());
        };
        let name = call["function"]["name"].as_str().unwrap_or_default();
        let input: Value =
            serde_json::from_str(call["function"]["arguments"].as_str().unwrap_or("{}")).unwrap_or_default();
        let field = |key: &str| input.get(key).and_then(Value::as_str);
        Some(match name {
            "work_start" => "new".into(),
            "work_add" => format!("add:{}", label_of(field("work"))),
            "work_open" => format!("status:{}", label_of(field("work"))),
            "project_make" => format!("project:{}", label_of(field("work"))),
            "work_do" => match field("action").unwrap_or_default() {
                "stop" | "pause" => format!("pause:{}", label_of(field("thing"))),
                "status" | "details" => format!("status:{}", label_of(field("thing"))),
                action => format!("{action}:{}", label_of(field("thing"))),
            },
            "talk_mode" if input["on"].as_bool() == Some(true) => "talk_on".into(),
            "talk_mode" => "talk_off".into(),
            _ => "home".into(),
        })
    }

    /// The live phrases through models, by hand (Б8): the small model with `act`'s instructions, and with
    /// `LIVE_FACE=1` the face (`face_request`). `LIVE_BASE_URL` (an OpenAI-compatible address), `LIVE_MODEL`,
    /// `LIVE_API_KEY` from the environment, never in the repo; `LIVE_FACE_MODEL` (the face's, `LIVE_MODEL` by default),
    /// `LIVE_LANGS` (ru,en by default), `LIVE_CASES` (all by default), `LIVE_LIMIT` (phrases per case). Prints per
    /// case: the words' taken and wrong; the small model's right, wrong, given to the face (`home`) and no answer; the
    /// face's right, wrong and no answer. For the small model «Разговор» is the face's (`home` is right for it); for
    /// the face a sound is `home`. In real use the face's numbers come from the journal (`acted`).
    #[tokio::test]
    #[ignore = "asks a model: by hand, with a key in the environment"]
    async fn models_on_the_live_phrases() {
        use futures::StreamExt;
        let env = |key: &str| std::env::var(key).ok().filter(|value| !value.is_empty());
        let (Some(base), Some(model), Some(key)) = (env("LIVE_BASE_URL"), env("LIVE_MODEL"), env("LIVE_API_KEY"))
        else {
            panic!("LIVE_BASE_URL, LIVE_MODEL and LIVE_API_KEY are needed");
        };
        let face_model = env("LIVE_FACE").map(|_| env("LIVE_FACE_MODEL").unwrap_or_else(|| model.clone()));
        let langs = env("LIVE_LANGS").unwrap_or_else(|| "ru,en".into());
        let cases = env("LIVE_CASES");
        let limit = env("LIVE_LIMIT").and_then(|limit| limit.parse().ok()).unwrap_or(usize::MAX);
        let url = format!("{}/chat/completions", base.trim_end_matches('/'));
        let client = reqwest::Client::new();
        let chat = |body: Value| {
            let (client, url, key) = (client.clone(), url.clone(), key.clone());
            async move {
                let reply = client.post(url).bearer_auth(key).json(&body).send().await.ok()?;
                reply.json::<Value>().await.ok()
            }
        };
        let system = crate::dialog::sense_models::instructions(Kind::Act);
        let sets = live();
        for lang in langs.split(',').map(str::trim) {
            let Some(set) = sets.get(lang) else {
                println!("{lang}: no live phrases");
                continue;
            };
            println!(
                "{lang} ({}), small model {model}, face {}",
                set.status,
                face_model.as_deref().unwrap_or("not asked")
            );
            for (case, phrases) in &set.cases {
                if cases.as_deref().is_some_and(|cases| !cases.split(',').any(|one| one.trim() == case)) {
                    continue;
                }
                let phrases: Vec<&Phrase> = phrases.iter().take(limit).collect();
                let small = futures::stream::iter(phrases.iter().map(|phrase| {
                    let question = question(lang, phrase, &set.works[&phrase.works]);
                    let body = json!({
                        "model": model,
                        "temperature": 0,
                        "messages": [
                            { "role": "system", "content": system },
                            { "role": "user", "content": crate::dialog::sense_models::prompt(&question) },
                        ],
                    });
                    async move {
                        let reply = chat(body).await?;
                        let text = reply["choices"][0]["message"]["content"].as_str()?.to_string();
                        let answer =
                            crate::dialog::sense_models::read(&text, crate::sense::By::Small, &question.choices())?;
                        let to = answer.detail.as_ref().and_then(|detail| detail.get("to")).and_then(Value::as_str);
                        let pick = answer.pick?;
                        let on_work = crate::sense::Act::parse(&pick).is_some_and(crate::sense::Act::on_work);
                        Some(match to {
                            Some(to) if on_work => format!("{pick}:{to}"),
                            _ => pick,
                        })
                    }
                }))
                .buffered(4)
                .collect::<Vec<_>>()
                .await;
                let face = match &face_model {
                    Some(face_model) => {
                        futures::stream::iter(phrases.iter().map(|phrase| {
                            let works = set.works[&phrase.works].as_array().cloned().unwrap_or_default();
                            let mut body = face_request(lang, &works, face_model);
                            body["messages"]
                                .as_array_mut()
                                .expect("messages")
                                .push(json!({ "role": "user", "content": phrase.text }));
                            async move { face_did(&chat(body).await?, &works) }
                        }))
                        .buffered(4)
                        .collect::<Vec<_>>()
                        .await
                    }
                    None => Vec::new(),
                };
                let (mut words_taken, mut words_wrong) = (0, 0);
                let (mut right, mut wrong, mut home, mut none) = (0, 0, 0, 0);
                let (mut face_right, mut face_wrong, mut face_none) = (0, Vec::new(), 0);
                for (at, phrase) in phrases.iter().enumerate() {
                    let (pick, talk) = by_words(lang, phrase, &set.works[&phrase.works]);
                    if pick.is_some() || talk {
                        words_taken += 1;
                        let right_words = pick.as_deref().is_none_or(|pick| same(pick, &phrase.right()))
                            && (!talk || phrase.pick == "talk_on");
                        words_wrong += usize::from(!right_words);
                    }
                    let expected = if phrase.pick.starts_with("talk_") { "home".to_string() } else { phrase.right() };
                    match small[at].as_deref() {
                        None => none += 1,
                        Some(pick) if pick == expected => right += 1,
                        Some("home") => home += 1,
                        Some(_) => wrong += 1,
                    }
                    if face_model.is_some() {
                        let expected = if phrase.pick == "empty" { "home".to_string() } else { phrase.right() };
                        match face[at].as_deref() {
                            None => face_none += 1,
                            Some(pick) if pick == expected => face_right += 1,
                            Some(pick) => face_wrong.push(format!("«{}» → {pick}", phrase.text)),
                        }
                    }
                }
                println!(
                    "  {case:8} {:3}: words {words_taken} taken, {words_wrong} wrong; small model {right} right, \
                     {wrong} wrong, {home} to the face, {none} no answer",
                    phrases.len()
                );
                if face_model.is_some() {
                    println!(
                        "  {:8}      face {face_right} right, {} wrong, {face_none} no answer; wrong: {:?}",
                        "",
                        face_wrong.len(),
                        face_wrong.iter().take(12).collect::<Vec<_>>()
                    );
                }
            }
        }
    }
}
