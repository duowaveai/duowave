//! A session's questions to the person: a right to run a step, a choice, a plan. The hook waits while the question
//! stands here and in the program's own terminal at once, and the first answer wins, wherever it was given
//! (docs/plans/agent-sessions.md, stage 1). An answer given in the terminal is not told by any hook, so it is seen by
//! what follows it: the step ran, the turn went on or ended.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::oneshot;

use super::card::Asking;
use super::{locked, short, text, SessionSystem};
use crate::talk::system::{Expects, Question, Refusal, Reply, StepAsked, SystemEvent, SystemState};

/// How long the terminal alone shows a question before it is said aloud (the owner, 24.12: the person at the terminal
/// answers there, one in another room hears it).
const ALOUD_AFTER: Duration = Duration::from_secs(15);
/// A step of the same agent that begins this long after a question means the question was answered in the terminal:
/// the program runs the steps of one answer of its model side by side, and those begin at once.
const MOVED_ON: Duration = Duration::from_secs(2);
/// A plan's words in the question.
const PLAN: usize = 240;

/// What a hook that waits is given.
pub(super) enum Given {
    Reply(Reply),
    /// The question was answered in the program itself, or is no more.
    Elsewhere,
    /// The person stopped the work.
    Stop,
}

/// A question that waits.
pub(super) struct Asked {
    session: String,
    /// The subagent that asks; none: the main one.
    agent: Option<String>,
    tool: String,
    input: Value,
    pub(super) question: Question,
    at: Instant,
    answer: oneshot::Sender<Given>,
}

/// Whose hook it is and what it asks about.
pub(super) struct Step<'a> {
    pub session: &'a str,
    pub agent: Option<&'a str>,
    pub event: &'a str,
    pub tool: &'a str,
    pub input: &'a Value,
}

/// A command no voice approves (D3 of docs/plans/work-systems.md): sending code away, deleting, rights of the system.
pub(super) fn dangerous(input: &Value) -> bool {
    // A program gives a command as a line or as its words.
    let command = match input.get("command") {
        Some(Value::String(line)) => line.to_lowercase(),
        Some(Value::Array(words)) => {
            words.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ").to_lowercase()
        }
        _ => String::new(),
    };
    ["git push", "rm -rf", "sudo ", "chmod ", "curl ", "wget ", "| sh", "|sh", "--force", "drop table"]
        .iter()
        .any(|word| command.contains(word))
}

/// What a tool asks to do, in a few words: the command, the file, the address.
fn asked_for(tool: &str, input: &Value) -> String {
    let what = ["command", "file_path", "path", "url", "pattern"].iter().find_map(|name| text(input, name));
    match what {
        Some(what) => format!("{tool}: {}", short(what, 120)),
        None => tool.to_string(),
    }
}

/// One of the program's own questions: its words and its options.
fn choice_of(question: &Value) -> Option<(String, Vec<String>)> {
    let said = text(question, "question")?.to_string();
    let options = question.get("options").and_then(Value::as_array).cloned().unwrap_or_default();
    let labels = options
        .iter()
        .filter_map(|option| option.as_str().or_else(|| option.get("label").and_then(Value::as_str)))
        .map(str::to_string)
        .collect();
    Some((said, labels))
}

/// Takes a question away when its hook is gone: timed out, or cut with its program.
struct Gone<'a> {
    system: &'a SessionSystem,
    id: String,
}

impl Drop for Gone<'_> {
    fn drop(&mut self) {
        // Still here: no answer came in time, or the program cut its hook. Nobody waits for one now.
        let left = locked(&self.system.asked).remove(&self.id);
        if let Some(asked) = left {
            self.system.emit(SystemEvent::Answered { work: asked.session, ask: self.id.clone() });
        }
    }
}

impl SessionSystem {
    /// The program asks: the question goes to the person, and the hook waits for the answer. No answer in time: no
    /// decision, the program asks in its terminal as it would without DuoWave.
    pub(super) async fn asks(&self, step: Step<'_>) -> Value {
        if self.stopping(step.session) {
            return self.stopped_at_question(&step);
        }
        let until = Instant::now() + self.ask_wait(step.session);
        self.waits_person(step.session, true);
        let kind = self.card.asks.get(step.tool).copied().filter(|_| self.tongue.takes_choice());
        let answer = match kind {
            Some(Asking::Choice) => self.asks_choice(&step, until).await,
            Some(Asking::Plan) => self.asks_plan(&step, until).await,
            None if self.card.asks.contains_key(step.tool) => json!({}),
            None => self.asks_right(&step, until).await,
        };
        self.waits_person(step.session, false);
        answer
    }

