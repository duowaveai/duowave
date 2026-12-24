//! The one hand-over (docs/plans/agent-first.md, §3): the one place that gives a phrase to the home's agent. «Чутьё»'s
//! `agent`, the face's `to_agent`, an agent's name and the background's Picker all call it.
//!
//! - It picks the home's agent (§4): the first ready in «Кто берёт задачи», the agent named, or the project's leader.
//! - It begins the work with the phrase (`begin_anywhere`): the passport and the note of an agent away go with it there.
//! - It gives the line to say, from the talk pack in the phrase's language, with no gender: «Передаю агенту.», or,
//!   past the first agent away, «Основной агент сейчас недоступен. Передаю простому агенту.».
//! - It writes `route` (rule 4): who took the task and why (`first`, `named`, `leader` — the project's leader,
//!   docs/plans/projects-board.md §7; `away` is written by `begin_anywhere`).
//! - It keeps the phrase while the work goes, for the two buttons under it (decision 9): «Ответить быстро» stops the
//!   work and gives the phrase to the face as `self`; «Отменить» stops the work, and nothing answers.

use std::collections::HashMap;
use std::sync::Mutex;

use duowave_base::course;

use super::address::More;
use super::due;
use super::systems::Begin;
use super::work_tools::Refusal;
use super::works::{Asked, End, Work, WorkResult, SHOWS};
use super::{pack, Origin, TalkLayer};
use crate::utils::time::now_ms;

/// How long a hand-over keeps its phrase for «Ответить быстро»: the buttons stand under a fresh hand-over only.
pub const KEPT_MS: u64 = super::windows::HANDOVER_KEPT;
/// How long a phrase given back stays `self` for its next turn: the panel sends it again at once.
const BACK_MS: u64 = 2 * 60_000;

/// Why a task goes to an agent, as `route` writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// «Чутьё» said `agent`.
    Sense,
    /// The face gave it away (`to_agent`): it had nothing to do it with.
    Face,
    /// The phrase named an agent («агент, …», a card's name).
    Named,
    /// A batch of the background (the inbox's Picker).
    Background,
    /// The person gave it by a tap: «Передать агенту» under a quick answer, «Сделать задачей», «Поручить задачу»
    /// (docs/plans/task-threads.md, sections 1, 4 and 10).
    Tap,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Sense => "sense",
            Why::Face => "face",
            Why::Named => "named",
            Why::Background => "background",
            Why::Tap => "tap",
        }
    }
}

/// A phrase given to an agent, kept while its buttons stand.
#[derive(Debug, Clone)]
pub struct Handover {
    pub text: String,
    pub origin: Origin,
    /// The journal's `ref` of the `agent` answer it came from: «Ответить быстро» and «Отменить» are written to it.
    pub about: Option<String>,
    pub at: u64,
}

/// What a phrase was said with, for one given to an agent later than it was said («Сделать задачей», «Передать агенту»)
/// or apart from any talk («Поручить задачу»): by then the device's last files and the talk may be of something else.
#[derive(Debug, Clone, Default)]
pub struct SaidWith {
    pub files: Vec<super::attach::ChatFile>,
    /// What was said in the chat before it, as its agent reads it.
    pub before: Option<String>,
}

/// What the hand-over did.
#[derive(Debug, Clone)]
pub struct Handed {
    pub work: Work,
    /// The line to say: «Передаю агенту.»
    pub said: String,
    /// The first agent was away: another took it.
    pub away: bool,
    /// A run began with it; false: the words went into a run there was.
    pub began: bool,
}

/// The hand-overs whose buttons still stand, and the phrases given back to the face.
#[derive(Default)]
pub struct Handovers {
    kept: Mutex<HashMap<String, Handover>>,
    /// A phrase given back by «Ответить быстро», when, and the work it was given to: its next turn is `self`. The panel
    /// sends it again from the computer whatever device heard it first, so the words alone find it.
    back: Mutex<Vec<(String, u64, String)>>,
    /// A phrase given back and sent again, and the request it became: the chat already has the person's line, so the
    /// request writes only the answer (no phrase twice).
    again: Mutex<Vec<(String, u64, Option<String>)>>,
    /// The device whose phrase was given back, when, and the work given back: its face answers that phrase itself,
    /// briefly — its picture says so and its toolbox has no works —, and the hand-over tool gives nothing away on it
    /// (the hand checks of 09.12, finding 8, and of 11.12, finding 14). The device's next phrase ends it.
    quick: Mutex<HashMap<String, (u64, String)>>,
    /// «Чутьё»'s word on a device's phrase it left to the face: the phrase is the face's (`self`, `think`), or «Чутьё»
    /// leaned to the agent under the bar. The face's picture says which (the hand check of 11.12, finding 13; the
    /// re-check, N43).
    judged: Mutex<HashMap<String, Judged>>,
    /// The works «Ответить быстро» stops, and when: their stop ends them given back (`End::Handback`), a quick answer,
    /// not a stop (the hand check of 11.12, finding 15).
    handing_back: Mutex<HashMap<String, u64>>,
}

