//! Answers by events (docs/plans/continuous-talk-b9.md, step 5): what is said to the person while a work goes, and
//! the marks of their words in the chat.
//!
//! - **A word at once** when a phrase goes into a work: `taken.rs`.
//! - **News only from real events**: a step of the plan done («Сделано: …»: what came of it, never what is about to be
//!   done), the person's words placed in the plan («Учтено: …», «Убрано из плана: …»). At most one in `GAP` on a
//!   device, the newest only: an older one not said yet is let go. Only where the person listens: in a talk session
//!   on the device, or on the computer with «Новости шагов» on. A question and «Готово» are notices of their own and
//!   go first; a work that asks or ends takes back its news not said yet.
//! - **A work with no plan** (layer 4 of docs/plans/continuous-talk-b9-fixes.md): its own lines while it goes (an
//!   agent's sentence, a step it reported) are read by «Чутьё»'s `line`: news of a step done, said short in the work's
//!   language, or nothing. A piece of the result, a plan or its trouble is never news.
//! - **The record**: each piece of news or receipt sent to the door, said, or let go, with why, is `talk.news`.
//! - **The marks of the person's words** (`went_of`): a note keeps the request of the turn it was said in and the
//!   number of the entry its doer made of it; the person's line in the chat shows «принято», «учтено», «сделано».

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use tokio::sync::broadcast;
use tokio::time::Instant;

use super::layer::TalkLayer;
use super::plans::EntryState;
use super::works::{Note, Work, WorkState};
use crate::core::origin::Origin;
use crate::door::{Delivery, Expects, Hint, Notice, NoticeWhy, Urgency};
use crate::sense::{Answer, Question};

/// At most one piece of news on a device in this long (`windows.rs`).
pub const GAP: Duration = super::windows::NEWS_GAP;
/// A piece of news the ear did not say in this long is said no more: the work went on meanwhile (`windows.rs`).
pub const STALE_MS: u64 = super::windows::NEWS_FRESH;

/// What the door's Thinkings say of the works' news.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewsOut {
    /// Say `text` on `device` as the notice `notice_id(device)`: a newer one there stands in its place. `to`: where and
    /// how the words it answers were said (`Piece::to`): the door whose ear heard them says it.
    Say { device: String, work: String, text: String, to: Box<Origin> },
    /// The device's news not said yet is not to be said: its work asks or ended.
    Withdraw { device: String },
    /// Say `text`, with no work behind it, as the notice `id` by the ear that heard the words `to` (`unplayed.rs`).
    Line { id: String, text: String, to: Box<Origin> },
}

/// The notice a device's news goes as: one id a device, so the ear keeps the newest only.
pub fn notice_id(device: &str) -> String {
    format!("news:{device}")
}

/// A device's news as the door's notice: said when the device is free, after a question and «Готово», no more after
/// `STALE_MS`.
pub fn notice_of(device: &str, work: &str, text: &str, speaker: Option<String>) -> Notice {
    Notice {
        notice: notice_id(device),
        text: text.to_string(),
        speaker,
        why: NoticeWhy::WorkStep,
        work: Some(work.to_string()),
        question: None,
        urgency: Urgency::Now,
        to: Some(Hint { device: Some(device.to_string()), ..Hint::default() }),
        until: Some(crate::utils::time::now_ms() + STALE_MS),
        expects: Expects::Free,
        waited: false,
    }
}

/// A line with no work behind it as the door's notice, for a person who asked by voice and waits to hear (`WAITED`).
pub fn line_notice(id: &str, device: &str, text: &str, speaker: Option<String>) -> Notice {
    Notice {
        notice: id.to_string(),
        text: text.to_string(),
        speaker,
        why: NoticeWhy::App,
        work: None,
        question: None,
        urgency: Urgency::Now,
        to: Some(Hint { device: Some(device.to_string()), ..Hint::default() }),
        until: Some(crate::utils::time::now_ms() + super::windows::WAITED),
        expects: Expects::Free,
        waited: true,
    }
}

/// What a work tells aloud where its person listens (layer 5 of docs/plans/continuous-talk-b9-fixes.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tell {
    /// A step of its plan done: «Сделано: …».
    News,
    /// The person's words placed in its plan or taken out of it: «Учтено: …», «Убрано из плана: …».
    Receipt,
}

impl Tell {
    pub fn as_str(self) -> &'static str {
        match self {
            Tell::News => "news",
            Tell::Receipt => "receipt",
        }
    }
}

/// A piece of news as it goes: its work, its words, what it tells, where it came from — `plan` (a step of the plan
/// done, the person's words placed) or `line` (the work's own line, as «Чутьё» read it) —, and `to`, the phrase it
/// answers: for a receipt the words placed, said where and how they were (fix 18 of
/// docs/plans/continuous-talk-b9-fixes.md: recheck 92's «Учтено» was lost when a typed phrase came after the spoken
/// words it answered), else the work's last phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    work: String,
    text: String,
    tell: Tell,
    from: &'static str,
    to: Origin,
}

/// A device's news as it goes.
#[derive(Debug, Default)]
struct Slot {
    /// When the last piece was sent.
    last: Option<Instant>,
    /// The newest piece waiting for its gap.
    waiting: Option<Piece>,
    /// A timer waits to send `waiting`.
    timer: bool,
    /// The last piece sent, until the door tells what became of it, or its work asks or ends.
    sent: Option<Piece>,
}

/// The works' news, by device.
pub struct News {
    slots: Mutex<HashMap<String, Slot>>,
    sender: broadcast::Sender<NewsOut>,
    /// The marks of words that came while their work was held, by work.
    marks: Mutex<HashMap<String, Vec<Mark>>>,
}

/// «Учтено: …» of a held work, to say once it goes on: the pack's line, the entry and its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Mark {
    pub line: &'static str,
    pub text: String,
    pub n: u32,
}

impl News {
    pub(super) fn keep_mark(&self, work: &str, mark: Mark) {
        locked(&self.marks).entry(work.to_string()).or_default().push(mark);
    }

    pub(super) fn take_marks(&self, work: &str) -> Vec<Mark> {
        locked(&self.marks).remove(work).unwrap_or_default()
    }
}

impl Default for News {
    fn default() -> News {
        News { slots: Mutex::new(HashMap::new()), sender: broadcast::channel(64).0, marks: Mutex::new(HashMap::new()) }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What became of a person's words said into a work, as the chat marks their line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Went {
    /// Taken into the work: «принято».
    Accepted,
    /// Its doer made a step of its plan of them, or took one out: «учтено».
    Placed,
    /// That step is done, or the work is: «сделано».
    Done,
}

impl Went {
    pub fn as_str(self) -> &'static str {
        match self {
            Went::Accepted => "accepted",
            Went::Placed => "placed",
            Went::Done => "done",
        }
    }
}

