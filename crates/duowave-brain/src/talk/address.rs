//! Where the words go (docs/plans/agent-first-decisions.md, stage 5, decision 3): a phrase's words go to an address —
//! a work named, a new task, or nowhere — and the course keeps who decided it (`pick`). The face's `work_add` names
//! its work; with none, or one no work has, the face is asked back, never the only work going (finding 13 of the hand
//! check of 09.12: «Угу.» over a cut answer put a moving plan into the recipes' work). «Чутьё»'s `agent` names one
//! too: a new task, or `to` an agent's work the device's picture shows, which the phrase goes on with.
//!
//! The face's offer («могу поручить агенту…») is kept with its time (`asked::Kind::Offer`, `offered`); a bare yes is a
//! yes only to an offer or a question that still waits, and a phrase that cut the answer answers nothing said before
//! the cut (`asked::Mark`, set by Thinking as the phrase comes).
//!
//! What the person did after (stage 7): a new task's `pick` names the work it began, and a correction soon after
//! («нет, это к …») that the face or the reader sends elsewhere is `pick.moved`, from and to. The night of «Чутьё
//! учится» (sleep/sense_lessons.rs) reads both.

use serde_json::json;

use super::asked::{offer_for, Mark};
use super::folder::FolderAsk;
use super::handover::{Handed, SaidWith, Why};
use super::layer::TalkLayer;
use super::origin::Origin;
use super::work_tools::{Found, Refusal};
use super::works::{Work, SYSTEM};
use crate::core::identity::Principal;
use crate::utils::time::now_ms;

/// The face's `work_add` named no work (the model's words, never said).
pub const WHICH_WORK: &str = "Not added: name the work in `work`, by its label from «Сейчас» or the picture («[р3]»). \
                              Words that belong to no work: answer them yourself, or give a new task with work_start.";
/// It named a work there is not.
pub const UNKNOWN_WORK: &str = "Not added: no work by that name here. Name one from «Сейчас» or the picture («[р3]»), \
                                or ask which one they mean.";
/// It named a work that takes no words: one its system only watches (the re-check of 11.12, N44).
pub const NO_WORDS: &str = "Not added: that work takes no words, its system only watches it here. If the phrase asks \
                            for something to be done, give it as a new task with work_start; else answer it yourself.";
/// A bare yes with nothing waiting for it.
pub const NOTHING_OPEN: &str =
    "Nothing done: their bare yes answers nothing, no offer or question of yours waits here \
                                now. Do not start or add anything; ask briefly what they want.";

/// Who decided where the words go: the person, by «Передать агенту» under the quick answer to them, by «Сделать
/// задачей» in a message's menu, by «Поручить задачу».
pub const TAP: &str = "tap";

/// A correction moves the device's last phrase's words when it comes this soon after them (`windows.rs`).
pub const MOVED_MS: u64 = super::windows::MOVED;

/// Who decided where a phrase's words go, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    /// `sense` («Чутьё»), `face`, `reader` or `rules`.
    pub by: &'static str,
    /// `new` (a new task), a work's id, or `none`.
    pub to: String,
    /// How sure the model was, when it said.
    pub p: Option<f32>,
    /// `cut`, `no_work`, `unknown_work`, `no_words`, `nothing_open`, `continues`; `which` (the act waits for «какую?»),
    /// `acted` (the phrase was acted on already: one phrase, one act), `offer` (a yes ran the offer).
    pub why: Option<&'static str>,
    /// The work a new task began.
    pub began: Option<String>,
}

impl Pick {
    /// The words went to this work.
    pub fn work(by: &'static str, work: &str) -> Pick {
        Pick { by, to: work.to_string(), p: None, why: None, began: None }
    }

    /// A new task for the home's agent.
    pub fn new_task(by: &'static str, p: Option<f32>) -> Pick {
        Pick { by, to: "new".into(), p, why: None, began: None }
    }

    /// Nowhere: nothing added, nothing started.
    pub fn nowhere(by: &'static str, why: &'static str) -> Pick {
        Pick { by, to: "none".into(), p: None, why: Some(why), began: None }
    }

    /// The new task began this work.
    pub fn began(mut self, work: &str) -> Pick {
        self.began = Some(work.to_string());
        self
    }

    pub fn sure(mut self, p: f32) -> Pick {
        self.p = Some(p);
        self
    }

    pub fn why(mut self, why: &'static str) -> Pick {
        self.why = Some(why);
        self
    }
}