/// «Чутьё»'s word on a phrase the face answers: the phrase, how sure, and which way it leaned.
#[derive(Debug, Clone, PartialEq)]
pub struct Judged {
    pub text: String,
    pub p: f32,
    pub lean: Lean,
}

/// Which way «Чутьё» leaned on a phrase it left to the face.
#[derive(Debug, Clone, PartialEq)]
pub enum Lean {
    /// `self` or `think`: the face answers it now. `corrections`: this home's phrases a person corrected to be answered
    /// so, as «Чутьё» read them over its rules (finding 17): a hand-over against them undoes the home's own answer.
    Face { corrections: Vec<String> },
    /// `agent` under the bar: the face keeps the phrase, and may hand it over after a tool that failed.
    Agent { bar: f32 },
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Handovers {
    fn keep(&self, work: &str, handover: Handover) {
        let mut kept = lock(&self.kept);
        let now = now_ms();
        kept.retain(|_, kept| now.saturating_sub(kept.at) < KEPT_MS);
        kept.insert(work.to_string(), handover);
    }

    /// The hand-over of a work, while its buttons stand.
    pub fn of(&self, work: &str) -> Option<Handover> {
        lock(&self.kept).get(work).filter(|kept| now_ms().saturating_sub(kept.at) < KEPT_MS).cloned()
    }

    fn take(&self, work: &str) -> Option<Handover> {
        lock(&self.kept).remove(work).filter(|kept| now_ms().saturating_sub(kept.at) < KEPT_MS)
    }

    fn give_back(&self, text: &str, work: &str) {
        let mut back = lock(&self.back);
        let now = now_ms();
        back.retain(|(_, at, _)| now.saturating_sub(*at) < BACK_MS);
        back.push((text.trim().to_string(), now, work.to_string()));
    }

    /// The phrase was given back by «Ответить быстро»: its turn is `self`, with no question. Taken once: the work it
    /// was given to.
    pub fn given_back(&self, text: &str) -> Option<String> {
        let mut back = lock(&self.back);
        let (text, now) = (text.trim(), now_ms());
        let found = back.iter().position(|(said, at, _)| said == text && now.saturating_sub(*at) < BACK_MS)?;
        let (_, _, work) = back.remove(found);
        let mut again = lock(&self.again);
        again.retain(|(_, at, _)| now.saturating_sub(*at) < BACK_MS);
        again.push((text.to_string(), now, None));
        Some(work)
    }

    /// Whether this request is a phrase given back and sent again: its person's line stands in the chat already. The
    /// first request of those words takes it; the same request asks again and gets the same answer.
    pub fn said_again(&self, text: &str, request: &str) -> bool {
        let mut again = lock(&self.again);
        let (text, now) = (text.trim(), now_ms());
        again.retain(|(_, at, _)| now.saturating_sub(*at) < BACK_MS);
        if again.iter().any(|(_, _, of)| of.as_deref() == Some(request)) {
            return true;
        }
        match again.iter_mut().find(|(said, _, of)| said == text && of.is_none()) {
            Some(found) => {
                found.2 = Some(request.to_string());
                true
            }
            None => false,
        }
    }
}

impl TalkLayer {
    /// The hand-over: the phrase to the home's agent, or to the agent named. Refused when the origin may not give
    /// tasks to agents, or no agent is there. `title`: the work's short name, when the face gave one (`work_start`'s
    /// `title`); none — the task's own words name it (`folder::title_of`).
    #[allow(clippy::too_many_arguments)]
    pub fn give_to_agent(
        &self,
        origin: Origin,
        task: &str,
        title: Option<&str>,
        named: Option<&str>,
        why: Why,
        about: Option<String>,
        asked: Asked,
    ) -> Result<Handed, Refusal> {
        self.give(origin, task, More { title, named, why, about, asked, said: None })
    }