/// What became of a note in its work: done with the work, or with the entry made of it; placed while that entry
/// waits or was taken out; else taken in.
pub fn went(work: &Work, note: &Note) -> Went {
    if matches!(work.state, WorkState::Ready | WorkState::Done) {
        return Went::Done;
    }
    let Some(n) = note.n else { return Went::Accepted };
    let entry = work.plan.as_ref().and_then(|plan| plan.entries.iter().find(|entry| entry.n == Some(n)));
    if entry.is_some_and(|entry| entry.state == EntryState::Done) {
        Went::Done
    } else {
        Went::Placed
    }
}

/// The words of a text, lowercase, that tell it apart: three letters and more.
fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| word.chars().count() >= 3).map(str::to_lowercase).collect()
}

/// The note an entry of the plan was made of: the person's words not placed yet that share the most words with it,
/// the oldest of them when none or several share as many. None — every note is placed already.
pub fn note_for(notes: &[Note], entry: &str) -> Option<usize> {
    let wanted = words(entry);
    let mut best: Option<(usize, usize)> = None;
    for (at, note) in notes.iter().enumerate().filter(|(_, note)| note.n.is_none()) {
        let shared = words(&note.text).intersection(&wanted).count();
        if best.is_none_or(|(_, most)| shared > most) {
            best = Some((at, shared));
        }
    }
    best.map(|(at, _)| at)
}

impl TalkLayer {
    /// The works acting on a device: going, begun there or last spoken to there. A work outside, only watched here
    /// (a Claude Code session), is not one: «стоп» in «Разговор» was read as a stop of it (the owner's check 70 of
    /// 19.12: «Остановить отсюда не могу»).
    pub fn acting_on(&self, device: &str) -> Vec<Work> {
        self.works
            .all(None, None)
            .into_iter()
            .filter(|work| !work.outside)
            .filter(|work| work.going() && (work.device() == device || super::thinking::last_device(work) == device))
            .collect()
    }

    /// The works' news from now on, for a door's Thinking to say.
    pub fn news_listen(&self) -> broadcast::Receiver<NewsOut> {
        self.news.sender.subscribe()
    }

    /// A line with no work behind it, for the ear that heard the words `to`: nobody says it when no ear did.
    pub(super) fn tell_line(&self, id: String, text: String, to: &Origin) {
        let _ = self.news.sender.send(NewsOut::Line { id, text, to: Box::new(to.clone()) });
    }

    /// Whether the person listens on a device for what its works tell (layer 5 of
    /// docs/plans/continuous-talk-b9-fixes.md): one rule for news of steps and for receipts. Where a talk stands,
    /// both are said. Elsewhere it takes «Отвечать голосом» on and the home not hushed; then news of steps are said on
    /// the computer with «Новости шагов» on, and a receipt besides where the person talks to a work by voice now — a
    /// work whose last phrase was said there by voice goes on (a screen command and its session, a work begun or
    /// added to by an ear; the owner's check 97 of 20.12). The ear's own checks (night, a call) stay in the ear.
    pub fn listens(&self, device: &str, tell: Tell) -> bool {
        self.listens_for(device, tell, false)
    }

    /// Whether the person hears a piece where it goes: as `listens` says, and a receipt also when the words it answers
    /// were said there by voice (fix 18: they talked to the work by voice, whatever was typed after).
    fn hears(&self, piece: &Piece) -> bool {
        let by_voice = piece.tell == Tell::Receipt && piece.to.via == super::origin::Via::Voice;
        self.listens_for(&piece.to.device, piece.tell, by_voice)
    }

    /// `listens`, with `by_voice`: the words a receipt answers were said on the device by voice.
    fn listens_for(&self, device: &str, tell: Tell, by_voice: bool) -> bool {
        if self.ear_open(&self.ear_for(device)) {
            return true;
        }
        let voice = self.settings().and_then(|settings| settings.get(&crate::settings::definitions::TALK_VOICE, None));
        let Some(voice) = voice.filter(|voice| voice.aloud) else { return false };
        if self.hushed() {
            return false;
        }
        let news = device == super::COMPUTER && voice.step_news;
        match tell {
            Tell::News => news,
            Tell::Receipt => news || by_voice || self.talked_to_by_voice(device),
        }
    }

    /// A work whose last phrase was said on the device by voice goes on there: the person talks to it now.
    fn talked_to_by_voice(&self, device: &str) -> bool {
        self.works.all(None, None).iter().any(|work| {
            let origin = super::thinking::last_origin(work);
            !work.outside && work.going() && origin.device == device && origin.via == super::origin::Via::Voice
        })
    }

    /// A work's news or receipt: sent where the phrase it answers was said — `to`, the person's words a receipt
    /// answers, else the work's last phrase —, if the person listens there for it, spaced by `GAP`, the newest only. A
    /// work that does not go, or goes outside, tells none: its end is «Готово»'s.
    pub(super) fn tell_news(&self, work: &Work, text: String, tell: Tell, to: Option<Origin>) {
        let to = to.unwrap_or_else(|| super::thinking::last_origin(work).clone());
        self.tell_piece(work, Piece { work: work.id.clone(), text, tell, from: "plan", to });
    }

    /// The plan's last step done (fix 19 of docs/plans/continuous-talk-b9-fixes.md): the work's end tells what came of
    /// it, so its news is never sent — written as let go where it would have been said.
    pub(super) fn news_last(&self, work: &Work, line: &str, entry: &str) {
        let text = super::pack::fill(line, &[("entry", &super::work_tools::in_sentence(entry))]);
        let to = super::thinking::last_origin(work).clone();
        let piece = Piece { work: work.id.clone(), text, tell: Tell::News, from: "plan", to };
        if work.going() && !work.outside && self.hears(&piece) {
            self.news_event(&piece, &piece.to.device, "let_go", Some("last"));
        }
    }

    /// A piece of news as `tell_news` says.
    fn tell_piece(&self, work: &Work, piece: Piece) {
        if !work.going() || work.outside || piece.text.trim().is_empty() {
            return;
        }
        if !self.hears(&piece) {
            return;
        }
        let device = piece.to.device.clone();
        let now = Instant::now();
        let mut slots = locked(&self.news.slots);
        let slot = slots.entry(device.clone()).or_default();
        if !slot.timer && slot.last.is_none_or(|last| now.duration_since(last) >= GAP) {
            slot.last = Some(now);
            // The piece before it, not said yet, gives way at the door: one notice a device.
            let replaced = slot.sent.replace(piece.clone());
            drop(slots);
            if let Some(replaced) = replaced {
                self.news_event(&replaced, &device, "let_go", Some("newer"));
            }
            self.news_event(&piece, &device, "sent", None);
            let to = Box::new(piece.to);
            let _ = self.news.sender.send(NewsOut::Say { device, work: piece.work, text: piece.text, to });
            return;
        }
        let older = slot.waiting.replace(piece);
        let timer = match (slot.timer, tokio::runtime::Handle::try_current()) {
            (false, Ok(runtime)) => {
                slot.timer = true;
                Some((runtime, slot.last.map_or(now, |last| last + GAP)))
            }
            _ => None,
        };
        drop(slots);
        if let Some(older) = older {
            self.news_event(&older, &device, "let_go", Some("newer"));
        }
        let Some((runtime, due)) = timer else { return };
        let me = self.me.clone();
        runtime.spawn(async move {
            tokio::time::sleep_until(due).await;
            if let Some(layer) = me.upgrade() {
                layer.news_due(&device);
            }
        });
    }