/// Where a device's last phrase went: the address, the work a new task began, who decided, the phrase, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub to: String,
    pub began: Option<String>,
    pub by: &'static str,
    pub text: String,
    pub at: u64,
}

impl TalkLayer {
    /// `pick` in the course (rule 4): the phrase, where its words went, who decided, and the works the device's
    /// picture showed. On the work's course when they went to a work, else on the device's. A new task's names the
    /// work it began; a correction that moves the device's last phrase's words is `pick.moved` too.
    pub fn picked(&self, origin: &Origin, text: &str, pick: Pick) {
        use crate::course::{self, kinds, Event, How};
        let device = origin.device.as_str();
        tracing::info!(target: "talk", "{device}: {} sent «{}» to {}", pick.by, text.chars().take(60).collect::<String>(), pick.to);
        self.aim_given(origin, &pick);
        let Some(db) = self.works().db() else { return };
        let work = (pick.to != "new" && pick.to != "none").then(|| pick.to.clone());
        let course = work
            .as_deref()
            .and_then(|id| self.works().get(id))
            .and_then(|work| work.course)
            .or_else(|| db.course().now_of(device))
            .unwrap_or_else(|| course::NONE.into());
        let who = origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into());
        let how = match pick.by {
            "rules" => How::Seen,
            TAP => How::Said,
            _ => How::Guessed,
        };
        let mut data = json!({ "by": pick.by, "to": pick.to, "ids": self.picture_ids(&self.talk_of(origin), device), "device": device });
        if let Some(p) = pick.p {
            data["p"] = json!((f64::from(p) * 100.0).round() / 100.0);
        }
        if let Some(why) = pick.why {
            data["why"] = json!(why);
        }
        // A new task's pick names the work it began: a stop of it soon after says the pick was wrong (stage 7).
        let work = work.or_else(|| pick.began.clone());
        if let Some(began) = &pick.began {
            data["work"] = json!(began);
        }
        if let Some(moved) = self.moved(origin, text, &pick) {
            let mut event = Event::new(course.clone(), kinds::PICK_MOVED, who.clone(), How::Said)
                .text(moved.text.clone())
                .data(json!({
                    "device": device,
                    "from": moved.to,
                    "began": moved.began,
                    "to": pick.to,
                    "was": moved.by,
                    "by": pick.by,
                    "said": text.chars().take(300).collect::<String>(),
                }));
            if let Some(work) = &work {
                event = event.work(work.clone());
            }
            db.course().write(event);
        }
        let mut event =
            Event::new(course, kinds::PICK, who, how).text(text.chars().take(300).collect::<String>()).data(data);
        if let Some(work) = work {
            event = event.work(work);
        }
        db.course().write(event);
    }

    /// The device's last pick, when this one moves its words: a correction («нет, это к …», «не то») by the face or
    /// the reader, soon after, to another address. Each pick but one to nowhere becomes the device's last.
    fn moved(&self, origin: &Origin, text: &str, pick: &Pick) -> Option<Picked> {
        let device = origin.device.as_str();
        let mut picks = self.picks.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if pick.to == "none" {
            return None;
        }
        let now = now_ms();
        let last = picks.insert(
            device.to_string(),
            Picked {
                to: pick.to.clone(),
                began: pick.began.clone(),
                by: pick.by,
                text: text.chars().take(300).collect(),
                at: now,
            },
        )?;
        let corrects = || crate::thinking::words::of_phrase(origin.language.as_deref(), text).corrects(text);
        let moves = matches!(pick.by, "face" | "reader")
            && now.saturating_sub(last.at) <= MOVED_MS
            && last.to != pick.to
            && last.began.as_deref() != Some(pick.to.as_str())
            && corrects();
        moves.then_some(last)
    }

    /// The face offered on the device to give `task` to the home's agent, said as `text`: kept with its time, and
    /// `offer.open` in the course.
    pub fn offered(&self, origin: &Origin, text: &str, task: &str, continues: Option<&str>) {
        use crate::course::{self, kinds, Event, How};
        let device = origin.device.as_str();
        self.asked.offer(device, text, task, continues);
        let Some(db) = self.works().db() else { return };
        let course = db.course().now_of(device).unwrap_or_else(|| course::NONE.into());
        let data = json!({
            "device": device,
            "task": task,
            "for_ms": offer_for(device).as_millis() as u64,
            "continues": continues,
        });
        db.course().write(Event::new(course, kinds::OFFER_OPEN, course::HOUSEHOLD, How::Seen).text(text).data(data));
    }

    /// A bare yes or no came on the device: `offer.answered` when an offer is there — open, or past its time once.
    pub fn offer_replied(&self, origin: &Origin, text: &str, yes: bool) {
        use crate::course::{self, kinds, Event, How};
        let device = origin.device.as_str();
        let Some(now) = self.asked.offer_reply(device, yes) else { return };
        tracing::info!(target: "talk", "{device}: a bare {} to the offer, {}", if yes { "yes" } else { "no" }, if now.open { "open" } else { "past its time" });
        let Some(db) = self.works().db() else { return };
        let course = db.course().now_of(device).unwrap_or_else(|| course::NONE.into());
        let who = origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into());
        let data = json!({
            "device": device,
            "answer": if yes { "yes" } else { "no" },
            "expired": !now.open,
            "age_ms": now.offer.age().as_millis() as u64,
        });
        db.course().write(Event::new(course, kinds::OFFER_ANSWERED, who, How::Said).text(text).data(data));
    }

    /// A yes to the face's open offer (М1 of docs/plans/continuous-talk-b9-fixes.md, fix 3 of the recheck of 21.12:
    /// after «Запустить поиск отелей в Сочи?» → «Да.» the face sent «Да.» to the held work twice and started nothing).
    /// The offer is a pending act, kept with its task and the work it goes on with; the yes runs it here, in code, and
    /// nobody else reads the phrase: a held work it goes on with is resumed with the task's words, else the task goes to
    /// the home's agent as offered. The line to say and the work; None — no offer open on the device.
    pub async fn run_offer(&self, origin: &Origin, text: &str) -> Option<Result<(String, String), Refusal>> {
        let device = origin.device.as_str();
        let offer = self.asked.offer_open(device)?;
        let pending = offer.pending.unwrap_or_default();
        let task = pending.text.trim().to_string();
        if task.is_empty() {
            return None;
        }
        let held = pending.thing.as_deref().and_then(|id| self.works().get(id)).filter(|work| work.state.paused());
        let resumed = held.is_some();
        let done = match held {
            Some(work) => {
                let said =
                    self.apply(origin, crate::sense::Act::Correct, &work, &task, super::acts::ActBy::Words).await;
                said.map(|said| (said, work.id.clone()))
            }
            None => {
                let asked = super::works::Asked { continues: pending.thing.clone(), ..Default::default() };
                let handed = self.give_to_agent(origin.clone(), &task, None, None, Why::Face, None, asked);
                handed.map(|handed| (handed.said, handed.work.id))
            }
        };
        if let Ok((_, work)) = &done {
            self.asked.take_offer(device);
            let pick = if resumed { Pick::work("rules", work) } else { Pick::new_task("rules", None).began(work) };
            self.picked(origin, text, pick.why("offer"));
        }
        tracing::info!(target: "talk", "{device}: a yes ran the offer «{task}»: {:?}", done.as_ref().map(|(_, work)| work));
        Some(done)
    }

    /// The device's offer as the picture shows it.
    pub(super) fn offered_now(&self, device: &str) -> Option<super::recent::Offered> {
        let now = self.asked.offer_now(device)?;
        let pending = now.offer.pending.clone().unwrap_or_default();
        Some(super::recent::Offered {
            text: pending.question.unwrap_or_default(),
            task: pending.text,
            age_ms: now.offer.age().as_millis() as u64,
            left_ms: now.open.then_some(now.left.as_millis() as u64),
        })
    }

    /// What the device's phrase being answered now is to what was said before it (`asked::Mark`).
    pub fn mark_now(&self, device: &str) -> Mark {
        match self.works().phrase_now(device) {
            Some(text) => self.asked.mark_of(device, &text),
            None => Mark::default(),
        }
    }

    /// The face's `work_add` (stage 5): words go only to the work named. None named, or a name no work has: the face
    /// is asked back. A bare yes to nothing adds nothing anywhere.
    pub async fn add_named(
        &self,
        origin: Origin,
        text: &str,
        work: Option<&str>,
        copy: bool,
    ) -> Result<String, Refusal> {
        let device = origin.device.clone();
        let phrase = self.works().phrase_of(&origin).unwrap_or_else(|| text.to_string());
        if self.asked.mark_of(&device, &phrase).agrees_to_nothing() {
            self.picked(&origin, &phrase, Pick::nowhere("face", "nothing_open"));
            return Err(Refusal::ForModel(NOTHING_OPEN.into()));
        }
        let Some(work) = work else {
            self.picked(&origin, &phrase, Pick::nowhere("face", "no_work"));
            return Err(Refusal::ForModel(WHICH_WORK.into()));
        };
        // A work that takes no words is no place for them: the face is told so, and the phrase stays its own to give
        // as a new task or to answer (N44).
        if let Found::One(named) = self.find(&origin, Some(work)) {
            if !self.takes_words(&named) {
                self.picked(&origin, &phrase, Pick::nowhere("face", "no_words"));
                return Err(Refusal::ForModel(NO_WORDS.into()));
            }
        }
        let since = now_ms();
        match self.add(origin.clone(), text, Some(work), copy).await {
            Err(Refusal::NoThing) => {
                self.picked(&origin, &phrase, Pick::nowhere("face", "unknown_work"));
                Err(Refusal::ForModel(UNKNOWN_WORK.into()))
            }
            done => {
                if let Some(touched) = self.touched_since(&origin, since) {
                    self.asked.take_offer(&device);
                    self.picked(&origin, &phrase, Pick::work("face", &touched));
                }
                done
            }
        }
    }

    /// Whether words said to a work can go into it: as the answer to its question that takes words (`words_answer`),
    /// else as its executor says of it (`Executor::takes_words`). Only an executor's word takes the work out: one
    /// that is gone is said so where the words are added.
    pub fn takes_words(&self, work: &Work) -> bool {
        let asks = work.question.as_ref().is_some_and(|question| question.waits() && question.takes_words());
        asks || self.executor(&work.executor).is_none_or(|executor| executor.takes_words(work))
    }

    /// Whether a work begun elsewhere takes no words from here: what `takes_words` refuses, said wherever the work is
    /// named, so nobody promises words that have no way to it.
    pub fn unheard(&self, work: &Work) -> bool {
        work.outside && !self.takes_words(work)
    }

    /// Why a work takes no words now, in its system's own words. None: it takes them, or its system did not say.
    pub fn why_unheard(&self, work: &Work) -> Option<String> {
        if self.takes_words(work) {
            return None;
        }
        self.executor(&work.executor)?.why_no_words(work)
    }

    /// The talk of a session its system only watches (finding 24 of the hand checks of 26.12: «сделай ещё 2 подобных
    /// файла», said in a Claude Code session's own talk, went to the home's agent, who saw neither the session nor its
    /// folder and ended «Готово» with nothing made). Words there are for the session: when they have no way to it, the
    /// person is told why, and nobody else takes them unless they name who. The session's work, and why.
    pub fn unheard_in(&self, task: &str, named: Option<&str>) -> Option<(Work, String)> {
        if named.is_some() {
            return None;
        }
        let session = self.session_of(task)?;
        let ours = |run: &Work| !run.outside && !run.ended() && self.takes_words(run);
        if self.takes_words(&session) || self.works().in_task(task).iter().any(ours) {
            return None;
        }
        let why = self.executor(&session.executor)?.why_no_words(&session)?;
        Some((session, why))
    }

    /// The session a task's talk is of: the newest one in it begun outside DuoWave, by hand in its program. Its words
    /// stay its own when its turn is over too (finding 32 of the hand checks of 27.12: «сделай ещё 2 файла», said to a
    /// session that had just finished and waited for words, went to the home's agent, who has another machine).
    pub fn session_of(&self, task: &str) -> Option<Work> {
        self.works().in_task(task).into_iter().rev().find(|run| run.outside && !run.removed())
    }

    /// The task of a work by its label («р3», «[w3]», «3»): what the face's `continues` names. None: no such work, a
    /// word («new»).
    pub fn task_labelled(&self, label: &str) -> Option<String> {
        let label = label.trim().trim_matches(['[', ']', '«', '»']).trim();
        let id = label.trim_start_matches(|c: char| c.is_alphabetic());
        let letters = label.chars().count() - id.chars().count();
        (letters <= 1).then(|| self.works().task_of(id)).flatten()
    }

    /// More work on a task (docs/plans/task-threads.md, section 4, «Who answers inside a task»): the one way of every
    /// door — «Чутьё»'s verdict, an agent's name, the face's `work_start`, «Передать агенту». A task has one run at a
    /// time, however long ago the last one ended:
    ///
    /// - its run goes, waits or is held: the words go into it (its question's answer, «вдогонку», «go on with it»);
    ///   another agent named takes the next run, after this one ends, and words for it while it waits are its notes;
    /// - it ended: whoever made it goes on. A thing of the Workshop or of a folder gets its new version, a coding
    ///   agent's folder its next work with the brief, an agent its next run with the task's memory (task_memory.rs).
    ///   An agent that is gone gives way to the home's.
    pub async fn go_on_in(&self, origin: Origin, task: &str, text: &str, more: More<'_>) -> Result<Handed, Refusal> {
        use super::works::{APP, FOLDER};
        let live = self.all_live_of_task(task);
        let its = |run: &Work| more.named.is_none_or(|named| run.system.as_deref() == Some(named));
        if let Some(run) = live.iter().find(|run| its(run) && self.takes_words(run)) {
            let since = now_ms();
            let said = self.add_saying(origin.clone(), text, Some(&run.id), false, more.says).await?;
            let went = self.touched_since(&origin, since).and_then(|id| self.works().get(&id));
            let work = went.unwrap_or_else(|| run.clone());
            return Ok(Handed { began: work.id != run.id, work, said, away: false });
        }
        if let Some((_, why)) = self.unheard_in(task, more.named) {
            return Err(Refusal::Said(why));
        }
        // The turn of the talk's session is over, and it hears: the words wake it, and nobody else takes them.
        let session = self.session_of(task).filter(|run| its(run) && self.takes_words(run));
        if let Some(run) = session {
            let said = self.add_saying(origin, text, Some(&run.id), false, more.says).await?;
            let work = self.works().get(&run.id).unwrap_or(run);
            return Ok(Handed { work, said, away: false, began: false });
        }
        let last = live.into_iter().next().or_else(|| self.works().in_task(task).pop()).ok_or(Refusal::NoThing)?;
        // The maker of a thing makes its next version: not the face's own choice of an agent (`work_start`).
        let made_here = matches!(last.kind.as_str(), APP | FOLDER) && last.target.is_some() && last.ended();
        if made_here && more.named.is_none() && more.why != Why::Face {
            let since = now_ms();
            let said = self.add(origin.clone(), text, Some(&last.id), false).await?;
            let went = self.touched_since(&origin, since).and_then(|id| self.works().get(&id));
            return Ok(Handed { work: went.unwrap_or(last), said, away: false, began: true });
        }
        if last.kind == SYSTEM && last.ended() && self.work_folder(&last).is_some() {
            return self.go_on_in_folder(&origin, last, text, more.named).await;
        }
        let asked = super::works::Asked { continues: Some(last.id.clone()), ..more.asked };
        self.give(origin, text, More { asked, ..more })
    }

    /// «Передать агенту» under a quick answer of a task's talk (docs/plans/task-threads.md, section 4): the words it
    /// answered go to the task's agent. The person's correction, so «Чутьё» learns from it: their `pick`, by a tap.
    /// `line`: the answer's line, or the phrase's. The words for the person, and the run they went to.
    pub async fn give_answered(&self, origin: Origin, task: &str, line: i64) -> Result<(String, String), Refusal> {
        let chat = self.chat().ok_or(Refusal::NoThing)?;
        let asked = chat.phrase_of(task, line).ok_or(Refusal::NoText)?;
        let origin = origin.in_thread(Some(asked.thread.clone())).in_task(Some(task.to_string()));
        let more = More { said: Some(chat.said_with(&asked)), ..More::by(Why::Tap) };
        let handed = self.go_on_in(origin.clone(), task, &asked.text, more).await?;
        let pick = match handed.began {
            true => Pick::new_task(TAP, None).began(&handed.work.id),
            false => Pick::work(TAP, &handed.work.id),
        };
        self.picked(&origin, &asked.text, pick.why("continues"));
        chat.given_line(&origin, &handed.work, &handed.said, handed.began.then_some(&handed.work));
        Ok((handed.said, handed.work.id))
    }

    /// «Сделать задачей» in a message's menu (docs/plans/task-threads.md, section 1): the phrase of a chat's line as a
    /// new task of its own, with the files and the talk it was said with. The phrase and the quick answer it got become
    /// the task's first lines; one that is another task's already stays there. The person's correction, as «Передать
    /// агенту» is. The words for the person, and the task.
    pub fn task_of_line(&self, origin: Origin, principal: &Principal, line: i64) -> Result<(String, String), Refusal> {
        let chat = self.chat().ok_or(Refusal::NoThing)?;
        let asked = chat.phrase_behind(principal, line).ok_or(Refusal::NoText)?;
        // Said inside a task: it is asked for there, and is a task of its own.
        let inside = asked.task.clone().filter(|_| asked.side);
        let origin = origin.in_thread(Some(asked.thread.clone())).in_task(inside);
        let more = More { said: Some(chat.said_with(&asked)), ..More::by(Why::Tap) };
        let Handed { work, said, .. } = self.give(origin.clone(), &asked.text, more)?;
        self.picked(&origin, &asked.text, Pick::new_task(TAP, None).began(&work.id));
        chat.begins(&asked, &work);
        chat.given_line(&origin.in_task(None), &work, &said, Some(&work));
        Ok((said, work.id))
    }

    /// «Поручить задачу» on the page «Задачи» (section 10): a new task in these words, in the chat chosen there
    /// (`origin.thread`), by the agent chosen or by the one the home's tasks go to. Its words stand in that chat, as
    /// said there; what the chat's talk was about is not before the person's eyes, so its agent is not told of it.
    pub fn new_task(
        &self,
        origin: Origin,
        text: &str,
        named: Option<&str>,
        files: &[super::attach::AttachedFile],
    ) -> Result<(String, String), Refusal> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Refusal::NoText);
        }
        let chat = self.chat().ok_or(Refusal::NoThing)?;
        let with = files.iter().map(|file| super::attach::ChatFile::of(file, now_ms())).collect();
        let said = Some(SaidWith { files: with, before: None });
        let Handed { work, said, .. } = self.give(origin.clone(), text, More { named, said, ..More::by(Why::Tap) })?;
        self.picked(&origin, text, Pick::new_task(TAP, None).began(&work.id));
        if !files.is_empty() {
            self.attached(&origin, files);
        }
        let card = (!files.is_empty()).then(|| super::attach::card(files));
        chat.task_given(&origin, &work, text, card, &said);
        Ok((said, work.id))
    }

    /// «Поручить задачу» with a work folder chosen: the task goes to a coding agent, who does it in its own copy of
    /// that folder. Its words stand in the chat as those of any other task given there.
    pub fn new_task_in_folder(&self, origin: Origin, ask: FolderAsk) -> Result<(String, Work), Refusal> {
        let chat = self.chat().ok_or(Refusal::NoThing)?;
        let text = ask.task.trim().to_string();
        let (said, work) = self.start_folder(origin.clone(), ask)?;
        self.picked(&origin, &text, Pick::new_task(TAP, None).began(&work.id));
        chat.task_given(&origin, &work, &text, None, &said);
        Ok((said, work))
    }

    /// An ended run of a coding agent goes on in its work folder: the words are added to it, and its next run begins
    /// with the brief that carries them (handoff.rs) — by the agent named, else by its own, else by the first that
    /// takes briefs now.
    async fn go_on_in_folder(
        &self,
        origin: &Origin,
        last: Work,
        text: &str,
        named: Option<&str>,
    ) -> Result<Handed, Refusal> {
        if let Some(refused) = self.hand_refused(origin, &last) {
            return Err(Refusal::Said(refused));
        }
        let takers = self.takers_of(&last);
        let own = takers.iter().find(|taker| last.system.as_deref() == Some(taker.id.as_str()));
        let to = named.map(str::to_string).or_else(|| own.or(takers.first()).map(|taker| taker.id.clone()));
        let note = super::works::note_of(text, origin.clone(), now_ms());
        self.works().update(&last.id, |work| work.notes.push(note));
        let said = self.hand(origin.clone(), &last.id, to.as_deref(), false).await?;
        let next = self.works().in_task(&last.task).pop().filter(|next| next.id != last.id);
        // Titled by its own words, as any next run (the hand check of 09.12, finding 19).
        let next = next.and_then(|next| {
            self.works().update(&next.id, |next| {
                next.title = super::folder::title_of(text);
                next.said = Some(text.to_string());
            })
        });
        let began = next.is_some();
        Ok(Handed { work: next.unwrap_or(last), said, away: false, began })
    }

    /// «Чутьё»'s `to` (stage 5): the phrase goes on with an agent's work the device's picture shows — going, or ended
    /// lately —: its words go to that work (added while it goes, a follow-up once it ended), never a new work with the
    /// old task. The phrase said (`says`: the model's own, `said_taken`) and the work it went to; None: `to` names no
    /// such work, the phrase is a new task.
    pub async fn go_on_with(
        &self,
        origin: Origin,
        text: &str,
        to: &str,
        says: Option<&str>,
    ) -> Option<Result<(String, String), Refusal>> {
        let Found::One(work) = self.find(&origin, Some(to)) else { return None };
        let lately = work.ended_at.is_some_and(|ended| now_ms().saturating_sub(ended) < super::recent::SAID_MS);
        // A work that takes no words (a session its system only watches) is not where the phrase goes on: it is a new
        // task, as if that work were not there (N44).
        let goes_on = match work.kind.as_str() {
            SYSTEM => work.going() || lately,
            // A command on the screen takes its corrections while it acts («нет, на последнее письмо»), not after.
            super::works::TOUCH => work.going(),
            _ => false,
        };
        if !goes_on || !self.takes_words(&work) {
            return None;
        }
        let since = now_ms();
        Some(match self.add_saying(origin.clone(), text, Some(&work.id), false, says).await {
            Ok(said) => Ok((said, self.touched_since(&origin, since).unwrap_or(work.id))),
            Err(refusal) => Err(refusal),
        })
    }
}