    /// The hand-over with all that came with the words.
    pub fn give(&self, origin: Origin, task: &str, more: More<'_>) -> Result<Handed, Refusal> {
        let More { title, named, why, about, asked, said: with } = more;
        let said_in = pack::of(self.lang_of_origin(&origin));
        let words = &said_in.work.system;
        if let Some(refused) = self.may_not_give(&origin) {
            return Err(Refusal::Said(refused));
        }
        let executor = self.systems().ok_or_else(|| Refusal::Failed("no work systems".into()))?;
        let home = executor.home_agent();
        let mut asked = self.asked_fields(asked);
        // A task that goes on goes on with its own agent, while it is there; a project's leader takes its new tasks
        // (docs/plans/projects-board.md, §7), while it is there.
        let continued = asked.continues.as_deref().and_then(|id| self.works.get(id));
        let own = continued.filter(|_| named.is_none()).filter(|work| executor.takes_on(work));
        let own = own.and_then(|work| work.system);
        let leader = (named.is_none() && own.is_none()).then(|| self.project_leader(&origin)).flatten();
        let (system, how) = match (named, &own, &leader) {
            (Some(named), _, _) => (named.to_string(), "named"),
            (None, Some(own), _) => (own.clone(), "continues"),
            (None, None, Some(leader)) => (leader.clone(), "leader"),
            (None, None, None) => {
                let first = home.agent.as_ref().map(|agent| agent.id.clone());
                (first.ok_or_else(|| Refusal::Failed("no agent".into()))?, "first")
            }
        };
        let away = how == "first" && !home.skipped.is_empty();
        // The files of the message it was given from: their places, the agent reads them whole
        // (docs/plans/chat-attach.md, 3.4). And what its words may point at: the talk just before them. Nobody spoke
        // before a start of the agent's own.
        let SaidWith { files, before } = with.unwrap_or_else(|| SaidWith {
            files: self.files_for_work(&origin.device),
            before: (why != Why::Background).then(|| self.said_before(&origin)).flatten(),
        });
        let brief = super::attach::brief_with(task, &files, said_in);
        // The person's own phrase, as said (stage 1 of docs/plans/agent-first-decisions.md): «Чутьё» and a name hand
        // the phrase itself; the face hands its own brief, and the device's phrase is the person's.
        let said = match why {
            Why::Sense | Why::Named | Why::Tap => Some(task.trim().to_string()),
            Why::Face => self.works.phrase_now(&origin.device).or_else(|| Some(task.trim().to_string())),
            Why::Background => None,
        };
        // A project tied to a work folder (docs/plans/projects-board.md, §11): its tasks get that folder.
        if asked.folder.is_none() {
            asked.folder = self.project_work_folder(&origin);
        }
        // The face's time only as the person said it (due::said_in): one the model made up is let go, never waited for
        // (the hand check of 11.12, «найти фильм на вечер» waited a minute). A start of the agent's own has no phrase.
        if let Some(when) = asked.when.clone() {
            let phrase =
                self.works.phrase_now(&origin.device).or_else(|| said.clone()).filter(|_| why != Why::Background);
            if phrase.is_some_and(|phrase| !due::said_in(&when, &phrase)) {
                tracing::info!(target: "talk", "the face's time «{when}» is not in the phrase: let go");
                asked.when = None;
            }
        }
        // The time to do it (finding 25): the face's `when`, else a time the phrase says first («через минуту найди …»).
        let (now, zone) = (now_ms(), due::zone());
        let due =
            asked.when.as_deref().and_then(|when| due::due_of(when, now, zone)).map(|at| (at, "face")).or_else(|| {
                let phrase = said.as_deref().filter(|_| why != Why::Background)?;
                due::due_first(phrase, now, zone).map(|at| (at, "phrase"))
            });
        let title = title.map(str::trim).filter(|title| !title.is_empty());
        // A task of a phrase heard by ear: the agent is told its words may be misheard (the hand check of 11.12, V2).
        let ear = self.heard_from(&origin).filter(|_| why != Why::Background);
        let begin = Begin {
            title,
            to_home: named.is_none(),
            said: said.as_deref(),
            asked,
            due,
            heard: ear.as_deref(),
            before,
            ..Begin::default()
        };
        let work = self.begin_anywhere(origin.clone(), &system, &brief, begin)?;
        if !away {
            self.write_route(&work, &system, how, why);
        }
        // «Ответить быстро» gives back the person's phrase, not the brief (the hand check of 09.12, finding 8).
        let text = said.unwrap_or_else(|| task.trim().to_string());
        self.handovers.keep(&work.id, Handover { text, origin: origin.clone(), about, at: now_ms() });
        tracing::info!(target: "talk", "{}: handed over to {system} ({}), {}", work.id, why.as_str(), if away { "the first away" } else { "first" });
        let said = match work.due_at.filter(|_| work.state.queued()) {
            Some(due_at) => {
                let when = due::when_words(self.lang_of_work(&work), due_at, now_ms(), zone);
                pack::fill(words.handed_at, &[("when", &when)])
            }
            None if away => words.handed_away.to_string(),
            // Another run of its task goes: this one waits for its end.
            None if work.state.queued() => pack::fill(said_in.work.say.queued_next, &[("title", &work.title)]),
            None => words.handed.to_string(),
        };
        Ok(Handed { work, said, away, began: true })
    }

