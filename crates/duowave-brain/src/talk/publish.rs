//! Sending a folder work's branch after the yes (docs/plans/projects-board.md, §5): the one new action of the board.
//!
//! - **When it asks:** a folder work ended ready, its branch has changes and is fetched into the folder, the folder's
//!   repository has a remote, and the rule `ask.publish` of its project or task is not off. The hub adds its own last
//!   entry to the plan, «Отправить ветку и открыть запрос на слияние», and asks with the gate `publish` and a sheet of
//!   its own: the folder, the command, the branch.
//! - **The yes:** the same session runs once more with the words to send the branch and open a pull request, and this
//!   one run may push (`Bash(git push:*)`). The entry turns done when the run comes back.
//! - **The no:** the entry is skipped, and the branch stays as today: committed and fetched into the folder.
//! - **«Не сейчас»:** the question stays (gates.rs); the branch stays as it is.

use serde_json::json;

use super::asked::Kind;
use super::plans::{EntryState, Plan, PlanEntry, PlanFrom};
use super::works::{Question, Work, WorkState};
use super::TalkLayer;
use crate::utils::time::now_ms;

/// What the agent is told when the person allowed sending: for the agent, in English as every note to an agent.
const PUSH_WORDS: &str =
    "The person allowed sending the branch. Push this work's branch to the remote and open a pull \
request for it, with a short title and description of the change. Push nothing else.";

/// The id of the publish gate's sheet: one per work.
fn ask_of(work: &str) -> String {
    format!("publish-{work}")
}

impl TalkLayer {
    /// After a folder work's ready end: the gate `publish`, when it applies. True — it asks now.
    pub(super) fn publish_asks(&self, work: &Work) -> bool {
        if work.executor != super::folder::FOLDER_EXECUTOR || work.state != WorkState::Done {
            return false;
        }
        // The run that sent the branch came back: the hub's entry is done, and nothing is asked again.
        if let Some(plan) = work.plan.as_ref() {
            if let Some(at) = plan.entries.iter().position(|entry| entry.hub && entry.state == EntryState::Working) {
                self.plan_entry_done(&work.id, at);
                return false;
            }
            if plan.entries.iter().any(|entry| entry.hub && entry.state != EntryState::Pending) {
                return false;
            }
        }
        if self.rules_for(work).ask_publish == Some(false) {
            return false;
        }
        let (Some(target), Some(port)) = (work.target.as_deref(), self.folders().and_then(|folders| folders.port()))
        else {
            return false;
        };
        let Some(told) = port.told(target) else { return false };
        if !told.changed || !told.fetched || told.branch.is_empty() || !port.has_remote(target) {
            return false;
        }
        let agent = self.systems().map(|systems| systems.title_of(&told.agent)).unwrap_or_else(|| told.agent.clone());
        let folder = port.folder_name(&told.folder).unwrap_or_else(|| told.folder.clone());
        let entry = crate::tr!("Отправить ветку и открыть запрос на слияние");
        let head = crate::tr!("{agent} хочет отправить ветку и открыть запрос на слияние", agent = &agent);
        let sheet = json!({
            "ask": ask_of(&work.id),
            "head": head,
            "wants": crate::tr!("отправить ветку и открыть запрос на слияние"),
            "icon": "command",
            "code": format!("git push origin {}", told.branch),
            "facts": [
                [crate::tr!("Папка"), folder],
                [crate::tr!("Ветка"), told.branch.clone()],
                [crate::tr!("Правило"), crate::tr!("спрашивать перед отправкой кода")],
            ],
            "yes": "allow",
        });
        let mut plan = work.plan.clone().unwrap_or_else(|| Plan {
            entries: Vec::new(),
            sub: None,
            from: PlanFrom::Hub,
            done: 0,
            total: 0,
            at: 0,
        });
        if !plan.entries.iter().any(|known| known.hub) {
            plan.entries.push(PlanEntry { text: entry.clone(), state: EntryState::Pending, hub: true });
            plan.total += 1;
        }
        plan.at = now_ms();
        let mut question = Question::new(head.clone(), u64::MAX, Kind::Permission);
        question.sheet = Some(sheet);
        super::gates::hold(&mut question, Some(&plan), super::gates::PUBLISH, None);
        let Some(changed) = self.works.update(&work.id, |work| {
            work.plan = Some(plan.clone());
            work.question = Some(question.clone());
        }) else {
            return false;
        };
        self.told(&changed, "plan");
        self.told(&changed, "asks");
        true
    }

    /// Whether a work's question is the gate `publish` of an ended folder work.
    pub fn asks_publish(work: &Work) -> bool {
        !work.going()
            && work
                .question
                .as_ref()
                .is_some_and(|question| question.waits() && question.gate.as_deref() == Some(super::gates::PUBLISH))
    }

    /// The answer to the gate `publish`: the yes sends the branch in one more run of the same session; the no skips
    /// the entry. The words said; None — the work does not ask it.
    pub(super) fn publish_answer(&self, id: &str, yes: bool) -> Option<String> {
        let work = self.works.get(id).filter(Self::asks_publish)?;
        let entry = work.question.as_ref().and_then(|question| question.entry);
        let ask = ask_of(id);
        if !yes {
            let changed = self.works.update(id, |work| {
                work.question = None;
                if let (Some(plan), Some(at)) = (work.plan.as_mut(), entry) {
                    if let Some(entry) = plan.entries.get_mut(at) {
                        entry.state = EntryState::Skipped;
                    }
                }
            })?;
            self.told(&changed, "answered");
            if let Some(chat) = self.chat() {
                chat.sheet_ended(id, &ask, super::sheet::Word::Declined, None);
            }
            return Some(crate::tr!("Хорошо, ветка остаётся у вас в папке."));
        }
        let target = work.target.clone()?;
        let port = self.folders()?.port()?;
        if let Err(why) = port.again_pushing(&target, PUSH_WORDS) {
            if let Some(chat) = self.chat() {
                chat.sheet_ended(id, &ask, super::sheet::Word::Failed, Some(&why));
            }
            return Some(crate::tr!("Не вышло отправить ветку: {why}", why = why));
        }
        let changed = self.works.update(id, |work| {
            work.question = None;
            work.state = WorkState::Working;
            work.ended_at = None;
            if let (Some(plan), Some(at)) = (work.plan.as_mut(), entry) {
                if let Some(entry) = plan.entries.get_mut(at) {
                    entry.state = EntryState::Working;
                }
            }
        })?;
        self.told(&changed, "answered");
        self.told(&changed, "working");
        if let Some(chat) = self.chat() {
            chat.sheet_ended(id, &ask, super::sheet::Word::Allowed, None);
        }
        Some(crate::tr!("Отправляю ветку и открываю запрос на слияние."))
    }
}
