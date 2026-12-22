//! An agent's calls at the bench for a DuoWave task (stage 3 of docs/plans/agent-first-decisions.md; decision 7 of the
//! hand check of 09.12: a result is shown by what it is, not by who made it).
//!
//! - **The task.** Every bench tool takes `task` (`duowave_task` where a tool has its own `task`): the DuoWave work the
//!   call is for, the `dw-…` id of the agent's note. Without it the call belongs to the agent's only going task, as an
//!   outside server's does (mcp/agent_servers.rs). The «Сделать» of the Workshop names its draft in the task's note:
//!   that draft is tied to the work at once (routes.rs, `to_agent`).
//! - **The draft is the work's.** A draft made (`new_draft`) or changed with a task goes into the work's `made`, by its
//!   shape (widget, game, theme, app), and its card names the work at `Working`: the tile plays its making, the plaque
//!   says «Делаю виджет» and shows the agent's calls as steps — the agent's run on the draft is a run of the activity,
//!   as the Workshop's own is.
//! - **The end.** When the work ends, the talk settles its drafts (`end_agent_run`, through the Workshop's executor):
//!   the run ends, the gateway checks the draft as after its own run (`checked_after_run`), and the talk asks what the
//!   draft is asked — the try-on, «Поставить на стол?», «Применить тему?», «Включить?» (talk/ready.rs).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use super::activity::{By, Run, StepKind};
use super::meta::{DraftMeta, Face, Stage};
use super::Workshop;
use crate::core::identity::Principal;
use crate::plugins::history::{Author, Who};
use crate::plugins::manifest::{self, PackageKind};
use crate::talk::origin::COMPUTER;
use crate::talk::works::{made, Made, WorkState};

/// The field a bench tool takes the task in, and the one when the tool's own input has a `task`.
pub const TASK: &str = "task";
pub const TASK_ELSE: &str = "duowave_task";
/// How the field is described to the agent's model.
pub const TASK_NOTE: &str = "DuoWave's task this call is for: the id DuoWave gave you (dw-…). The draft becomes that \
task's result: DuoWave checks it, shows the person its try-on and asks to put it on the desk when the task ends. \
Without it the call belongs to your only going task.";
/// The calls that change a draft's files.
const WRITES: &[&str] = &["write_file", "append_file", "edit_file", "delete_file"];
/// Whether a bench call on a draft makes it the work's: a change does; reading, checking or trying it does not.
fn ties(name: &str) -> bool {
    WRITES.contains(&name)
}

/// How long the end of a work waits for its draft's check.
const CHECK_WAIT: Duration = Duration::from_secs(60);

/// Which DuoWave work an agent's bench call is for (the home line knows the agents' tasks).
pub trait BenchTasks: Send + Sync {
    /// The work of the task the call names (`dw-…`), or of the agent's only going task when it names none. Err: the
    /// task's work takes no calls now (held or ended), with the words for the agent.
    fn work_of(&self, principal: &Principal, task: Option<&str>) -> Result<Option<String>, String>;
}

/// An agent's work on a draft: the work, and the activity's run the tile and the plaque follow.
pub struct AgentRun {
    pub work: String,
    run: Run,
}

/// The task a call names, taken off its arguments before the bench's tool reads them.
pub fn take_task(arguments: &mut Map<String, Value>) -> Option<String> {
    let given = [TASK, TASK_ELSE].into_iter().filter_map(|field| arguments.remove(field)).next()?;
    given.as_str().map(str::trim).filter(|task| !task.is_empty()).map(str::to_string)
}

/// The bench tools as an agent with tasks gets them: each takes `task`.
pub fn with_task(mut tools: Vec<crate::dialog::llm::LlmTool>) -> Vec<crate::dialog::llm::LlmTool> {
    for tool in &mut tools {
        if tool.name == "docs" || tool.name == "list_drafts" {
            continue;
        }
        let field = if tool.parameters.get("properties").and_then(|properties| properties.get(TASK)).is_some() {
            TASK_ELSE
        } else {
            TASK
        };
        if !tool.parameters.get("properties").is_some_and(Value::is_object) {
            tool.parameters["properties"] = serde_json::json!({});
        }
        tool.parameters["properties"][field] = serde_json::json!({ "type": "string", "description": TASK_NOTE });
    }
    tools
}