    fn stopped_at_question(&self, step: &Step<'_>) -> Value {
        if step.agent.is_none() {
            self.halted(step.session);
        }
        self.tongue.deny(step.event, "The person stopped the work (DuoWave).", true)
    }

    async fn asks_right(&self, step: &Step<'_>, until: Instant) -> Value {
        let danger = dangerous(step.input);
        let question = Question {
            text: asked_for(step.tool, step.input),
            dangerous: danger,
            // On the person's own computer, with no machine around it.
            danger: danger.then_some(crate::core::danger::Danger::Computer),
            about: Some(self.step_asked(step)),
            ..self.question(step, Expects::YesNo, until, true)
        };
        match self.put(step, question, until).await {
            Some(Given::Reply(Reply::Yes)) => self.tongue.allow(step.event, None),
            Some(Given::Reply(_)) => self.tongue.deny(step.event, "The person did not allow it (DuoWave).", false),
            Some(Given::Stop) => self.stopped_at_question(step),
            Some(Given::Elsewhere) | None => json!({}),
        }
    }

    /// Its questions one after another: the answer goes back with all of them.
    async fn asks_choice(&self, step: &Step<'_>, until: Instant) -> Value {
        let questions = step.input.get("questions").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut answers = serde_json::Map::new();
        for (at, question) in questions.iter().enumerate() {
            let Some((said, options)) = choice_of(question) else { continue };
            let expects = if options.is_empty() { Expects::Free } else { Expects::Choice { options: options.clone() } };
            // The person already answers here: the next one is said at once.
            let asked = Question { text: said.clone(), own: true, ..self.question(step, expects, until, at == 0) };
            let reply = match self.put(step, asked, until).await {
                Some(Given::Reply(reply)) => reply,
                Some(Given::Stop) => return self.stopped_at_question(step),
                Some(Given::Elsewhere) | None => return json!({}),
            };
            let words = match reply {
                Reply::Choice(index) => match options.get(index) {
                    Some(label) => label.clone(),
                    None => return json!({}),
                },
                Reply::Free(words) => words,
                Reply::Yes => "Yes".to_string(),
                Reply::No => {
                    return self.tongue.deny(step.event, "The person did not choose (DuoWave).", false);
                }
            };
            answers.insert(said, json!(words));
        }
        if answers.is_empty() {
            return json!({});
        }
        let mut input = step.input.clone();
        input["answers"] = Value::Object(answers);
        self.tongue.allow(step.event, Some(input))
    }

    async fn asks_plan(&self, step: &Step<'_>, until: Instant) -> Value {
        let said = match text(step.input, "plan") {
            Some(plan) => {
                let line = plan.split_whitespace().collect::<Vec<_>>().join(" ");
                crate::tr!(works::session_plan, plan = short(&line, PLAN))
            }
            // The program keeps the plan in a file of its own and does not send it.
            None => crate::tr!(works::session_plan_ready),
        };
        let question = Question { text: said, own: true, ..self.question(step, Expects::YesNo, until, true) };
        match self.put(step, question, until).await {
            // A bare «yes» moves nothing on: the plan's input goes back with it.
            Some(Given::Reply(Reply::Yes)) => {
                let mut input = step.input.clone();
                if text(&input, "plan").is_none() {
                    input = json!({ "plan": "" });
                }
                self.tongue.allow(step.event, Some(input))
            }
            Some(Given::Reply(_)) => {
                self.tongue.deny(step.event, "The person did not approve the plan (DuoWave).", false)
            }
            Some(Given::Stop) => self.stopped_at_question(step),
            Some(Given::Elsewhere) | None => json!({}),
        }
    }

    /// A question with what every one of a session has. `terminal`: the program shows it in its terminal too, where
    /// the person has the first word for a while.
    fn question(&self, step: &Step<'_>, expects: Expects, until: Instant, terminal: bool) -> Question {
        let wait = until.saturating_duration_since(Instant::now());
        let at_terminal = terminal && !self.in_the_back(step.session);
        Question {
            id: format!("q{}", self.next.fetch_add(1, Ordering::Relaxed)),
            text: String::new(),
            expects,
            dangerous: false,
            danger: None,
            sheet: None,
            own: false,
            wait_ms: Some(wait.as_millis() as u64),
            step: None,
            aloud_after_ms: at_terminal.then_some(ALOUD_AFTER.as_millis() as u64),
            home: false,
            about: None,
        }
    }