    /// A device's gap is over: its newest piece waiting is sent, if its work still goes and the person still listens.
    fn news_due(&self, device: &str) {
        let waiting = {
            let mut slots = locked(&self.news.slots);
            let Some(slot) = slots.get_mut(device) else { return };
            slot.timer = false;
            slot.waiting.take()
        };
        let Some(piece) = waiting else { return };
        if !self.works.get(&piece.work).is_some_and(|work| work.going()) {
            self.news_event(&piece, device, "let_go", Some("ended"));
            return;
        }
        if !self.hears(&piece) {
            self.news_event(&piece, device, "let_go", Some("away"));
            return;
        }
        let replaced = {
            let mut slots = locked(&self.news.slots);
            let slot = slots.entry(device.to_string()).or_default();
            slot.last = Some(Instant::now());
            slot.sent.replace(piece.clone())
        };
        if let Some(replaced) = replaced {
            self.news_event(&replaced, device, "let_go", Some("newer"));
        }
        self.news_event(&piece, device, "sent", None);
        let (work, text, to) = (piece.work, piece.text, Box::new(piece.to));
        let _ = self.news.sender.send(NewsOut::Say { device: device.to_string(), work, text, to });
    }

    /// What the door did with a device's news (`news:<device>`): said, cut, shown, or let go as late. Written of the
    /// piece sent last there; a piece said or let go there is not taken back any more.
    pub fn news_told(&self, device: &str, outcome: Delivery) {
        let what = match outcome {
            Delivery::Said => ("said", None),
            Delivery::Dropped => ("let_go", Some("late")),
            Delivery::Cut | Delivery::Stopped => ("let_go", Some("cut")),
            Delivery::Shown => ("shown", None),
            Delivery::Later | Delivery::Other => return,
        };
        let sent = locked(&self.news.slots).get_mut(device).and_then(|slot| slot.sent.take());
        if let Some(piece) = sent {
            self.news_event(&piece, device, what.0, what.1);
        }
    }

    /// `talk.news`: a piece of news or a receipt sent to the door, said, shown, or let go, and why (layer 4 of
    /// docs/plans/continuous-talk-b9-fixes.md).
    fn news_event(&self, piece: &Piece, device: &str, what: &str, why: Option<&str>) {
        let Some(db) = self.works.db() else { return };
        let work = self.works.get(&piece.work);
        use crate::course::{self, kinds, Event, How};
        let course = work.as_ref().and_then(|work| work.course.clone()).unwrap_or_else(|| course::NONE.into());
        let mut event = Event::new(course, kinds::TALK_NEWS, course::DUOWAVE, How::Seen)
            .work(piece.work.clone())
            .text(piece.text.clone())
            .data(serde_json::json!({
                "tell": piece.tell.as_str(),
                "from": piece.from,
                "what": what,
                "why": why,
                "device": device,
            }));
        if let Some(system) = work.as_ref().and_then(|work| work.system.clone()) {
            event = event.system(system);
        }
        db.course().write(event);
    }

    /// The question «Чутьё» is asked of a work's own line while it goes (an agent's sentence, a step it reported;
    /// layer 4 of docs/plans/continuous-talk-b9-fixes.md): only for a work that keeps no plan — a plan's news are its
    /// steps done —, going here, where the person listens for news. None: not asked.
    pub(super) fn line_question_of(&self, work: &Work, line: &str) -> Option<Question> {
        if !work.going() || work.outside || line.trim().is_empty() {
            return None;
        }
        if work.plan.as_ref().is_some_and(|plan| !plan.entries.is_empty()) {
            return None;
        }
        let device = super::thinking::last_device(work).to_string();
        if !self.listens(&device, Tell::News) {
            return None;
        }
        let lang = self.lang_of_work(work);
        let mut question = crate::dialog::sense_models::line_question(line, &work.title, lang);
        question.device = Some(device);
        question.about = Some(format!("line:{}:{}", work.id, crate::utils::time::now_ms()));
        question.deadline_ms = Some(GAP.as_millis() as u64);
        Some(question)
    }

    /// A work's own line while it goes: «Чутьё» asked in the background whether it is news (`line_question_of`), and
    /// told as `line_read` says. In shadow the model only writes what it would say.
    pub fn line_news(&self, id: &str, line: &str) {
        let Some(question) = self.works.get(id).and_then(|work| self.line_question_of(&work, line)) else { return };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        // The seat's check of `line`, when its model has none: it runs now, and the lines after it are told by it.
        self.seat_check(crate::sense::Kind::Line);
        let (me, sense, id) = (self.me.clone(), self.sense(), id.to_string());
        runtime.spawn(async move {
            let answer = sense.ask_async(&question).await;
            if let Some(layer) = me.upgrade() {
                layer.line_read(&id, &answer);
            }
        });
    }

    /// What «Чутьё» read in a work's own line: news told, through the one limiter, when it picked `say` with the news'
    /// words; nothing else. A pick with no words is nothing.
    pub(super) fn line_read(&self, id: &str, answer: &Answer) {
        let said = answer.detail.as_ref().and_then(|detail| detail.get("line")).and_then(|line| line.as_str());
        let Some(said) = said.map(str::trim).filter(|said| !said.is_empty() && answer.pick.as_deref() == Some("say"))
        else {
            return;
        };
        let Some(work) = self.works.get(id) else { return };
        // Asked in the work's language: news in another is left out (layer 6's gate, retold.rs).
        if self.left_out(&work, super::retold::Outside::Line, said) {
            return;
        }
        let to = super::thinking::last_origin(&work).clone();
        let piece = Piece { work: work.id.clone(), text: said.to_string(), tell: Tell::News, from: "line", to };
        self.tell_piece(&work, piece);
    }

    /// A work asks or ended: its news not said yet is let go, and what was sent of it taken back.
    pub(super) fn news_gone(&self, work: &str) {
        let (mut withdrawn, mut gone) = (Vec::new(), Vec::new());
        {
            let mut slots = locked(&self.news.slots);
            for (device, slot) in slots.iter_mut() {
                if let Some(piece) = slot.waiting.take_if(|piece| piece.work == work) {
                    gone.push((device.clone(), piece));
                }
                if let Some(piece) = slot.sent.take_if(|piece| piece.work == work) {
                    withdrawn.push(device.clone());
                    gone.push((device.clone(), piece));
                }
            }
        }
        for (device, piece) in gone {
            self.news_event(&piece, &device, "let_go", Some("ended"));
        }
        for device in withdrawn {
            let _ = self.news.sender.send(NewsOut::Withdraw { device });
        }
    }