/// The new draft's id in `new_draft`'s answer (its view: `"id": "p-…"` first).
fn new_id(answer: &str) -> Option<String> {
    if let Ok(view) = serde_json::from_str::<Value>(answer) {
        return view.get("id").and_then(Value::as_str).map(str::to_string);
    }
    // A long view is cut: its id is still at its head.
    let at = answer.find("\"id\"")?;
    let rest = answer[at + 4..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(rest.split('"').next()?.to_string())
}

/// What a draft is, as its work's `made` says: a theme, a game, an app (phrases for the station, a window of its own,
/// or shaped as one), else a widget.
fn kind_of(card: &DraftMeta, window: bool) -> &'static str {
    match card.kind {
        Face::Theme => made::THEME,
        Face::Game => made::GAME,
        Face::Skill => made::APP,
        Face::Widget if window || matches!(card.shape.as_deref(), Some("app" | "service")) => made::APP,
        Face::Widget => made::WIDGET,
    }
}

impl Workshop {
    /// The talk whose works the agents' bench calls belong to.
    pub fn set_talk(&self, talk: &Arc<crate::talk::TalkLayer>) {
        let _ = self.talk.set(Arc::downgrade(talk));
    }

    /// Who tells which work an agent's call is for (the home line).
    pub fn set_tasks(&self, tasks: Arc<dyn BenchTasks>) {
        let _ = self.tasks.set(tasks);
    }

    fn talk_layer(&self) -> Option<Arc<crate::talk::TalkLayer>> {
        self.talk.get().and_then(std::sync::Weak::upgrade)
    }