    /// The step a question is about, by its parts: the hub says in a few words what it does.
    fn step_asked(&self, step: &Step<'_>) -> StepAsked {
        let call = super::course::call_of(&self.card, step.tool, step.input);
        let field = |name: &str| text(step.input, name).map(str::to_string);
        StepAsked {
            kind: call.kind.into(),
            tool: step.tool.into(),
            what: call.command.or(call.path).or_else(|| field("url")),
            folder: locked(&self.sessions).get(step.session).and_then(|heard| heard.cwd.clone()),
            why: field("description"),
        }
    }

    /// The question told and waited for. None: no answer in time.
    async fn put(&self, step: &Step<'_>, question: Question, until: Instant) -> Option<Given> {
        let (answer, answered) = oneshot::channel();
        let _gone = Gone { system: self, id: question.id.clone() };
        locked(&self.asked).insert(
            question.id.clone(),
            Asked {
                session: step.session.to_string(),
                agent: step.agent.map(str::to_string),
                tool: step.tool.to_string(),
                input: step.input.clone(),
                question: question.clone(),
                at: Instant::now(),
                answer,
            },
        );
        self.emit(SystemEvent::Asks { work: step.session.to_string(), question });
        let wait = until.saturating_duration_since(Instant::now());
        tokio::time::timeout(wait, answered).await.ok()?.ok()
    }

    /// The person's answer. Who may answer, and how (a dangerous one only by a tap), the layer checks before
    /// (talk/systems.rs).
    pub(super) fn answered(&self, question: &str, reply: Reply) -> Result<(), Refusal> {
        let waiting = locked(&self.asked).remove(question);
        let given = waiting.is_some_and(|asked| asked.answer.send(Given::Reply(reply)).is_ok());
        given.then_some(()).ok_or_else(|| Refusal::because(crate::tr!(works::that_question_is)))
    }

    /// Takes the questions that fit away and tells the people who see them that they were answered in the program.
    fn answered_there(&self, fits: impl Fn(&Asked) -> bool) {
        let taken: Vec<Asked> = {
            let mut asked = locked(&self.asked);
            let ids: Vec<String> = asked.iter().filter(|(_, one)| fits(one)).map(|(id, _)| id.clone()).collect();
            ids.iter().filter_map(|id| asked.remove(id)).collect()
        };
        for one in taken {
            let (work, ask) = (one.session, one.question.id);
            let _ = one.answer.send(Given::Elsewhere);
            self.emit(SystemEvent::Answered { work, ask });
        }
    }

    /// A step ran: the question about it was answered in the terminal.
    pub(super) fn ran(&self, step: &Step<'_>) {
        // The answer to a choice comes back inside the step's input, so such a step is known by its tool.
        let by_tool = self.card.asks.contains_key(step.tool);
        self.answered_there(|asked| {
            asked.session == step.session
                && asked.agent.as_deref() == step.agent
                && asked.tool == step.tool
                && (by_tool || asked.input == *step.input)
        });
    }

    /// The agent begins another step: what it asked a while ago was answered in the terminal, with a «no» too.
    pub(super) fn moved_on(&self, session: &str, agent: Option<&str>) {
        self.answered_there(|asked| {
            asked.session == session && asked.agent.as_deref() == agent && asked.at.elapsed() > MOVED_ON
        });
    }

    /// The turn is over, or another began: nobody waits for its answers.
    pub(super) fn no_questions(&self, session: &str) {
        self.answered_there(|asked| asked.session == session);
    }

    /// The person stopped the work while it asked: the hook that waits ends the turn. Whether there was one.
    pub(super) fn stop_questions(&self, session: &str) -> bool {
        let taken: Vec<Asked> = {
            let mut asked = locked(&self.asked);
            let ids: Vec<String> =
                asked.iter().filter(|(_, one)| one.session == session).map(|(id, _)| id.clone()).collect();
            ids.iter().filter_map(|id| asked.remove(id)).collect()
        };
        let any = !taken.is_empty();
        for one in taken {
            let _ = one.answer.send(Given::Stop);
        }
        any
    }

    /// The questions of a session now.
    pub(super) fn asked_now(&self, session: &str) -> Vec<Question> {
        let asked = locked(&self.asked);
        asked.values().filter(|one| one.session == session).map(|one| one.question.clone()).collect()
    }

    fn waits_person(&self, session: &str, waits: bool) {
        if let Some(heard) = locked(&self.sessions).get_mut(session) {
            match (waits, heard.state) {
                (true, _) => heard.state = SystemState::WaitsPerson,
                (false, SystemState::WaitsPerson) => heard.state = SystemState::Working,
                _ => {}
            }
        }
    }
}