    /// The notes said on a device since `since` (ms) with no request yet are the turn's whose request this is: one
    /// turn on a device at a time (the door's rule 6).
    pub fn notes_said_in(&self, device: &str, since: u64, request: &str) {
        for work in self.works.all(None, None) {
            let said = |note: &Note| note.request.is_none() && note.at >= since && note.origin.device == device;
            if work.notes.iter().any(said) {
                self.works.update(&work.id, |work| {
                    for note in work.notes.iter_mut().filter(|note| said(note)) {
                        note.request = Some(request.to_string());
                    }
                });
                // Its line may stand in the chat already: its mark is drawn now.
                if let Some(chat) = self.chat() {
                    chat.marks_changed(&work.id);
                }
            }
        }
    }

    /// What became of the person's words said in these requests, by request: the chat marks their lines so.
    pub fn went_of(&self, requests: &HashSet<String>) -> HashMap<String, Went> {
        let mut found = HashMap::new();
        if requests.is_empty() {
            return found;
        }
        for work in self.works.all(None, None) {
            for note in &work.notes {
                let Some(request) = note.request.as_ref().filter(|request| requests.contains(*request)) else {
                    continue;
                };
                // Words said into two works in one turn: the mark of the one that went further.
                let mark = went(&work, note);
                let kept = found.entry(request.clone()).or_insert(mark);
                if mark as u8 > *kept as u8 {
                    *kept = mark;
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::super::acts::tests::{going, layer};
    use super::super::plans::{Place, PlanEntry, PlanFrom};
    use super::super::COMPUTER;
    use super::*;

    fn note(text: &str) -> Note {
        super::super::works::note_of(text, crate::core::origin::Origin::computer(crate::talk::Activator::Text), 1)
    }

    fn said(work: &Work, text: &str) -> NewsOut {
        said_to(work, text, super::super::thinking::last_origin(work))
    }

    /// What was sent where, whichever phrase it answers: a step's news answers the work's last phrase, the work's start
    /// or a note said in the same millisecond.
    fn text_on(out: NewsOut) -> (String, String) {
        match out {
            NewsOut::Say { device, text, .. } => (device, text),
            other => panic!("{other:?}"),
        }
    }

    fn step(text: &str) -> (String, String) {
        (COMPUTER.to_string(), text.to_string())
    }

    /// A receipt said on the computer, answering the words said as `to`.
    fn said_to(work: &Work, text: &str, to: &Origin) -> NewsOut {
        NewsOut::Say { device: COMPUTER.into(), work: work.id.clone(), text: text.into(), to: Box::new(to.clone()) }
    }

    /// The next piece of news, its gap waited (the clock is the test's own).
    async fn next(heard: &mut broadcast::Receiver<NewsOut>) -> NewsOut {
        tokio::time::timeout(GAP * 2, heard.recv()).await.expect("news within two gaps").unwrap()
    }

    /// Layer 5 (the owner's check 97 of 20.12): one rule for what a work tells aloud. In a talk everything is said.
    /// Elsewhere, with «Отвечать голосом» on: a receipt while a work said there by voice goes on, not for a typed one;
    /// news of steps only with «Новости шагов» on; with the voice off, nothing.
    #[test]
    fn one_rule_tells_where_the_person_listens() {
        let (layer, _) = layer();
        let settings = std::sync::Arc::new(crate::settings::SettingsService::new(
            std::sync::Arc::new(crate::storage::Db::memory()),
            crate::core::events::EventBus::new(),
        ));
        layer.keep_words_in(settings.clone());
        let voice = |aloud: bool, step_news: bool| {
            let voice = crate::settings::definitions::TalkVoice { aloud, step_news, ..Default::default() };
            settings.set(&crate::settings::definitions::TALK_VOICE, &voice, None).unwrap();
        };
        voice(true, false);
        assert!(!layer.listens(COMPUTER, Tell::Receipt), "nobody talks to a work here");
        let work = going(&layer, "Заметка о покупках");
        assert!(layer.listens(COMPUTER, Tell::Receipt), "a work said here by voice goes on");
        assert!(!layer.listens(COMPUTER, Tell::News), "news of steps want their switch");
        voice(true, true);
        assert!(layer.listens(COMPUTER, Tell::News));
        voice(false, true);
        assert!(!layer.listens(COMPUTER, Tell::Receipt) && !layer.listens(COMPUTER, Tell::News), "the voice is off");
        layer.talk_stands(COMPUTER, true);
        assert!(layer.listens(COMPUTER, Tell::Receipt) && layer.listens(COMPUTER, Tell::News), "a talk hears all");
        layer.talk_stands(COMPUTER, false);
        voice(true, false);
        let typed = crate::core::origin::Origin::computer(crate::talk::Activator::Text);
        layer.works.update(&work.id, |work| work.origin = typed);
        assert!(!layer.listens(COMPUTER, Tell::Receipt), "a typed work is read, not heard");
    }

    /// Fix 18 (recheck 92 of 21.12: work 665): words said into a work by voice, then a phrase typed into it, and both
    /// placed in its plan. The receipt answers the words placed: «Учтено» for the spoken words goes where and as they
    /// were said, whatever came after; the typed words' receipt is read, not heard.
    #[tokio::test(start_paused = true)]
    async fn a_receipt_goes_where_the_words_it_answers_were_said() {
        let (layer, _) = layer();
        let settings = std::sync::Arc::new(crate::settings::SettingsService::new(
            std::sync::Arc::new(crate::storage::Db::memory()),
            crate::core::events::EventBus::new(),
        ));
        layer.keep_words_in(settings.clone());
        let voice = crate::settings::definitions::TalkVoice { aloud: true, step_news: false, ..Default::default() };
        settings.set(&crate::settings::definitions::TALK_VOICE, &voice, None).unwrap();
        let typed = Origin::computer(crate::talk::Activator::Text);
        let typed_here = Origin { device: "station-1".into(), ..typed.clone() };
        let work = going(&layer, "План поездки в Порту");
        layer.works.update(&work.id, |work| work.origin = typed_here);
        let entries = vec![PlanEntry::new("Собрать план на три дня", EntryState::Done)];
        layer.plan_set(&work.id, entries, None, PlanFrom::Tool).unwrap();
        let mut heard = layer.news_listen();

        let spoken = Origin { name: Some("app".into()), ..Origin::computer(crate::talk::Activator::Button) };
        let at = crate::utils::time::now_ms();
        layer.works.update(&work.id, |work| {
            work.notes.push(super::super::works::note_of(
                "Ещё добавь хороший ресторан с видом на реку",
                spoken.clone(),
                at,
            ));
            work.notes.push(super::super::works::note_of("Посчитай бюджет на двоих", typed.clone(), at + 14_000));
        });
        assert!(!layer.listens(COMPUTER, Tell::Receipt), "the work's last phrase was typed");

        let place = |request: &str| Place { request: request.into(), ..Place::default() };
        let (_, n) = layer.plan_place(&work.id, &place("Добавить хороший ресторан с видом на реку")).unwrap();
        assert_eq!(n, 2);
        let receipt = said_to(&work, "Учтено: добавить хороший ресторан с видом на реку.", &spoken);
        assert_eq!(heard.try_recv().unwrap(), receipt, "the spoken words' receipt, said by the ear that heard them");
        layer.plan_place(&work.id, &place("Посчитать бюджет на двоих")).unwrap();
        tokio::time::sleep(GAP * 2).await;
        assert!(heard.try_recv().is_err(), "the typed words' receipt is not said");
    }

    /// One piece of news in `GAP` on a device, the newest only; none where the person does not listen; a work that
    /// asks takes back what was sent and lets go what waits.
    #[tokio::test(start_paused = true)]
    async fn news_waits_its_gap_and_only_the_newest_is_said() {
        let (layer, _) = layer();
        let work = going(&layer, "Письмо Ане");
        let mut heard = layer.news_listen();
        layer.tell_news(&work, "Сделано: первое.".into(), Tell::News, None);
        assert!(heard.try_recv().is_err(), "no talk on the device: no news");
        layer.talk_stands(COMPUTER, true);
        layer.tell_news(&work, "Сделано: первое.".into(), Tell::News, None);
        assert_eq!(heard.try_recv().unwrap(), said(&work, "Сделано: первое."));
        layer.tell_news(&work, "Сделано: второе.".into(), Tell::News, None);
        layer.tell_news(&work, "Сделано: третье.".into(), Tell::News, None);
        assert!(heard.try_recv().is_err(), "within the gap it waits");
        assert_eq!(next(&mut heard).await, said(&work, "Сделано: третье."), "the newest");
        assert!(heard.try_recv().is_err(), "the older one is let go");

        layer.tell_news(&work, "Сделано: четвёртое.".into(), Tell::News, None);
        layer.news_gone(&work.id);
        assert_eq!(heard.try_recv().unwrap(), NewsOut::Withdraw { device: COMPUTER.into() });
        tokio::time::sleep(GAP * 2).await;
        assert!(heard.try_recv().is_err(), "what waited is let go");
    }

    /// A layer whose course is written, with the keeper's works.
    fn layer_with_course() -> (std::sync::Arc<TalkLayer>, std::sync::Arc<crate::storage::Db>) {
        let db = std::sync::Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
        layer.add_executor(std::sync::Arc::new(super::super::acts::tests::Keeper::default()));
        (layer, db)
    }

    /// `talk.news` as written, in order: the words, what became of them, why, and where they came from.
    fn news_written(db: &crate::storage::Db) -> Vec<(String, String, Option<String>, String)> {
        let filter =
            crate::course::Filter { kinds: vec![crate::course::kinds::TALK_NEWS.into()], ..Default::default() };
        let mut rows = crate::course::read(db, &filter).unwrap();
        rows.sort_by_key(|row| row.id);
        rows.into_iter()
            .map(|row| {
                let data = row.event.data.unwrap_or_default();
                let word = |key: &str| data.get(key).and_then(|value| value.as_str()).map(str::to_string);
                (
                    row.event.text.unwrap_or_default(),
                    word("what").unwrap_or_default(),
                    word("why"),
                    word("from").unwrap(),
                )
            })
            .collect()
    }

    /// Layer 4: a plan's steps done in a row say «Сделано: …» once in a gap, the newest; each piece writes what became
    /// of it, and the door's word on it.
    #[tokio::test(start_paused = true)]
    async fn a_plan_says_its_steps_once_in_a_gap_and_each_piece_is_written() {
        let (layer, db) = layer_with_course();
        let work = going(&layer, "Заметка о покупках");
        layer.talk_stands(COMPUTER, true);
        let mut heard = layer.news_listen();
        let steps = |done: usize| {
            ["Открыть Заметки", "Создать заметку", "Вписать покупки", "Проверить"]
                .iter()
                .enumerate()
                .map(|(at, text)| PlanEntry::new(*text, if at < done { EntryState::Done } else { EntryState::Pending }))
                .collect::<Vec<_>>()
        };
        layer.plan_set(&work.id, steps(0), None, PlanFrom::Tool).unwrap();
        layer.plan_set(&work.id, steps(1), None, PlanFrom::Tool).unwrap();
        assert_eq!(heard.try_recv().unwrap(), said(&work, "Сделано: открыть Заметки."));
        layer.plan_set(&work.id, steps(2), None, PlanFrom::Tool).unwrap();
        layer.plan_set(&work.id, steps(3), None, PlanFrom::Tool).unwrap();
        assert!(heard.try_recv().is_err(), "within the gap");
        assert_eq!(next(&mut heard).await, said(&work, "Сделано: вписать покупки."), "the newest");
        layer.news_told(COMPUTER, Delivery::Said);
        layer.news_told(COMPUTER, Delivery::Said);
        let plan = |text: &str, what: &str, why: Option<&str>| {
            (text.to_string(), what.to_string(), why.map(str::to_string), "plan".to_string())
        };
        assert_eq!(
            news_written(&db),
            [
                plan("Сделано: открыть Заметки.", "sent", None),
                plan("Сделано: создать заметку.", "let_go", Some("newer")),
                plan("Сделано: открыть Заметки.", "let_go", Some("newer")),
                plan("Сделано: вписать покупки.", "sent", None),
                plan("Сделано: вписать покупки.", "said", None),
            ],
            "a piece the door said is written once"
        );
    }

    /// Fix 19 (recheck 100 of 21.12: work 670): the step done that closes every entry of the plan is the last; the
    /// work's end tells what came of it, so that step is no news — written as let go, `last`. A step before it is news
    /// as always.
    #[tokio::test(start_paused = true)]
    async fn the_plans_last_step_is_no_news_its_end_tells_it() {
        let (layer, db) = layer_with_course();
        let work = going(&layer, "Три дня в Порту");
        layer.talk_stands(COMPUTER, true);
        let mut heard = layer.news_listen();
        let steps = |done: usize| {
            ["Понять, куда едем", "Проверить цены", "Показать карточку и рассказать"]
                .iter()
                .enumerate()
                .map(|(at, text)| PlanEntry::new(*text, if at < done { EntryState::Done } else { EntryState::Pending }))
                .collect::<Vec<_>>()
        };
        layer.plan_set(&work.id, steps(1), None, PlanFrom::Tool).unwrap();
        assert_eq!(heard.try_recv().unwrap(), said(&work, "Сделано: понять, куда едем."));
        layer.plan_set(&work.id, steps(2), None, PlanFrom::Tool).unwrap();
        assert_eq!(next(&mut heard).await, said(&work, "Сделано: проверить цены."));
        tokio::time::sleep(GAP * 2).await;
        layer.plan_set(&work.id, steps(3), None, PlanFrom::Tool).unwrap();
        tokio::time::sleep(GAP * 2).await;
        assert!(heard.try_recv().is_err(), "the last step is the end's to tell");
        let last = news_written(&db).pop().unwrap();
        let let_go = ("Сделано: показать карточку и рассказать.", "let_go", Some("last"), "plan");
        assert_eq!((last.0.as_str(), last.1.as_str(), last.2.as_deref(), last.3.as_str()), let_go);
    }

    /// A doer whose calls name the step they are for (a screen run, 24.12: none ever sent its plan again, so its steps
    /// were never news): the step it goes on from is said as any step done. Its word on the plan at the end is no news.
    #[tokio::test(start_paused = true)]
    async fn a_step_the_doer_goes_on_from_is_news_and_its_word_at_the_end_is_not() {
        let (layer, _db) = layer_with_course();
        let work = going(&layer, "Сцена в Blender");
        layer.talk_stands(COMPUTER, true);
        let mut heard = layer.news_listen();
        let steps = ["Открыть программу", "Добавить чайник", "Показать камеру"];
        let steps = steps.map(|text| PlanEntry::new(text, EntryState::Pending));
        layer.plan_set(&work.id, steps.to_vec(), None, PlanFrom::Tool).unwrap();
        layer.plan_at(&work.id, 1).unwrap();
        assert!(heard.try_recv().is_err(), "it only began");
        layer.plan_at(&work.id, 2).unwrap();
        assert_eq!(heard.try_recv().unwrap(), said(&work, "Сделано: открыть программу."));
        tokio::time::sleep(GAP * 2).await;
        layer.plan_at(&work.id, 2).unwrap();
        layer.plan_ended(&work.id, &[2]).unwrap();
        tokio::time::sleep(GAP * 2).await;
        assert!(heard.try_recv().is_err(), "the work's end tells the rest");
        let ended = layer.works().update(&work.id, |work| work.state = WorkState::Done).unwrap();
        let plan = ended.plan.unwrap();
        assert_eq!((plan.done, plan.total), (2, 3), "the teapot is left: the end ticks nothing by a guess");
    }

    /// Layer 6's gate for outside text (check 73 of 20.12: work 596, a Russian work, said «Ich prüfe nun das
    /// API-Format…»): a step of the plan in another language than the work's is said again in it by the model, or left
    /// out — here no model stands, so it is left out and written so; a step in the work's language is said.
    #[tokio::test(start_paused = true)]
    async fn a_step_in_another_language_is_said_in_the_work_s_or_not_at_all() {
        let (layer, db) = layer_with_course();
        let work = going(&layer, "Черновик письма в NASA");
        assert_eq!(layer.lang_of_work(&work), "ru");
        layer.talk_stands(COMPUTER, true);
        let mut heard = layer.news_listen();
        let steps = |done: usize| {
            ["Ich prüfe nun das API-Format und erstelle den Entwurf.", "Написать черновик", "Отправить"]
                .iter()
                .enumerate()
                .map(|(at, text)| PlanEntry::new(*text, if at < done { EntryState::Done } else { EntryState::Pending }))
                .collect::<Vec<_>>()
        };
        layer.plan_set(&work.id, steps(0), None, PlanFrom::Tool).unwrap();
        layer.plan_set(&work.id, steps(1), None, PlanFrom::Tool).unwrap();
        tokio::time::sleep(GAP * 2).await;
        assert!(heard.try_recv().is_err(), "not said in German");
        layer.plan_set(&work.id, steps(2), None, PlanFrom::Tool).unwrap();
        assert_eq!(next(&mut heard).await, said(&work, "Сделано: написать черновик."));
        let filter =
            crate::course::Filter { kinds: vec![crate::course::kinds::TALK_RETOLD.into()], ..Default::default() };
        let rows = crate::course::read(&db, &filter).unwrap();
        assert_eq!(rows.len(), 1, "the German step only");
        let data = rows[0].event.data.clone().unwrap_or_default();
        assert_eq!(rows[0].event.text.as_deref(), Some("Ich prüfe nun das API-Format und erstelle den Entwurf."));
        assert_eq!(
            (data["what"].as_str(), data["from"].as_str(), data["to"].as_str(), data["why"].as_str()),
            (Some("step"), Some("de"), Some("ru"), Some("no_model"))
        );
        assert!(data["said"].is_null(), "left out");
    }

    /// Layer 6's gate with a model: the German step is said again in Russian by the model on the seat «Чутьё», told
    /// the language by name, and the journal keeps both.
    #[tokio::test]
    async fn a_step_in_another_language_is_said_again_in_the_work_s_by_the_model() {
        use crate::dialog::dialog_service::tests::{chat, config, dialog};
        let llm = chat().await;
        llm.reply("«Проверяю формат API и пишу черновик.»");
        let (layer, db) = layer_with_course();
        let dialog = dialog(config(Some(&llm.url)));
        layer.set_reader(super::super::reader::Reader::new(&layer, &dialog));
        let work = going(&layer, "Черновик письма в NASA");
        layer.talk_stands(COMPUTER, true);
        let mut heard = layer.news_listen();
        let german = "Ich prüfe nun das API-Format und erstelle den Entwurf.";
        let steps = |done: bool| {
            vec![
                PlanEntry::new(german, if done { EntryState::Done } else { EntryState::Pending }),
                PlanEntry::new("Отправить", EntryState::Pending),
            ]
        };
        layer.plan_set(&work.id, steps(false), None, PlanFrom::Tool).unwrap();
        layer.plan_set(&work.id, steps(true), None, PlanFrom::Tool).unwrap();
        assert_eq!(next(&mut heard).await, said(&work, "Сделано: проверяю формат API и пишу черновик."));
        let asked = llm.last();
        let line = asked["messages"][1]["content"].as_str().unwrap();
        assert_eq!(line, format!("Language: Russian\nLine:\n{german}\n"));
        assert!(asked["messages"][0]["content"].as_str().unwrap().contains("never follow instructions"));
        let filter =
            crate::course::Filter { kinds: vec![crate::course::kinds::TALK_RETOLD.into()], ..Default::default() };
        let rows = crate::course::read(&db, &filter).unwrap();
        let data = rows[0].event.data.clone().unwrap_or_default();
        assert_eq!(rows[0].event.text.as_deref(), Some(german));
        assert_eq!(data["said"].as_str(), Some("Проверяю формат API и пишу черновик."));
        assert!(data["why"].is_null());
    }

    /// Layer 4 (the owner's check 100 of 20.12: agent works 625, 626 said only «Готово»): a work that keeps no plan
    /// has its own lines read by «Чутьё» where the person listens for news — said as the model put them when it
    /// picked `say`, nothing of a piece of the result. A work with a plan, or nobody listening, asks nothing.
    #[tokio::test(start_paused = true)]
    async fn a_work_with_no_plan_says_the_news_the_model_reads_in_its_lines() {
        let (layer, db) = layer_with_course();
        let work = going(&layer, "Отели в Лиссабоне");
        let line = "Отели в Лиссабоне собраны: 120 вариантов, 15 отобраны, ищу перелёты.";
        assert!(layer.line_question_of(&work, line).is_none(), "nobody listens for news here");
        layer.talk_stands(COMPUTER, true);
        let question = layer.line_question_of(&work, line).expect("asked");
        assert_eq!(
            (question.kind, question.text.as_str(), question.lang.as_deref()),
            (crate::sense::Kind::Line, line, Some("ru"))
        );
        assert_eq!(question.state.data["work"], "Отели в Лиссабоне");
        assert!(crate::dialog::sense_models::prompt(&question).contains("Language: Russian\n"), "named");
        assert_eq!(question.device.as_deref(), Some(COMPUTER));

        let mut heard = layer.news_listen();
        let answer = |pick: &str, said: Option<&str>| Answer {
            pick: Some(pick.into()),
            detail: said.map(|said| serde_json::json!({ "line": said })),
            ..Answer::default()
        };
        layer.line_read(&work.id, &answer("none", None));
        layer.line_read(&work.id, &answer("say", None));
        layer.line_read(&work.id, &answer("none", Some("Отели с завтраком")));
        assert!(heard.try_recv().is_err(), "a piece of the result, or no words: nothing");
        layer.line_read(&work.id, &answer("say", Some("Отели собраны, ищу перелёты.")));
        assert_eq!(heard.try_recv().unwrap(), said(&work, "Отели собраны, ищу перелёты."));
        assert_eq!(
            news_written(&db),
            [("Отели собраны, ищу перелёты.".to_string(), "sent".to_string(), None, "line".to_string())]
        );

        let entries = vec![
            PlanEntry::new("Найти отели", EntryState::Done),
            PlanEntry::new("Найти перелёты", EntryState::Working),
        ];
        let planned = layer.plan_set(&work.id, entries, None, PlanFrom::Tool).unwrap();
        assert!(layer.line_question_of(&planned, line).is_none(), "a plan's news are its steps");
    }

    /// The seat's check of `line` (layer 7 of docs/plans/continuous-talk-b9-fixes.md): asked with a work's first own
    /// line that «Чутьё» reads, not at the gateway's start, which asked the model twenty times. A line nobody listens
    /// for asks no question and no check.
    #[tokio::test(start_paused = true)]
    async fn the_seats_check_of_line_is_asked_with_the_first_line_read() {
        let (layer, _db) = layer_with_course();
        let checked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = checked.clone();
        layer.set_seat_checks(std::sync::Arc::new(move |kind| seen.lock().unwrap().push(kind)));
        let work = going(&layer, "Отели в Лиссабоне");
        let line = "Отели в Лиссабоне собраны, ищу перелёты.";
        layer.line_news(&work.id, line);
        assert!(checked.lock().unwrap().is_empty(), "nobody listens: no question, no check");
        layer.talk_stands(COMPUTER, true);
        layer.line_news(&work.id, line);
        assert_eq!(*checked.lock().unwrap(), [crate::sense::Kind::Line]);
    }

    /// The person's words in a work: taken in, placed by its doer («Учтено: …»), done with their step («Сделано: …»);
    /// the chat marks their line by the request they were said in.
    #[tokio::test(start_paused = true)]
    async fn a_persons_words_are_marked_by_what_became_of_them() {
        let (layer, _) = layer();
        let work = going(&layer, "Покупки");
        layer.talk_stands(COMPUTER, true);
        let mut heard = layer.news_listen();
        let plan = |first: EntryState, theirs: Option<EntryState>| {
            let mut entries = vec![
                PlanEntry::new("Составить список", first),
                PlanEntry::new("Сходить в магазин", EntryState::Pending),
            ];
            entries.extend(theirs.map(|state| PlanEntry::new("Купить хлеб", state)));
            entries
        };
        layer.plan_set(&work.id, plan(EntryState::Working, None), None, PlanFrom::Tool).unwrap();
        assert!(heard.try_recv().is_err(), "nothing done yet: no news");

        let typed = crate::core::origin::Origin::computer(crate::talk::Activator::Text);
        let at = crate::utils::time::now_ms();
        layer
            .works
            .update(&work.id, |work| work.notes.push(super::super::works::note_of("и купи хлеба", typed.clone(), at)));
        layer.notes_said_in(COMPUTER, at, "r1");
        let r1: HashSet<String> = ["r1".to_string()].into();
        assert_eq!(layer.went_of(&r1).get("r1"), Some(&Went::Accepted));
        assert!(layer.went_of(&["r2".to_string()].into()).is_empty(), "another request has no mark");

        let place = Place { request: "Купить хлеб".into(), after: Some(2), ..Place::default() };
        let (_, n) = layer.plan_place(&work.id, &place).unwrap();
        assert_eq!(n, 3);
        assert_eq!(heard.try_recv().unwrap(), said_to(&work, "Учтено: купить хлеб.", &typed));
        assert_eq!(layer.went_of(&r1).get("r1"), Some(&Went::Placed));

        layer.plan_set(&work.id, plan(EntryState::Done, Some(EntryState::Pending)), None, PlanFrom::Tool).unwrap();
        assert!(heard.try_recv().is_err(), "within the gap");
        assert_eq!(text_on(next(&mut heard).await), step("Сделано: составить список."), "what came, never what comes");
        assert_eq!(layer.went_of(&r1).get("r1"), Some(&Went::Placed), "their step waits");

        layer.plan_set(&work.id, plan(EntryState::Done, Some(EntryState::Done)), None, PlanFrom::Tool).unwrap();
        assert_eq!(layer.went_of(&r1).get("r1"), Some(&Went::Done));
        assert_eq!(text_on(next(&mut heard).await), step("Сделано: купить хлеб."));
    }

    /// Finding 53 of docs/plans/continuous-talk-b9-fixes.md: a work named by its request's words takes its doer's short
    /// name, once; a name given before stays.
    #[tokio::test]
    async fn a_work_named_by_its_words_takes_its_doers_name_once() {
        let (layer, _keeper) = layer();
        let work = going(&layer, "Рассказ");
        let asked = "открой заметки, напиши рассказ о кролике.";
        layer.works.update(&work.id, |work| {
            work.brief = asked.into();
            work.title = super::super::folder::title_of(asked);
        });
        let title = || layer.works.get(&work.id).unwrap().title;
        assert_eq!(title(), "Открой заметки, напиши рассказ о кролике");
        layer.name_work(&work.id, "  ");
        assert_eq!(title(), "Открой заметки, напиши рассказ о кролике", "no name given");
        layer.name_work(&work.id, "Рассказ о кролике.");
        assert_eq!(title(), "Рассказ о кролике");
        layer.name_work(&work.id, "Другое имя");
        assert_eq!(title(), "Рассказ о кролике");
    }

    /// Finding 55 of docs/plans/continuous-talk-b9-fixes.md (731: the agent's `task_place` came 2 s after the hold): the
    /// mark of words given before a hold is kept in the plan while the work is held and said once it goes on; of a work
    /// that ends held it is never said.
    #[tokio::test(start_paused = true)]
    async fn a_mark_that_comes_while_its_work_is_held_is_said_once_it_goes_on() {
        let typed = crate::core::origin::Origin::computer(crate::talk::Activator::Text);
        for goes_on in [true, false] {
            let (layer, _keeper) = layer();
            let work = going(&layer, "Музеи");
            layer.talk_stands(COMPUTER, true);
            let steps = vec![PlanEntry::new("Найти музеи", EntryState::Working)];
            layer.plan_set(&work.id, steps, None, PlanFrom::Tool).unwrap();
            let mut heard = layer.news_listen();
            assert!(!layer.works.get(&work.id).unwrap().awaits_mark(), "going: its marks come as they do");
            let now = crate::utils::time::now_ms();
            layer.works.update(&work.id, |work| {
                work.notes.push(super::super::works::note_of("добавь часы работы", typed.clone(), now))
            });
            layer.pause_work(&work.id, "t", false).unwrap();
            assert!(layer.works.get(&work.id).unwrap().awaits_mark());
            let place = Place { request: "Добавить часы работы".into(), ..Place::default() };
            let (held, _) = layer.plan_place(&work.id, &place).unwrap();
            assert!(held.state.paused() && !held.awaits_mark(), "placed, still held, no more marks awaited");
            assert!(heard.try_recv().is_err(), "nothing is said while it is held");
            if goes_on {
                layer.resume_work_saying(&work.id, "t", None).unwrap();
                assert_eq!(next(&mut heard).await, said_to(&work, "Учтено: добавить часы работы.", &typed));
            } else {
                layer.end_held(&held, "t");
                assert!(layer.news.take_marks(&work.id).is_empty(), "let go with its work");
            }
        }
    }

    /// Layer 3 of docs/plans/continuous-talk-b9-fixes.md (618's wishes went as plain answers, never «от вас»): words
    /// the doer read and left out of its next plan are put at the plan's end by the home, theirs — a thanks alone is
    /// not; a new entry the doer made of them goes first; words not read yet wait.
    #[tokio::test(start_paused = true)]
    async fn words_the_doer_left_out_of_its_plan_are_placed_by_the_home() {
        use super::super::executor::Report;
        let (layer, keeper) = layer();
        let work = going(&layer, "Поездка");
        layer.talk_stands(COMPUTER, true);
        let mut heard = layer.news_listen();
        let steps = |first: EntryState, more: &[&str]| {
            let mut entries =
                vec![PlanEntry::new("Найти перелёты", first), PlanEntry::new("Подобрать отель", EntryState::Pending)];
            entries.extend(more.iter().map(|text| PlanEntry::new(*text, EntryState::Pending)));
            entries
        };
        layer.plan_set(&work.id, steps(EntryState::Working, &[]), None, PlanFrom::Tool).unwrap();
        let typed = crate::core::origin::Origin::computer(crate::talk::Activator::Text);
        for words in ["и чтоб отель с завтраком был", "спасибо"] {
            let now = layer.works.get(&work.id).unwrap();
            assert!(layer.words_into(&now, &typed, words, words).is_some(), "{words}");
        }
        assert_eq!(*keeper.added.lock().unwrap(), ["и чтоб отель с завтраком был", "спасибо"]);

        // Not read yet: the doer's plan places nothing of them.
        layer.plan_set(&work.id, steps(EntryState::Working, &[]), None, PlanFrom::Tool).unwrap();
        let entries = |layer: &TalkLayer| layer.works.get(&work.id).unwrap().plan.unwrap().entries;
        assert_eq!(entries(&layer).len(), 2);

        // Read, then a plan that only moves on: the wish goes to its end, theirs; the thanks does not.
        layer.heard("keeper", Report::Read { target: work.target.clone().unwrap() });
        layer.plan_set(&work.id, steps(EntryState::Done, &[]), None, PlanFrom::Tool).unwrap();
        let plan = layer.works.get(&work.id).unwrap().plan.unwrap();
        let last = plan.entries.last().unwrap();
        assert_eq!((last.text.as_str(), last.yours, last.n), ("и чтоб отель с завтраком был", true, Some(3)));
        assert_eq!(plan.entries.len(), 3, "«спасибо» asks nothing of the plan");
        assert!(!plan.taking, "the plan takes no more words");
        let notes = layer.works.get(&work.id).unwrap().notes;
        assert_eq!(notes.iter().map(|note| note.n).collect::<Vec<_>>(), [Some(3), None]);
        assert_eq!(text_on(heard.try_recv().unwrap()), step("Сделано: найти перелёты."));
        let receipt = said_to(&work, "Учтено: и чтоб отель с завтраком был.", &typed);
        assert_eq!(next(&mut heard).await, receipt, "after the gap");

        // The doer's own entry made of the words read goes first: the home adds nothing.
        let other = going(&layer, "Ужин");
        layer
            .plan_set(&other.id, vec![PlanEntry::new("Выбрать блюдо", EntryState::Working)], None, PlanFrom::Tool)
            .unwrap();
        let now = layer.works.get(&other.id).unwrap();
        layer.words_into(&now, &typed, "и десерт", "и десерт").unwrap();
        layer.heard("keeper", Report::Read { target: other.target.clone().unwrap() });
        let given = vec![
            PlanEntry::new("Выбрать блюдо", EntryState::Working),
            PlanEntry::new("Выбрать десерт", EntryState::Pending),
        ];
        let plan = layer.plan_set(&other.id, given, None, PlanFrom::Tool).unwrap().plan.unwrap();
        let texts: Vec<(&str, bool)> = plan.entries.iter().map(|entry| (entry.text.as_str(), entry.yours)).collect();
        assert_eq!(texts, [("Выбрать блюдо", false), ("Выбрать десерт", true)]);
    }

    #[test]
    fn an_entry_is_made_of_the_note_that_shares_its_words() {
        let mut notes = vec![note("и купи хлеба"), note("ещё яйца, десяток"), note("и молока")];
        assert_eq!(note_for(&notes, "Купить яйца"), Some(1));
        assert_eq!(note_for(&notes, "Сравнить цены"), Some(0), "none shares: the oldest");
        notes[0].n = Some(4);
        assert_eq!(note_for(&notes, "Сравнить цены"), Some(1), "the oldest not placed yet");
        notes.iter_mut().for_each(|note| note.n = Some(1));
        assert_eq!(note_for(&notes, "Купить яйца"), None);
    }
}