    fn agent_runs(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, AgentRun>> {
        self.agent_runs.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// An agent's call at the bench (the simple agent's, a builder's at `/mcp/workshop`): the tool run for its key, and
    /// with a task the draft tied to that work — its card, the tile's making, a step of the plaque per call. The saves
    /// are steps of the draft's history.
    pub async fn bench_call(
        self: &Arc<Self>,
        principal: &Principal,
        draft: &str,
        name: &str,
        arguments: &Map<String, Value>,
        scope: Option<&str>,
    ) -> (String, bool) {
        let mut arguments = arguments.clone();
        let task = take_task(&mut arguments);
        // A task whose work takes no calls now is refused before anything is made (20.12: a held work's agent went on,
        // and the app it made was written to the other work going).
        let work = match self.tasks.get().map(|tasks| tasks.work_of(principal, task.as_deref())) {
            Some(Err(refused)) => return (refused, true),
            Some(Ok(work)) => work,
            None => None,
        };
        let on_draft = !draft.is_empty() && !matches!(name, "new_draft" | "list_drafts" | "docs");
        // A draft becomes the work's by a change, not by a look (the hand check of 12.12: the agent read an older
        // Hetzner draft for its calls' format; tied to the work, it ended «ничего не поменялось» and the work «Не
        // вышло» beside the app it did build). A draft already the work's goes on as its run.
        if let Some(work) = work.as_deref().filter(|_| on_draft && ties(name) && self.draft(draft).is_ok()) {
            self.link_work(draft, work, None);
        }
        let run = self.agent_runs().get(draft).map(|agent| agent.run.clone()).filter(|_| on_draft);
        let step = run.as_ref().map(|run| self.activity.call(run, name, &arguments));
        let (text, failed) = super::agent::run_builder_tool(self, draft, name, &arguments, scope).await;
        if let (Some(run), Some(step)) = (&run, step) {
            self.activity.answer(run, step, name, &text, failed);
            if !failed && WRITES.contains(&name) {
                run.changed.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        if !failed && WRITES.contains(&name) {
            let author = Author { who: Who::Mcp, name: Some(principal.name.clone()), via: Some("builder".into()) };
            self.hand_edited(draft, author);
            // The manifest says what the draft is: the work's `made` follows it.
            if let Some(work) =
                work.as_deref().filter(|_| arguments.get("path").and_then(Value::as_str) == Some("manifest.json"))
            {
                self.link_work(draft, work, None);
            }
        }
        if let (false, "new_draft", Some(work)) = (failed, name, work.as_deref()) {
            if let Some(id) = new_id(&text) {
                self.link_work(&id, work, arguments.get("kind").and_then(Value::as_str));
            }
        }
        (text, failed)
    }

    /// A draft tied to a going work of an agent: its card names the work at `Working` and the agent's run on it begins
    /// (once per work), and the work's `made` has it by its shape. `asked`: the template `new_draft` was given.
    pub fn link_work(&self, draft: &str, work: &str, asked: Option<&str>) {
        let Some(talk) = self.talk_layer() else { return };
        let Some(work) = talk.works().get(work) else { return };
        if !(work.going() || work.state.queued()) {
            return;
        }
        let Ok(view) = self.draft(draft) else { return };
        let manifest = std::fs::read_to_string(self.dir.join(draft).join("manifest.json"))
            .ok()
            .and_then(|text| manifest::parse(&text).ok());
        let mut card = self.card(draft);
        // The face: a theme by its manifest; a game as it was asked or kept; else what the manifest shows.
        let face = match (&manifest, asked) {
            (Some(manifest), _) if manifest.kind == PackageKind::Theme => Face::Theme,
            (_, Some("game" | "quiz")) => Face::Game,
            _ if card.kept && card.kind == Face::Game => Face::Game,
            (Some(manifest), _) => Face::of(manifest),
            (None, _) => card.kind,
        };
        let begun = self.agent_runs().get(draft).is_some_and(|agent| agent.work == work.id);
        if !begun || card.kind != face {
            let asked = work.said.clone().filter(|said| !said.trim().is_empty()).unwrap_or_else(|| work.title.clone());
            let (by, who) = if work.device() == COMPUTER {
                (By::Panel, work.origin.who.clone())
            } else {
                (By::Voice, Some(work.device().to_string()))
            };
            if !begun {
                card.by = by;
                card.who = who;
                card.asked = asked.clone();
                card.stage = Stage::Working;
                card.work = Some(work.id.clone());
                card.note = None;
                card.unchanged = false;
                card.overthought = false;
                card.thread = work.origin.thread.clone().or(card.thread);
            }
            card.kind = face;
            let change = (!begun).then_some("made");
            if let Err(error) = self.keep_card(draft, card.clone(), change) {
                tracing::warn!(target: "plugins", "workshop: the card of {draft} is not kept: {}", error.message);
                return;
            }
            if !begun {
                let run = self.activity.begin(draft, by, &asked, &CancellationToken::new());
                self.agent_runs().insert(draft.to_string(), AgentRun { work: work.id.clone(), run });
                tracing::info!(target: "plugins", "workshop: {draft} is work {}'s, at the agent's bench", work.id);
            }
        }
        let window = view.files.iter().any(|file| file.path == crate::plugins::app_window::FILE);
        let title = view.title.filter(|title| !title.trim().is_empty()).unwrap_or_else(|| work.title.clone());
        let kind = kind_of(&card, window);
        // Told once, and again only when it is found to be another thing or renamed: not on every save.
        if work.made.iter().any(|made| made.id == draft && made.kind == kind && made.title == title) {
            return;
        }
        let thing = Made { kind: kind.into(), id: draft.to_string(), title, at: crate::utils::time::now_ms() };
        talk.made(&work.id, thing);
    }

    /// The thinking took an agent's whole answer at the end of its task (`task`, its dw-… id): the drafts of that work
    /// end «не доделано», saying why, as the Workshop's own run does (27.11).
    pub fn bench_thought_away(&self, principal: &Principal, task: &str) {
        let Some(work) = self.tasks.get().and_then(|tasks| tasks.work_of(principal, Some(task)).ok().flatten()) else {
            return;
        };
        for agent in self.agent_runs().values().filter(|agent| agent.work == work) {
            agent.run.thought.store(true, std::sync::atomic::Ordering::Relaxed);
            agent.run.limited.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The agent's work on a draft ended (the talk settles it, talk_work.rs): its run ends so, the gateway checks the
    /// draft as after its own run, and what the draft came to is given back — ready, not finished, failed, stopped, or
    /// done when the full mode put the new version on the desk. None: no agent's run on it here.
    pub async fn end_agent_run(&self, draft: &str, state: WorkState, said: Option<&str>) -> Option<WorkState> {
        let agent = self.agent_runs().remove(draft)?;
        // The thinking took the agent's answer: whatever its task said of the end, the draft is checked and «не
        // доделано», saying why.
        let thought = agent.run.thought.load(std::sync::atomic::Ordering::Relaxed);
        let kind = match state {
            _ if thought => StepKind::Done,
            WorkState::Failed => StepKind::Failed,
            WorkState::Stopped | WorkState::Interrupted => StepKind::Stopped,
            _ => StepKind::Done,
        };
        // An agent that ended its task unfinished left the draft so: «не доделано», whatever the check says.
        if state == WorkState::Unfinished {
            agent.run.limited.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.activity.end(&agent.run, kind, said.unwrap_or_default());
        let stage = async {
            loop {
                match self.kept_card(draft).map(|card| card.stage) {
                    Some(Stage::Working) => tokio::time::sleep(Duration::from_millis(50)).await,
                    stage => return stage,
                }
            }
        };
        let stage = tokio::time::timeout(CHECK_WAIT, stage).await.ok().flatten()?;
        Some(match stage {
            Stage::Working | Stage::Ready => WorkState::Ready,
            Stage::Unfinished => WorkState::Unfinished,
            Stage::Installed => WorkState::Done,
            Stage::Failed => WorkState::Failed,
            Stage::Stopped => WorkState::Stopped,
            Stage::Interrupted => WorkState::Interrupted,
            Stage::Parked => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_is_taken_off_the_call_and_a_new_drafts_id_read_from_its_answer() {
        let mut arguments = Map::new();
        arguments.insert("draft".into(), Value::from("p-1"));
        arguments.insert(TASK.into(), Value::from(" dw-7 "));
        assert_eq!(take_task(&mut arguments).as_deref(), Some("dw-7"));
        assert!(!arguments.contains_key(TASK), "the tool never reads it");
        arguments.insert(TASK_ELSE.into(), Value::from("dw-8"));
        assert_eq!(take_task(&mut arguments).as_deref(), Some("dw-8"));
        assert_eq!(take_task(&mut arguments), None);

        assert_eq!(
            new_id("{\n  \"id\": \"p-0123456789ab\",\n  \"title\": \"Часы\"\n}").as_deref(),
            Some("p-0123456789ab")
        );
        assert_eq!(new_id("{\n  \"id\": \"p-0123456789ab\",\n  \"files\": […").as_deref(), Some("p-0123456789ab"));
        assert_eq!(new_id("error: no"), None);
    }

    #[test]
    fn the_bench_tools_take_a_task_and_a_tool_with_its_own_keeps_it() {
        let tools = with_task(crate::plugins::workshop::agent::builder_tools(true));
        let field = |name: &str, field: &str| {
            tools
                .iter()
                .find(|tool| tool.name == name)
                .is_some_and(|tool| tool.parameters["properties"].get(field).is_some())
        };
        assert!(field("new_draft", TASK) && field("write_file", TASK) && field("check", TASK));
        assert!(!field("docs", TASK) && !field("list_drafts", TASK));
    }

    /// The hand check of 12.12: an older draft the agent only read is not the work's.
    #[test]
    fn a_draft_is_the_works_by_a_change_not_by_a_look() {
        assert!(ties("write_file") && ties("edit_file") && ties("append_file") && ties("delete_file"));
        for look in ["read_file", "list_files", "check", "try_phrase", "run_function", "list_drafts", "docs"] {
            assert!(!ties(look), "{look}");
        }
    }

    #[test]
    fn a_draft_is_made_as_what_it_is() {
        let card = |kind: Face, shape: Option<&str>| DraftMeta {
            kind,
            shape: shape.map(str::to_string),
            ..DraftMeta::known(None, None, 0)
        };
        assert_eq!(kind_of(&card(Face::Widget, None), false), made::WIDGET);
        assert_eq!(kind_of(&card(Face::Widget, None), true), made::APP, "a window of its own");
        assert_eq!(kind_of(&card(Face::Widget, Some("app")), false), made::APP);
        assert_eq!(kind_of(&card(Face::Game, None), false), made::GAME);
        assert_eq!(kind_of(&card(Face::Theme, None), false), made::THEME);
        assert_eq!(kind_of(&card(Face::Skill, None), false), made::APP, "phrases for the station");
    }
}