/// What came with the words of a task (`give`, `go_on_in`).
pub struct More<'a> {
    /// The run's name, when a model gave one.
    pub title: Option<&'a str>,
    /// What the person is told at once, in the words of the model that gave the task away (handover.rs, `first_words`).
    pub says: Option<&'a str>,
    /// The agent the phrase names, by its id.
    pub named: Option<&'a str>,
    pub why: Why,
    /// «Чутьё»'s question it came of (the journal's `about`).
    pub about: Option<String>,
    /// The face's fields.
    pub asked: super::works::Asked,
    /// What the words were said with, when they are not the device's own just now.
    pub said: Option<SaidWith>,
}

impl More<'_> {
    /// Nothing came with the words but who decided.
    pub fn by(why: Why) -> Self {
        More { title: None, says: None, named: None, why, about: None, asked: Default::default(), said: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_says_where_and_why() {
        assert_eq!(Pick::work("face", "3").to, "3");
        assert_eq!(Pick::new_task("sense", Some(0.9)).to, "new");
        let nowhere = Pick::nowhere("rules", "cut");
        assert_eq!((nowhere.to.as_str(), nowhere.why), ("none", Some("cut")));
        assert_eq!(Pick::work("sense", "2").sure(0.95).why("continues").p, Some(0.95));
    }

    /// Stage 7: a new task's pick names the work it began; a correction the face sends elsewhere soon after is
    /// `pick.moved`, from and to. Words that are no correction, or that go to the work just begun, move nothing.
    #[test]
    fn a_correction_soon_after_moves_the_words() {
        use crate::course::{self, kinds, Filter};
        use std::sync::Arc;
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
        let origin = Origin::computer(super::super::origin::Activator::Word);
        layer.picked(&origin, "добавь молоко", Pick::new_task("sense", Some(0.9)).began("w1"));
        layer.picked(&origin, "и хлеб тоже", Pick::work("face", "w1"));
        layer.picked(&origin, "Нет, это к списку покупок", Pick::work("face", "w0"));
        layer.picked(&origin, "добавь сыр", Pick::work("face", "w2"));
        course::flush(&db);
        let read =
            |kind: &str| course::read(&db, &Filter { kinds: vec![kind.to_string()], ..Filter::default() }).unwrap();
        let picks = read(kinds::PICK);
        assert_eq!(
            (picks[0].event.work.as_deref(), picks[0].event.field("work"), picks[0].event.field("to")),
            (Some("w1"), Some("w1"), Some("new")),
            "the work the new task began"
        );
        let moved = read(kinds::PICK_MOVED);
        assert_eq!(moved.len(), 1, "{moved:?}");
        let event = &moved[0].event;
        assert_eq!(event.text.as_deref(), Some("и хлеб тоже"), "the phrase first picked");
        assert_eq!(
            ["from", "to", "was", "by", "said"].map(|name| event.field(name)),
            [Some("w1"), Some("w0"), Some("face"), Some("face"), Some("Нет, это к списку покупок")]
        );
        assert_eq!(event.work.as_deref(), Some("w0"));
    }
}
