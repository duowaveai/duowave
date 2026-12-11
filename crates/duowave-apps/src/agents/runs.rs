//! The simple agent's runs (table `simple_agent_runs`, migration 0028): each task's talk and the steps it took, kept as
//! it goes. A stop of the hub cuts a task; at the start the talk layer goes on with it in the same session (ready.rs,
//! `restarted`), and `LinkedAgent` reads the talk back from here, with the steps already done, so the agent goes on
//! from its last step instead of starting over.
//!
//! Working state only (rule 4): what the person sees and what is analysed later is in `works` and `course_events`.
//! Rows live as long as works do: a month.

use std::sync::{Arc, OnceLock};

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use crate::storage::Db;
use crate::utils::time::now_ms;

/// How long a run is kept, as an ended work is.
const KEPT_MS: u64 = 30 * 24 * 3_600_000;
/// A step's input and answer as they are kept.
const INPUT_MAX: usize = 600;
const ANSWER_MAX: usize = 1_200;
/// Steps told back to the agent on a resume, the latest ones.
const TOLD_STEPS: usize = 30;

pub const GOING: &str = "going";
pub const DONE: &str = "done";
pub const FAILED: &str = "failed";
pub const STOPPED: &str = "stopped";
pub const RESUMED: &str = "resumed";

static RUNS: OnceLock<Arc<Runs>> = OnceLock::new();

/// The hub's runs, once the database is open. None in a check with no database.
pub fn get() -> Option<Arc<Runs>> {
    RUNS.get().cloned()
}

/// Sets the hub's runs at start.
pub fn set(runs: Arc<Runs>) {
    let _ = RUNS.set(runs);
}

pub struct Runs {
    db: Arc<Db>,
}

/// A run as kept: its talk, steps, words so far and state.
pub type Kept = (Vec<(String, String)>, Vec<Step>, String, String);

/// A step kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub tool: String,
    pub input: String,
    pub answer: String,
    pub error: bool,
}

fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(max).collect();
    cut.push('…');
    cut
}

impl Runs {
    /// The runs of the hub's database; rows older than a month go.
    pub fn open(db: Arc<Db>) -> Arc<Runs> {
        let before = now_ms().saturating_sub(KEPT_MS) as i64;
        if let Err(error) =
            db.with(|c| c.execute("DELETE FROM simple_agent_runs WHERE updated_at < ?1", params![before]))
        {
            tracing::warn!(target: "agents", "simple agent runs: old rows not removed: {error}");
        }
        Arc::new(Runs { db })
    }

    fn write(&self, what: &str, work: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<usize>) {
        if let Err(error) = self.db.with(work) {
            tracing::warn!(target: "agents", "simple agent runs: {what} not written: {error}");
        }
    }

    /// A turn begins: its talk, no steps yet. A turn of the same run again starts it over.
    pub fn begin(&self, run: &str, principal: &str, talk: &[(String, String)]) {
        let talk = serde_json::to_string(talk).unwrap_or_else(|_| "[]".into());
        let now = now_ms() as i64;
        self.write("a run", |c| {
            c.execute(
                "INSERT INTO simple_agent_runs (run, principal, talk, steps, said, state, started_at, updated_at)
                 VALUES (?1, ?2, ?3, '[]', '', ?4, ?5, ?5)
                 ON CONFLICT(run) DO UPDATE SET principal = ?2, talk = ?3, steps = '[]', said = '', state = ?4,
                     started_at = ?5, updated_at = ?5",
                params![run, principal, talk, GOING, now],
            )
        });
    }

    /// A tool call and what it answered.
    pub fn step(&self, run: &str, tool: &str, input: &Value, answer: &str, error: bool) {
        let step = json!({
            "tool": tool,
            "input": short(&input.to_string(), INPUT_MAX),
            "answer": short(answer, ANSWER_MAX),
            "error": error,
            "at": now_ms(),
        });
        self.write("a step", |c| {
            c.execute(
                "UPDATE simple_agent_runs SET steps = json_insert(steps, '$[#]', json(?2)), updated_at = ?3 WHERE run = ?1",
                params![run, step.to_string(), now_ms() as i64],
            )
        });
    }

    /// Words the agent said, added to the turn's.
    pub fn said(&self, run: &str, text: &str) {
        self.write("words", |c| {
            c.execute(
                "UPDATE simple_agent_runs SET said = said || ?2, updated_at = ?3 WHERE run = ?1",
                params![run, text, now_ms() as i64],
            )
        });
    }

    /// The turn ended: `done`, `failed` or `stopped`.
    pub fn end(&self, run: &str, state: &str) {
        self.write("the end", |c| {
            c.execute(
                "UPDATE simple_agent_runs SET state = ?2, updated_at = ?3 WHERE run = ?1 AND state = ?4",
                params![run, state, now_ms() as i64, GOING],
            )
        });
    }