    /// The face's fields as the work keeps them: `show` one of `SHOWS`, `continues` a work there is (its id, from
    /// «[р3]» or «3»), `folder` the work folder's own name when one is found by the name said.
    fn asked_fields(&self, asked: Asked) -> Asked {
        let clean = |text: Option<String>| text.map(|text| text.trim().to_string()).filter(|text| !text.is_empty());
        let show = clean(asked.show).map(|show| show.to_lowercase()).filter(|show| SHOWS.contains(&show.as_str()));
        let continues = clean(asked.continues)
            .map(|id| id.chars().filter(char::is_ascii_digit).collect::<String>())
            .filter(|id| self.works.get(id).is_some());
        let folder = clean(asked.folder).map(|folder| self.folder_named(&folder).unwrap_or(folder));
        Asked { when: clean(asked.when), show, continues, folder }
    }

    /// The work folder of the project a work is given in (§11): its own name, as `asked.folder` keeps it. None — no
    /// project, no folder tied, or the folder gone.
    /// The agent or system that leads the project the phrase came in (§7): its id, when it takes a task now. A person
    /// as the leader leads nothing here: the home's agent does the work.
    pub fn project_leader(&self, origin: &Origin) -> Option<String> {
        let chat = self.chat()?;
        let thread = super::threads::thread(chat.db(), origin.thread.as_deref()?).ok().flatten()?;
        let leader = thread.leader.filter(|_| thread.kind == super::threads::ThreadKind::Project)?;
        let id = leader.strip_prefix("agent:").or_else(|| leader.strip_prefix("system:"))?;
        self.systems().filter(|systems| systems.takes_brief(id)).map(|_| id.to_string())
    }

    pub fn project_work_folder(&self, origin: &Origin) -> Option<String> {
        let chat = self.chat()?;
        let thread = super::threads::thread(chat.db(), origin.thread.as_deref()?).ok().flatten()?;
        let id = thread.work_folder.filter(|_| thread.kind == super::threads::ThreadKind::Project)?;
        self.folders()?.giving()?.folder_name(&id)
    }

    /// `route` of a hand-over that skipped nobody: who took it and why (rule 4).
    fn write_route(&self, work: &Work, system: &str, how: &str, why: Why) {
        let Some(db) = self.works.db().cloned() else { return };
        let title = self
            .systems()
            .and_then(|executor| executor.registry().get(system).map(|known| known.about().title))
            .unwrap_or_else(|| system.to_string());
        let event = course::Event::new(
            work.course.clone().unwrap_or_else(|| course::NONE.into()),
            course::kinds::ROUTE,
            course::DUOWAVE.to_string(),
            course::How::Seen,
        )
        .work(work.id.clone())
        .system(system.to_string())
        .text(title)
        .data(serde_json::json!({ "executor": system, "why": how, "by": why.as_str(), "kind": "agent" }));
        db.course().write(event);
    }

    /// The agent a name names («Hermes», «агент на Турбо»): its id. None for the home's agent or no agent.
    pub fn agent_id_named(&self, name: &str) -> Option<String> {
        self.systems()?.named_agent(name).flatten()
    }

    /// The hand-over of a work, while its two buttons stand under it.
    pub fn handover_of(&self, work: &str) -> Option<Handover> {
        self.handovers.of(work)
    }

    /// «Ответить быстро» (`fast`) or «Отменить»: the work stops; for `fast` the phrase is given back, and its next
    /// turn is the face's on the fast model. The words for the person, and the phrase to send again for `fast`.
    pub async fn take_back(
        &self,
        origin: &Origin,
        work: &str,
        fast: bool,
    ) -> Result<(String, Option<String>), Refusal> {
        let handover = self.handovers.take(work).ok_or(Refusal::UnknownAction)?;
        // Marked before the stop: whichever way it stops — at once, or when its system says so — it ends given back.
        if fast {
            let mut marks = lock(&self.handovers.handing_back);
            let now = now_ms();
            marks.retain(|_, at| now.saturating_sub(*at) < KEPT_MS);
            marks.insert(work.to_string(), now);
        }
        let said = match self.act(origin, "stop", Some(work)).await {
            Ok(said) => said,
            Err(refusal) => {
                lock(&self.handovers.handing_back).remove(work);
                return Err(refusal);
            }
        };
        if let Some(about) = &handover.about {
            if let Some(journal) = crate::sense::home().journal() {
                journal.outcome(crate::sense::Kind::Agent, about, if fast { "fast" } else { "cancelled" });
            }
        }
        self.write_handback(work, fast);
        if !fast {
            return Ok((said, None));
        }
        self.handovers.give_back(&handover.text, work);
        Ok((String::new(), Some(handover.text)))
    }

    /// `route` of a hand-over taken back: «Ответить быстро» (`handback`) or «Отменить» (`cancelled`).
    fn write_handback(&self, work: &str, fast: bool) {
        let (Some(db), Some(work)) = (self.works.db().cloned(), self.works.get(work)) else { return };
        let event = course::Event::new(
            work.course.clone().unwrap_or_else(|| course::NONE.into()),
            course::kinds::ROUTE,
            course::DUOWAVE.to_string(),
            course::How::Said,
        )
        .work(work.id.clone())
        .data(serde_json::json!({ "why": if fast { "handback" } else { "cancelled" }, "kind": "agent" }));
        db.course().write(event);
    }

    /// A work that stopped: given back by «Ответить быстро», it ends so — its result says the face answers here, with no
    /// words of stopping, and marks `End::Handback` (the hand check of 11.12, finding 15). The work as it is now; none
    /// for a work no «Ответить быстро» stopped. Taken once.
    pub(super) fn end_given_back(&self, work: &Work) -> Option<Work> {
        let at = lock(&self.handovers.handing_back).remove(&work.id)?;
        if now_ms().saturating_sub(at) >= KEPT_MS {
            return None;
        }
        let line = pack::of(self.lang_of_work(work)).work.system.handback.to_string();
        let result = WorkResult { line, end: Some(End::Handback), ..WorkResult::default() };
        self.works.update(&work.id, |work| work.result = Some(result))
    }

    /// The phrase was given back by «Ответить быстро»: its turn asks «Чутьё» nothing, and the face answers it itself.
    /// The work it was given to.
    pub fn given_back(&self, text: &str) -> Option<String> {
        self.handovers.given_back(text)
    }

    /// The device's phrase is one given back from `work` (`Some`), or a new one (`None`): see `quick_on`.
    pub fn answer_quickly(&self, device: &str, work: Option<String>) {
        let mut marks = lock(&self.handovers.quick);
        let now = now_ms();
        marks.retain(|_, (at, _)| now.saturating_sub(*at) < BACK_MS);
        match work {
            Some(work) => marks.insert(device.to_string(), (now, work)),
            None => marks.remove(device),
        };
    }

    /// The device's phrase was given back to the face: it is not handed over again.
    pub fn quick_on(&self, device: &str) -> bool {
        self.quick_work(device).is_some()
    }

    /// The work the device's phrase was given back from by «Ответить быстро», while the face answers it.
    pub fn quick_work(&self, device: &str) -> Option<String> {
        let marks = lock(&self.handovers.quick);
        marks.get(device).filter(|(at, _)| now_ms().saturating_sub(*at) < BACK_MS).map(|(_, work)| work.clone())
    }

    /// The request is a phrase given back and sent again: the chat writes no person's line for it.
    pub fn said_again(&self, text: &str, request: &str) -> bool {
        self.handovers.said_again(text, request)
    }

    /// «Чутьё» left the device's phrase `text` to the face, at `p`, leaning as `lean`. None: it said nothing of the
    /// device's newest phrase (no answer, a late one, a hand-over), and an earlier word does not stand for it.
    pub fn judged(&self, device: &str, text: &str, judged: Option<(f32, Lean)>) {
        let mut kept = lock(&self.handovers.judged);
        match judged {
            Some((p, lean)) => kept.insert(device.to_string(), Judged { text: text.trim().to_string(), p, lean }),
            None => kept.remove(device),
        };
    }

    /// «Чутьё»'s word on the phrase being answered on the device, when it left it to the face.
    pub fn judged_now(&self, device: &str) -> Option<Judged> {
        let phrase = self.works.phrase_now(device)?;
        lock(&self.handovers.judged).get(device).filter(|judged| judged.text == phrase.trim()).cloned()
    }
}