    /// The run's state, steps and words, as kept.
    pub fn read(&self, run: &str) -> Option<Kept> {
        let row = self
            .db
            .with(|c| {
                c.query_row(
                    "SELECT talk, steps, said, state FROM simple_agent_runs WHERE run = ?1",
                    params![run],
                    |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get(3)?))
                    },
                )
                .optional()
            })
            .ok()
            .flatten()?;
        let talk: Vec<(String, String)> = serde_json::from_str(&row.0).unwrap_or_default();
        let steps: Vec<Value> = serde_json::from_str(&row.1).unwrap_or_default();
        let steps = steps
            .iter()
            .map(|step| Step {
                tool: step.get("tool").and_then(Value::as_str).unwrap_or_default().to_string(),
                input: step.get("input").and_then(Value::as_str).unwrap_or_default().to_string(),
                answer: step.get("answer").and_then(Value::as_str).unwrap_or_default().to_string(),
                error: step.get("error").and_then(Value::as_bool).unwrap_or(false),
            })
            .collect();
        Some((talk, steps, row.2, row.3))
    }

    /// The talk a later turn goes on with, when the hub lost it with a stop: the turn's talk, then what the agent did
    /// and said before the stop, as its own words. Marks the run `resumed`. None: no such run.
    pub fn talk_to_go_on(&self, run: &str) -> Option<Vec<(String, String)>> {
        let (mut talk, steps, said, state) = self.read(run)?;
        if !steps.is_empty() || !said.trim().is_empty() {
            let mut done = String::new();
            if state == GOING || state == STOPPED {
                done.push_str(
                    "[The hub stopped while I worked on this. What I did before the stop, not to be done again:]",
                );
            } else {
                done.push_str("[What I did on this:]");
            }
            let skipped = steps.len().saturating_sub(TOLD_STEPS);
            if skipped > 0 {
                done.push_str(&format!("\n- … {skipped} earlier step(s)"));
            }
            for step in steps.iter().skip(skipped) {
                let how = if step.error { "failed" } else { "answered" };
                done.push_str(&format!("\n- {}({}) {how}: {}", step.tool, step.input, step.answer));
            }
            if !said.trim().is_empty() {
                done.push_str("\n\n");
                done.push_str(said.trim());
            }
            talk.push(("assistant".to_string(), done));
        }
        self.write("resumed", |c| {
            c.execute(
                "UPDATE simple_agent_runs SET state = ?2, updated_at = ?3 WHERE run = ?1",
                params![run, RESUMED, now_ms() as i64],
            )
        });
        Some(talk)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs() -> Arc<Runs> {
        Runs::open(Arc::new(Db::memory()))
    }

    fn talk(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(role, text)| (role.to_string(), text.to_string())).collect()
    }

    #[test]
    fn a_run_keeps_its_talk_steps_and_words_as_it_goes() {
        let runs = runs();
        runs.begin("dw-1", "p1", &talk(&[("user", "найди три рецепта ужина")]));
        runs.step("dw-1", "web_search", &json!({ "q": "рецепты ужина" }), "1. паста 2. суп", false);
        runs.step("dw-1", "desk_add", &json!({ "title": "Паста" }), "no desk", true);
        runs.said("dw-1", "Нашёл два.");
        let (kept, steps, said, state) = runs.read("dw-1").unwrap();
        assert_eq!(kept, talk(&[("user", "найди три рецепта ужина")]));
        assert_eq!(steps.len(), 2);
        assert_eq!((steps[0].tool.as_str(), steps[0].error), ("web_search", false));
        assert!(steps[1].error);
        assert_eq!((said.as_str(), state.as_str()), ("Нашёл два.", GOING));
        runs.end("dw-1", DONE);
        assert_eq!(runs.read("dw-1").unwrap().3, DONE);
        runs.end("dw-1", STOPPED);
        assert_eq!(runs.read("dw-1").unwrap().3, DONE, "an end is written once");
    }

    #[test]
    fn a_cut_run_goes_on_with_what_it_did_and_is_marked_resumed() {
        let runs = runs();
        runs.begin("dw-2", "p1", &talk(&[("user", "собери новости за неделю")]));
        runs.step("dw-2", "news_read", &json!({ "days": 7 }), "12 новостей", false);
        let talk = runs.talk_to_go_on("dw-2").unwrap();
        assert_eq!(talk.len(), 2);
        assert_eq!(talk[1].0, "assistant");
        assert!(talk[1].1.contains("The hub stopped"), "{}", talk[1].1);
        assert!(talk[1].1.contains("news_read"), "{}", talk[1].1);
        assert_eq!(runs.read("dw-2").unwrap().3, RESUMED);
        assert!(runs.talk_to_go_on("dw-nothere").is_none());
    }

    #[test]
    fn a_long_answer_is_kept_short() {
        let runs = runs();
        runs.begin("dw-3", "p1", &talk(&[("user", "x")]));
        runs.step("dw-3", "page_read", &json!({}), &"ы".repeat(5000), false);
        let steps = runs.read("dw-3").unwrap().1;
        assert_eq!(steps[0].answer.chars().count(), ANSWER_MAX + 1);
    }
}
