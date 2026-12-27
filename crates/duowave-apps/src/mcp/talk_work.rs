//! (Was talk/tool_work.rs: the talk asks it through `talk::executor::Background`, a floor below.)
//! The executor «вызов инструмента» (docs/plans/long-tools.md, points 2 and 3): an MCP tool marked «В фоне» is not
//! awaited in the conversation. Its call becomes a work of the kind `tool`:
//!
//! - the conversation hears a ready phrase at once — «Запущено: отзывы о кофейне. Скажу, когда будет готово.»; a paid
//!   run is asked first — «Запуск платный: … Запускать?» — and runs only on «да» (`Kind::Run`, ready.rs);
//! - the server is called on the gateway's workers with a longer wait (`BACKGROUND_WAIT`, ten minutes);
//! - the follow-up: the fast model reads what came back and may go on with the same server's tools that change
//!   nothing — check how a run goes, wait (`wait`, up to a minute), fetch the data — up to `FOLLOW_ROUNDS` rounds and
//!   `WORK_LIMIT` in all. Its last words are the retelling: two sentences for «Готово», the rest for «подробнее»;
//! - «как там?» says how long it runs and what it is at, «стоп» cancels the call (the server hears
//!   `notifications/cancelled`) and the follow-up;
//! - three go on at once, the rest wait in the queue (works.rs, `TOOLS_AT_ONCE`); a restart interrupts them, as any
//!   work — nothing starts again by itself.
//!
//! Text from outside the house never acts: the follow-up is offered only tools that read.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::mcp_background::{BackgroundCall, BackgroundRunner};
use super::mcp_connection::Form;
use super::mcp_service::BACKGROUND_WAIT;
use super::McpService;
use crate::dialog::llm::{LlmMessage, LlmTool, ToolCall, ToolResult};
use crate::dialog::{DialogService, ToolOutcome};
use crate::talk::asked::{Kind, Pending};
use crate::talk::executor::{
    ByVoice, Closed, Doing, Executor, Facts, NotAnswered, Put, Report, Reporter, Started, Told,
};
use crate::talk::given::Whose;
use crate::talk::layer::TalkLayer;
use crate::talk::origin::{Activator, Origin};
use crate::talk::pack::{self, fill};
use crate::talk::system::{Expects, Reply};
use crate::talk::works::{End, NewWork, Work, WorkState, TOOL};
use crate::utils::time::now_ms;

/// Its name in the records.
pub const TOOL_EXECUTOR: &str = "tool";
/// The follow-up's rounds of the model at most.
pub const FOLLOW_ROUNDS: usize = 8;
/// A whole background work at most: the call and its follow-up (the owner's default 5).
pub const WORK_LIMIT: Duration = Duration::from_secs(20 * 60);
/// The follow-up's `wait` at most, a time.
const WAIT_MAX_S: u64 = 60;
/// What the record keeps of a result for the panel.
const DATA_LIMIT: usize = 64 * 1024;
/// What the model reads of a result.
const READ_LIMIT: usize = 24 * 1024;
/// A paid run's question waits this long for its «да» in the executor (the device's question is shorter).
const ASKED_FOR: Duration = Duration::from_secs(10 * 60);

/// A call going on.
struct Run {
    cancel: CancellationToken,
    /// What it is at, in the pack's words or the model's last line.
    step: Mutex<Option<String>>,
}

pub struct ToolExecutor {
    me: Weak<ToolExecutor>,
    layer: Weak<TalkLayer>,
    mcp: Weak<McpService>,
    dialog: Weak<DialogService>,
    reporter: OnceLock<Reporter>,
    /// The call of a work the layer created, until it starts: by the work's id.
    staged: Mutex<HashMap<String, BackgroundCall>>,
    /// Paid runs waiting for «да»: by the question's key.
    asked: Mutex<HashMap<String, (BackgroundCall, Instant)>>,
    /// Calls going on: by the target.
    runs: Mutex<HashMap<String, Arc<Run>>>,
    /// What the ended ones came to: by the target.
    told: Mutex<HashMap<String, Told>>,
    /// A server's question waiting for the person's answer (elicitation, stage 8 of docs/plans/work-systems.md and
    /// stage 0 of docs/plans/mcp-apps.md): by the target.
    waiting: Mutex<HashMap<String, Waiting>>,
    /// The server whose questions a work answers while it runs: by the target.
    asking: Mutex<HashMap<String, String>>,
    next: AtomicU64,
}

/// How long a server's question waits for the person's answer.
const ELICIT_WAIT: Duration = Duration::from_secs(120);
/// How long the next field's question waits for the answer before it to be put down.
const SETTLE_WAIT: Duration = Duration::from_secs(2);
/// A server's message as the question says it, characters at most.
const MESSAGE_MAX: usize = 300;
/// The options of a choice at most, and an option's characters.
const OPTIONS_MAX: usize = 50;
const OPTION_MAX: usize = 100;

/// A server's question waiting for the person: what it expects, whether a «да» by voice takes the field's default,
/// and where the answer goes.
struct Waiting {
    expects: Option<Expects>,
    default: bool,
    answer: tokio::sync::oneshot::Sender<Reply>,
}

/// How one field of a server's form is asked (docs/plans/mcp-apps.md, stage 0): yes or no, one of its options — the
/// chat's buttons —, or words and numbers in the chat's field.
#[derive(Debug, Clone, PartialEq)]
enum Ask {
    YesNo,
    /// The options as people read them and the values that go back; `many` — the field takes a list (one of it).
    Choice {
        options: Vec<String>,
        values: Vec<Value>,
        many: bool,
    },
    Text {
        min: Option<u64>,
        max: Option<u64>,
        email: bool,
    },
    Number {
        integer: bool,
        min: Option<f64>,
        max: Option<f64>,
    },
}

impl Ask {
    /// What the work's question expects: None — yes or no.
    fn expects(&self) -> Option<Expects> {
        match self {
            Ask::YesNo => None,
            Ask::Choice { options, .. } => Some(Expects::Choice { options: options.clone() }),
            Ask::Text { .. } | Ask::Number { .. } => Some(Expects::Free),
        }
    }
}

/// A field of a server's form, in the server's order.
#[derive(Debug, Clone, PartialEq)]
struct Field {
    name: String,
    /// Its name for people: its title, else its description, else its key.
    label: String,
    ask: Ask,
    default: Option<Value>,
}

/// What a reply to a field gives: its value, a second asking with the reason, or the form declined.
#[derive(Debug, Clone, PartialEq)]
enum Took {
    Value(Value),
    Again(String),
    Declined,
}

/// A form's fields in the server's order. None — a field that cannot be asked here: the form is declined.
fn fields_of(form: &Form) -> Option<Vec<Field>> {
    let Some(properties) = form.schema.get("properties").and_then(Value::as_object) else { return Some(Vec::new()) };
    let mut names: Vec<&String> = form.order.iter().filter(|name| properties.contains_key(name.as_str())).collect();
    for name in properties.keys() {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
        .into_iter()
        .map(|name| {
            let schema = &properties[name.as_str()];
            let label = ["title", "description"]
                .iter()
                .filter_map(|key| schema.get(*key).and_then(Value::as_str))
                .map(str::trim)
                .find(|label| !label.is_empty())
                .unwrap_or(name.as_str())
                .chars()
                .take(OPTION_MAX)
                .collect();
            let default = schema.get("default").filter(|value| !value.is_null()).cloned();
            Some(Field { name: name.clone(), label, ask: ask_of(schema)?, default })
        })
        .collect()
}

/// How a field's schema is asked: a list of values (`oneOf` with titles, `enum` with or without `enumNames`, an
/// array of them — one taken), yes or no, words, a number. None — anything else.
fn ask_of(schema: &Value) -> Option<Ask> {
    let titled = |list: &Value| -> Option<(Vec<String>, Vec<Value>)> {
        let items = list.as_array()?;
        let mut options: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        for item in items {
            let value = item.get("const")?.clone();
            let title = item.get("title").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| shown(&value));
            options.push(title.chars().take(OPTION_MAX).collect());
            values.push(value);
        }
        Some((options, values))
    };
    let listed = |values: &[Value], names: Option<&Vec<Value>>| -> (Vec<String>, Vec<Value>) {
        let options = values
            .iter()
            .enumerate()
            .map(|(at, value)| {
                let name = names.and_then(|names| names.get(at)).and_then(Value::as_str);
                name.map(str::to_string).unwrap_or_else(|| shown(value)).chars().take(OPTION_MAX).collect()
            })
            .collect();
        (options, values.to_vec())
    };
    let choice = |(options, values): (Vec<String>, Vec<Value>), many: bool| -> Option<Ask> {
        (!options.is_empty() && options.len() <= OPTIONS_MAX).then_some(Ask::Choice { options, values, many })
    };
    if let Some(found) = schema.get("oneOf").and_then(titled) {
        return choice(found, false);
    }
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        return choice(listed(values, schema.get("enumNames").and_then(Value::as_array)), false);
    }
    let number = |key: &str| schema.get(key).and_then(Value::as_f64);
    match schema.get("type").and_then(Value::as_str)? {
        "array" => {
            // One option is all a question takes: a list that needs more is not asked.
            if schema.get("minItems").and_then(Value::as_u64).unwrap_or(0) > 1 {
                return None;
            }
            let items = schema.get("items")?;
            if let Some(found) = items.get("anyOf").or_else(|| items.get("oneOf")).and_then(titled) {
                return choice(found, true);
            }
            choice(listed(items.get("enum")?.as_array()?, None), true)
        }
        "boolean" => Some(Ask::YesNo),
        "string" => Some(Ask::Text {
            min: schema.get("minLength").and_then(Value::as_u64),
            max: schema.get("maxLength").and_then(Value::as_u64),
            email: schema.get("format").and_then(Value::as_str) == Some("email"),
        }),
        "number" => Some(Ask::Number { integer: false, min: number("minimum"), max: number("maximum") }),
        "integer" => Some(Ask::Number { integer: true, min: number("minimum"), max: number("maximum") }),
        _ => None,
    }
}

/// A value as an option shows it.
fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The words of a field's question: the server's message as it is when it asks about its only field, else the
/// message and the field's name.
fn question_of(message: &str, field: &Field, only: bool) -> String {
    let message: String = message.trim().chars().take(MESSAGE_MAX).collect();
    let message = message.trim();
    if only && message.ends_with('?') {
        return message.to_string();
    }
    let label = field.label.trim().trim_end_matches(['.', ':', '?', '!']).trim();
    if message.is_empty() {
        return format!("{label}?");
    }
    let joint = if message.ends_with(['.', '!', '?', ':', '…']) { " " } else { ": " };
    format!("{message}{joint}{label}?")
}

/// What a reply gives a field, in the schema's type: «да» and «нет» for yes or no; for the others «да» takes the
/// default (the voice's only way) and «нет» declines the form; an option by its number or its words; words and
/// numbers checked as the schema says, a number written with a comma too.
fn took(field: &Field, reply: Reply) -> Took {
    let one = |value: &Value, many: bool| if many { Value::Array(vec![value.clone()]) } else { value.clone() };
    match (&field.ask, reply) {
        (Ask::YesNo, Reply::Yes) => Took::Value(Value::Bool(true)),
        (Ask::YesNo, Reply::No) => Took::Value(Value::Bool(false)),
        (_, Reply::No) => Took::Declined,
        (_, Reply::Yes) => field.default.clone().map_or(Took::Declined, Took::Value),
        (Ask::Choice { values, many, .. }, Reply::Choice(at)) => {
            values.get(at).map_or(Took::Declined, |value| Took::Value(one(value, *many)))
        }
        (Ask::Choice { options, values, many }, Reply::Free(text)) => {
            let wanted = text.trim().to_lowercase();
            options
                .iter()
                .zip(values)
                .find(|(option, value)| option.to_lowercase() == wanted || shown(value).to_lowercase() == wanted)
                .map(|(_, value)| Took::Value(one(value, *many)))
                .unwrap_or_else(|| Took::Again(crate::tr!(works::choose_one_of)))
        }
        (Ask::Text { min, max, email }, Reply::Free(text)) => {
            let text = text.trim().to_string();
            let length = text.chars().count() as u64;
            if min.is_some_and(|min| length < min) {
                Took::Again(crate::tr!(works::answer_is_too))
            } else if max.is_some_and(|max| length > max) {
                Took::Again(crate::tr!(works::answer_is_too_long))
            } else if *email && !looks_like_email(&text) {
                Took::Again(crate::tr!(works::email_address_is))
            } else {
                Took::Value(Value::String(text))
            }
        }
        (Ask::Number { integer, min, max }, Reply::Free(text)) => number_of(&text, *integer, *min, *max),
        _ => Took::Declined,
    }
}

fn looks_like_email(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else { return false };
    !name.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.') && !text.contains(' ')
}

/// A number as people write it: spaces between thousands, a comma or a dot before the fraction.
fn number_of(text: &str, integer: bool, min: Option<f64>, max: Option<f64>) -> Took {
    let written: String =
        text.trim().chars().filter(|c| !c.is_whitespace()).map(|c| if c == ',' { '.' } else { c }).collect();
    let Some(number) = written.parse::<f64>().ok().filter(|number| number.is_finite()) else {
        return Took::Again(if integer {
            crate::tr!(works::whole_number_is)
        } else {
            crate::tr!(works::number_is_needed)
        });
    };
    if integer && number.fract() != 0.0 {
        return Took::Again(crate::tr!(works::whole_number_is));
    }
    if min.is_some_and(|min| number < min) || max.is_some_and(|max| number > max) {
        return Took::Again(match (min, max) {
            (Some(min), Some(max)) => crate::tr!(works::number_from_min, min = min, max = max),
            (Some(min), None) => crate::tr!(works::number_of_at, min = min),
            (None, Some(max)) => crate::tr!(works::number_of_at_most, max = max),
            (None, None) => crate::tr!(works::number_is_needed),
        });
    }
    let value = if integer {
        Some(Value::from(number as i64))
    } else {
        serde_json::Number::from_f64(number).map(Value::Number)
    };
    value.map_or(Took::Declined, Took::Value)
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl ToolExecutor {
    /// The executor for a layer, with the servers it calls and the model of its follow-up; it joins the layer and
    /// takes the MCP servers' background calls.
    pub fn new(
        layer: &Arc<TalkLayer>,
        mcp: &Arc<McpService>,
        dialog: Option<&Arc<DialogService>>,
    ) -> Arc<ToolExecutor> {
        let executor = Arc::new_cyclic(|me| ToolExecutor {
            me: me.clone(),
            layer: Arc::downgrade(layer),
            mcp: Arc::downgrade(mcp),
            dialog: dialog.map(Arc::downgrade).unwrap_or_default(),
            reporter: OnceLock::new(),
            staged: Mutex::new(HashMap::new()),
            asked: Mutex::new(HashMap::new()),
            runs: Mutex::new(HashMap::new()),
            told: Mutex::new(HashMap::new()),
            waiting: Mutex::new(HashMap::new()),
            asking: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
        });
        layer.add_executor(executor.clone());
        let background: Arc<dyn crate::talk::executor::Background> = executor.clone();
        layer.set_background(&background);
        mcp.attach_runner(executor.clone());
        // The windows of the servers' tools write into this talk (docs/plans/mcp-apps.md, stage 3).
        mcp.attach_talk(layer, dialog);
        executor
    }

    fn report(&self, report: Report) {
        if let Some(reporter) = self.reporter.get() {
            reporter(TOOL_EXECUTOR, report);
        }
    }

    /// The work for a call: at once, or in the queue when three go on. The phrase the conversation hears.
    fn start_work(&self, layer: &TalkLayer, origin: Origin, call: BackgroundCall) -> Result<String, String> {
        let lang = layer.lang(&origin.device);
        let title = title_of(&call);
        let wait = layer.works.may_start_kind(TOOL, &origin, false, now_ms()).is_err();
        let work = layer.works.create(NewWork {
            kind: TOOL,
            face: None,
            executor: TOOL_EXECUTOR.into(),
            target: None,
            title: title.clone(),
            brief: format!("{} · {}", call.server_title, call.tool_title),
            origin,
            again: false,
        });
        locked(&self.staged).insert(work.id.clone(), call);
        if wait {
            layer.enqueue(&work, None);
            return Ok(layer.said_waiting(&work, None, lang));
        }
        let work = layer.launch(work).map_err(|refusal| format!("{refusal:?}"))?;
        Ok(fill(pack::of(lang).work.background.started, &[("title", &work.title)]))
    }

    /// The answer to «Запуск платный: … Запускать?»: the run on «да», nothing on anything else.
    pub fn answer_paid(&self, origin: Origin, key: &str, yes: bool) -> String {
        let Some(layer) = self.layer.upgrade() else { return String::new() };
        let words = &pack::of(layer.lang(&origin.device)).work.background;
        let waited = locked(&self.asked).remove(key);
        let Some((call, _)) = waited.filter(|(_, asked)| asked.elapsed() < ASKED_FOR) else {
            return pack::of(layer.lang(&origin.device)).work.say.what.to_string();
        };
        if !yes {
            return words.not_run.to_string();
        }
        // The run is the person's who answered, said where the question was.
        let origin_device = origin.device.clone();
        let origin = call.origin.clone().map(|asked| Origin { who: origin.who.clone().or(asked.who), ..asked });
        self.start_work(&layer, origin.unwrap_or_else(|| Origin::computer(Activator::Button)), call)
            .unwrap_or_else(|why| fill(pack::of(layer.lang(&origin_device)).work.say.failed, &[("why", &why)]))
    }

    /// «Подробнее» to a retelling that was cut.
    pub fn more(&self, work: &Work) -> Option<String> {
        let target = work.target.as_deref()?;
        locked(&self.told).get(target).and_then(|told| told.more.clone())
    }

    /// The call and its follow-up, on the gateway's workers; its end reported to the layer.
    async fn run(
        self: Arc<Self>,
        target: String,
        title: String,
        lang: &'static str,
        call: BackgroundCall,
        run: Arc<Run>,
    ) {
        let cancel = run.cancel.clone();
        let deadline = tokio::time::Instant::now() + WORK_LIMIT;
        let words = &pack::of(lang).work.background;
        *locked(&run.step) = Some(words.waiting_answer.to_string());
        let Some(mcp) = self.mcp.upgrade() else { return };
        // The server's questions during the call go to this work: asked by voice, yes or no.
        mcp.ask_through(&call.server_id, Some(self.asker(&target, &call.server_title)));
        locked(&self.asking).insert(target.clone(), call.server_id.clone());
        let whose =
            self.owner_of(&target).map(|owner| Whose { owner, thread: None, from: Some(call.server_title.clone()) });
        let calling =
            mcp.call_in_background(&call.server_id, &call.tool, call.input.clone(), &cancel, BACKGROUND_WAIT, whose);
        let first = tokio::select! {
            outcome = calling => outcome,
            _ = tokio::time::sleep_until(deadline) => Err(words.too_long.to_string()),
        };
        if cancel.is_cancelled() {
            return self.end(&target, WorkState::Stopped, Told::default());
        }
        let first = match first {
            Ok(outcome) if !outcome.is_error => outcome,
            Ok(outcome) => return self.end(&target, WorkState::Failed, failed(&outcome.content)),
            Err(why) => return self.end(&target, WorkState::Failed, failed(&why)),
        };
        self.gave(&target, &first.given);
        let mut data = first.content.clone();
        let follow =
            self.follow(&mcp, &call.server_id, &target, &title, lang, &first.content, &mut data, &run, deadline);
        let (summary, more) = match follow.await {
            Some(text) => crate::talk::task_work::split_summary(&text),
            None if cancel.is_cancelled() => return self.end(&target, WorkState::Stopped, Told::default()),
            None => (None, None),
        };
        let data = Some(data.chars().take(DATA_LIMIT).collect::<String>()).filter(|data| !data.trim().is_empty());
        self.end(&target, WorkState::Ready, Told { summary, more, data, error: None });
    }

    /// The way a server's question reaches the person while this work runs: the work's question, field by field,
    /// answered by the home's admin (docs/plans/mcp-apps.md, stage 0).
    fn asker(&self, target: &str, server: &str) -> super::mcp_service::Asker {
        let (me, target, who) = (self.me.clone(), target.to_string(), server.to_string());
        Arc::new(move |form: Form| {
            let (me, target, who) = (me.clone(), target.clone(), who.clone());
            Box::pin(async move { me.upgrade()?.ask_form(&target, &who, form).await })
                as BoxFuture<'static, Option<serde_json::Map<String, Value>>>
        })
    }

    /// A server's form as the work's questions, one field after another in the server's order: a choice as its
    /// options, yes or no as itself, words and numbers in the chat's field; by voice only yes or no. A reply that does
    /// not fit is asked once more with the reason. The answer in the schema's types, or None — declined, unanswered,
    /// or a field that cannot be asked.
    async fn ask_form(&self, target: &str, who: &str, form: Form) -> Option<serde_json::Map<String, Value>> {
        let fields = fields_of(&form)?;
        let message = form.message.trim();
        let mut answers = serde_json::Map::new();
        if fields.is_empty() {
            // A confirmation: «да» goes on, anything else declines.
            let reply = self.ask_one(target, who, message, None, false).await?;
            return (reply == Reply::Yes).then_some(answers);
        }
        let only = fields.len() == 1;
        for field in &fields {
            let question = question_of(message, field, only);
            let mut again: Option<String> = None;
            let value = loop {
                let text = match &again {
                    Some(why) => format!("{why} {question}"),
                    None => question.clone(),
                };
                let reply = self.ask_one(target, who, &text, field.ask.expects(), field.default.is_some()).await?;
                match took(field, reply) {
                    Took::Value(value) => break value,
                    Took::Again(why) if again.is_none() => again = Some(why),
                    Took::Again(_) | Took::Declined => return None,
                }
            };
            answers.insert(field.name.clone(), value);
        }
        Some(answers)
    }

    /// One question of a server's form as the work's question, and the person's reply; None — the work ended or
    /// nobody answered in time.
    async fn ask_one(
        &self,
        target: &str,
        who: &str,
        text: &str,
        expects: Option<Expects>,
        default: bool,
    ) -> Option<Reply> {
        let layer = self.layer.upgrade()?;
        // The reply before is still being put down: the talk clears the work's question after this executor took
        // the answer (ready.rs), and it would clear the next question with it.
        let settle = tokio::time::Instant::now() + SETTLE_WAIT;
        while layer.works.going_on(TOOL_EXECUTOR, target)?.question.is_some() && tokio::time::Instant::now() < settle {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let (answer, answered) = tokio::sync::oneshot::channel();
        locked(&self.waiting).insert(target.to_string(), Waiting { expects: expects.clone(), default, answer });
        layer.ask_on(TOOL_EXECUTOR, target, who, text, expects, None, ELICIT_WAIT);
        let reply = tokio::time::timeout(ELICIT_WAIT, answered).await;
        locked(&self.waiting).remove(target);
        reply.ok()?.ok()
    }

    fn end(&self, target: &str, state: WorkState, told: Told) {
        if let Some(server) = locked(&self.asking).remove(target) {
            if let Some(mcp) = self.mcp.upgrade() {
                mcp.ask_through(&server, None);
            }
        }
        locked(&self.waiting).remove(target);
        locked(&self.runs).remove(target);
        locked(&self.told).insert(target.to_string(), told);
        self.report(Report::Ended { target: target.to_string(), state, line: None, title: None });
    }

    /// The follow-up: the model reads the first result and goes on with the reading tools of the same server and
    /// `wait`, then answers in words — the retelling. None without a model, or when it was cancelled.
    #[allow(clippy::too_many_arguments)]
    async fn follow(
        &self,
        mcp: &Arc<McpService>,
        server_id: &str,
        target: &str,
        title: &str,
        lang: &'static str,
        first: &str,
        data: &mut String,
        run: &Run,
        deadline: tokio::time::Instant,
    ) -> Option<String> {
        let dialog = self.dialog.upgrade().filter(|dialog| dialog.enabled())?;
        let words = &pack::of(lang).work.background;
        let offer = mcp.follow_up_offer(server_id, self.owner_of(target));
        let mut tools: Vec<LlmTool> = offer.as_ref().map(|offer| offer.tools.clone()).unwrap_or_default();
        if !tools.is_empty() {
            tools.push(wait_tool());
        }
        let system = format!(
            "{}\n\n{}",
            fill(words.follow_prompt, &[("title", title)]),
            fill(words.summary_prompt, &[("title", title), ("lang", words.language)])
        );
        // The router's deal of each round goes to this work (app.rs, `work:<executor>:<target>`).
        let key = format!("work:{TOOL_EXECUTOR}:{target}");
        let mut messages = vec![LlmMessage::User(format!("{}\n\n{}", title, cut(first, READ_LIMIT)))];
        for round in 0..=FOLLOW_ROUNDS {
            if run.cancel.is_cancelled() {
                return None;
            }
            // The last round, or past the time: words only.
            let offered = if round == FOLLOW_ROUNDS || tokio::time::Instant::now() >= deadline {
                Vec::new()
            } else {
                tools.clone()
            };
            let words_only = offered.is_empty();
            let turn = tokio::select! {
                turn = dialog.background_round(&key, system.clone(), messages.clone(), offered, run.cancel.clone()) => turn,
                _ = run.cancel.cancelled() => return None,
            };
            let turn = match turn {
                Ok(turn) => turn,
                Err(error) => {
                    tracing::warn!(target: "talk", "background work {target}: the model failed: {error}");
                    return None;
                }
            };
            if let (Some(usage), Some(layer)) = (turn.usage.as_ref(), self.layer.upgrade()) {
                layer.spent(TOOL_EXECUTOR, target, usage);
            }
            if turn.tool_calls.is_empty() || words_only {
                let text = turn.content.trim().to_string();
                return Some(text).filter(|text| !text.is_empty());
            }
            let calls = turn.tool_calls.clone();
            messages.push(LlmMessage::Assistant(turn));
            let mut results = Vec::new();
            for call in calls {
                let content = self.follow_call(offer.as_ref(), target, &call, run, lang).await;
                if run.cancel.is_cancelled() {
                    return None;
                }
                let (content, is_error) = content;
                if !is_error && call.name != WAIT {
                    *data = content.clone();
                }
                results.push(ToolResult {
                    id: call.id.clone(),
                    content: cut(&content, READ_LIMIT),
                    is_error,
                    ..ToolResult::default()
                });
            }
            messages.push(LlmMessage::Tool(results));
        }
        None
    }

    /// The person this work is for, as the chats name owners.
    fn owner_of(&self, target: &str) -> Option<String> {
        let layer = self.layer.upgrade()?;
        let work = layer.works.of_target(TOOL_EXECUTOR, target)?;
        Some(layer.chat()?.owner_of_work(&work))
    }

    /// What the tool gave beside its words: things this work made, results of its task.
    fn gave(&self, target: &str, given: &[crate::talk::given::Piece]) {
        if let Some(layer) = self.layer.upgrade() {
            for piece in given {
                layer.gave(TOOL_EXECUTOR, target, piece);
            }
        }
    }

    /// One call of the follow-up: `wait`, or a reading tool of the server.
    async fn follow_call(
        &self,
        offer: Option<&crate::mcp::McpOffer>,
        target: &str,
        call: &ToolCall,
        run: &Run,
        lang: &'static str,
    ) -> (String, bool) {
        if call.name == WAIT {
            let seconds = call.input.get("seconds").and_then(Value::as_u64).unwrap_or(20).clamp(1, WAIT_MAX_S);
            *locked(&run.step) = Some(pack::of(lang).work.background.still_working.to_string());
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(seconds)) => {}
                _ = run.cancel.cancelled() => {}
            }
            return (format!("waited {seconds} s"), false);
        }
        let Some(offer) = offer.filter(|offer| offer.owns(&call.name)) else {
            return (format!("error: {} is not available here", call.name), true);
        };
        *locked(&run.step) = Some(pack::of(lang).work.background.checking.to_string());
        match offer.run(call, &run.cancel, None).await {
            Ok(outcome) => {
                self.gave(target, &outcome.given);
                (outcome.content, outcome.is_error)
            }
            Err(_) => (String::from("cancelled"), true),
        }
    }
}

impl BackgroundRunner for ToolExecutor {
    fn begin(&self, call: BackgroundCall) -> ToolOutcome {
        let Some(layer) = self.layer.upgrade() else {
            return ToolOutcome::error("error: background work is not available now");
        };
        let origin = call.origin.clone().unwrap_or_else(|| Origin::computer(Activator::Button));
        let words = &pack::of(layer.lang(&origin.device)).work.background;
        if call.paid {
            let key = format!("run{}", self.next.fetch_add(1, Ordering::Relaxed));
            let question = fill(words.paid, &[("title", &title_of(&call))]);
            locked(&self.asked).retain(|_, (_, asked)| asked.elapsed() < ASKED_FOR);
            locked(&self.asked).insert(key.clone(), (call, Instant::now()));
            let pending = Pending { question: Some(question.clone()), ..Pending::default() };
            layer.asked.ask_with(&origin.device, &key, Kind::Run, pending);
            // Its yes may come in living words: the model that would read them is checked by then (talk/allow.rs).
            layer.seat_check(duowave_brain::sense::Kind::Allow);
            return ToolOutcome::spoken(question);
        }
        match self.start_work(&layer, origin, call) {
            Ok(phrase) => ToolOutcome::spoken(phrase),
            Err(why) => ToolOutcome::error(format!("error: {why}")),
        }
    }
}

impl Executor for ToolExecutor {
    fn name(&self) -> &'static str {
        TOOL_EXECUTOR
    }

    fn listen(&self, reports: Reporter) {
        let _ = self.reporter.set(reports);
    }

    fn start(&self, work: &Work) -> Result<Started, String> {
        let call =
            locked(&self.staged).remove(&work.id).ok_or_else(|| "nothing to run: the call was lost".to_string())?;
        let target = format!("call{}", work.id);
        let run = Arc::new(Run { cancel: CancellationToken::new(), step: Mutex::new(None) });
        locked(&self.runs).insert(target.clone(), run.clone());
        let (Some(me), Ok(handle)) = (self.me.upgrade(), tokio::runtime::Handle::try_current()) else {
            return Err("no runtime for a background work".into());
        };
        let lang = self.layer.upgrade().map(|layer| layer.lang_of_work(work)).unwrap_or("ru");
        handle.spawn(me.run(target.clone(), work.title.clone(), lang, call, run));
        Ok(Started { target, title: work.title.clone(), note: None })
    }

    fn add(&self, _work: &Work, _text: &str) -> bool {
        false
    }

    fn thing(&self, _name: &str) -> Option<Started> {
        None
    }

    fn open<'a>(&'a self, target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
        let lang = self
            .layer
            .upgrade()
            .and_then(|layer| layer.works.of_target(TOOL_EXECUTOR, target).map(|work| layer.lang_of_work(&work)))
            .unwrap_or("ru");
        async move { Err(Closed::Failed(pack::of(lang).work.background.no_add.to_string())) }.boxed()
    }

    fn status(&self, _work: &Work) -> Option<Doing> {
        Some(Doing::Thinking)
    }

    fn details(&self, work: &Work) -> Option<String> {
        let target = work.target.as_deref()?;
        if let Some(run) = locked(&self.runs).get(target) {
            return locked(&run.step).clone();
        }
        let told = locked(&self.told).get(target).cloned()?;
        match (told.summary, told.more, told.error) {
            (_, _, Some(error)) => Some(error),
            (Some(summary), Some(more), _) => Some(format!("{summary} {more}")),
            (Some(summary), None, _) => Some(summary),
            _ => None,
        }
    }

    fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
        async { Facts::default() }.boxed()
    }

    fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
        async { Ok(Put::Shown { open: false }) }.boxed()
    }

    fn stop(&self, work: &Work) -> bool {
        let Some(target) = work.target.as_deref() else { return false };
        match locked(&self.runs).get(target) {
            Some(run) => {
                run.cancel.cancel();
                true
            }
            None => false,
        }
    }

    fn told(&self, work: &Work) -> Option<Told> {
        locked(&self.told).get(work.target.as_deref()?).cloned()
    }

    /// The person's yes or no to the server's question the work waits on.
    fn answer_question(&self, work: &Work, yes: bool) -> Result<(), NotAnswered> {
        self.answer_reply(work, if yes { Reply::Yes } else { Reply::No })
    }

    /// The person's reply to the server's question the work waits on (docs/plans/mcp-apps.md, stage 0): an option, words,
    /// yes or no. «Нет» always goes; «да» to a choice or a field only takes the field's default, so a voice without
    /// buttons is sent to the panel's (`Dangerous`: «только кнопкой в пульте»); a reply of another kind is not taken.
    fn answer_reply(&self, work: &Work, reply: Reply) -> Result<(), NotAnswered> {
        let target = work.target.as_deref().ok_or(NotAnswered::Gone)?;
        let mut waiting = locked(&self.waiting);
        let asked = waiting.get(target).ok_or(NotAnswered::Gone)?;
        let fits = match (&reply, &asked.expects) {
            (Reply::No, _) | (Reply::Yes, None | Some(Expects::YesNo)) => true,
            (Reply::Yes, Some(_)) if asked.default => true,
            (Reply::Yes, Some(_)) => return Err(NotAnswered::Dangerous),
            (Reply::Choice(at), Some(Expects::Choice { options })) => *at < options.len(),
            (Reply::Free(text), Some(Expects::Choice { .. } | Expects::Free)) => !text.trim().is_empty(),
            _ => false,
        };
        if !fits {
            return Err(NotAnswered::Gone);
        }
        let asked = waiting.remove(target).ok_or(NotAnswered::Gone)?;
        asked.answer.send(reply).map_err(|_| NotAnswered::Gone)
    }
}

/// The follow-up's own tool: a pause before the next check.
const WAIT: &str = "wait";

fn wait_tool() -> LlmTool {
    LlmTool {
        name: WAIT.into(),
        description: "Wait before checking again how the service's run goes: up to 60 seconds.".into(),
        parameters: json!({
            "type": "object",
            "properties": { "seconds": { "type": "integer", "minimum": 1, "maximum": WAIT_MAX_S } },
            "required": ["seconds"],
        }),
    }
}

/// The job's name: the model's `_title`, else the tool's title.
fn title_of(call: &BackgroundCall) -> String {
    let title = call.title.clone().unwrap_or_else(|| format!("{}: {}", call.server_title, call.tool_title));
    let mut chars = title.trim().chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => call.tool.clone(),
    }
}

/// Why a call failed, short: «сервис ответил ошибкой: …» is said aloud.
fn failed(why: &str) -> Told {
    let why = why.trim().trim_start_matches("error:").trim();
    let short: String = why.split_whitespace().take(8).collect::<Vec<_>>().join(" ");
    Told { error: Some(short.trim_end_matches(['.', ',', ';', ':']).to_string()), ..Told::default() }
}

/// A text at most `limit` bytes, cut at a char.
fn cut(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

impl crate::talk::executor::Background for ToolExecutor {
    fn answer_paid(&self, origin: Origin, key: &str, yes: bool) -> String {
        ToolExecutor::answer_paid(self, origin, key, yes)
    }

    fn more(&self, work: &Work) -> Option<String> {
        ToolExecutor::more(self, work)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::principal::user_principal;
    use crate::core::identity::Role;
    use crate::mcp::mcp_service::tests::{input, ready, setup, until};
    use crate::mcp::mcp_service::ToolChange;
    use crate::mcp::OfferOptions;
    use crate::talk::asked::Kind;
    use crate::talk::ready::Answer;
    use crate::talk::COMPUTER;

    /// A server with the fixture's tools, its `slow` (three seconds) marked as the test says, and a layer with the
    /// executor; no model — the result comes without a retelling.
    async fn background(marks: serde_json::Value) -> (crate::mcp::mcp_service::tests::Setup, Arc<TalkLayer>) {
        background_with(marks, None).await
    }

    async fn background_with(
        marks: serde_json::Value,
        dialog: Option<&Arc<DialogService>>,
    ) -> (crate::mcp::mcp_service::tests::Setup, Arc<TalkLayer>) {
        let s = setup();
        let (router, _) = crate::mcp::fixtures::legacy_http();
        let base = crate::mcp::fixtures::spawn(router).await;
        let address = format!("{base}/mcp");
        let server =
            s.mcp.add(&input(json!({ "transport": "http", "title": "Fixture", "url": address })), None).unwrap();
        ready(&s.mcp, &server.id).await;
        let mut change = json!({ "on": true });
        change.as_object_mut().unwrap().extend(marks.as_object().unwrap().clone());
        let change: ToolChange = serde_json::from_value(change).unwrap();
        s.mcp.set_tool(&server.id, "slow", &change, None).unwrap();
        let on: ToolChange = serde_json::from_value(json!({ "on": true })).unwrap();
        s.mcp.set_tool(&server.id, "echo", &on, None).unwrap();
        s.mcp.set_tool(&server.id, "add_note", &on, None).unwrap();
        let layer = TalkLayer::new(None, EventBus::new());
        ToolExecutor::new(&layer, &s.mcp, dialog);
        (s, layer)
    }

    fn slow_call() -> ToolCall {
        let input = json!({ "_title": "медленное дело" }).as_object().unwrap().clone();
        ToolCall { id: "c1".into(), name: "mcp_fixture__slow".into(), input, error: None, written: None }
    }

    fn offer(s: &crate::mcp::mcp_service::tests::Setup) -> crate::mcp::McpOffer {
        let admin = user_principal("u1", "admin", Role::Admin, None);
        s.mcp.offer(&admin, OfferOptions { voice: false, capability_allowed: None }).unwrap()
    }

    #[tokio::test]
    async fn a_background_tool_answers_at_once_and_its_result_comes_as_a_work() {
        let (s, layer) = background(json!({ "background": true })).await;
        let offer = offer(&s);
        assert!(offer.background("mcp_fixture__slow"));
        let tool = offer.tools.iter().find(|tool| tool.name == "mcp_fixture__slow").unwrap();
        assert!(tool.description.contains("Работает в фоне"), "the model knows the result comes later");
        assert_eq!(tool.parameters["properties"]["_title"]["type"], json!("string"));
        let began = Instant::now();
        let origin = Origin::computer(Activator::Text);
        let outcome = offer.run(&slow_call(), &CancellationToken::new(), Some(origin)).await.unwrap();
        assert!(began.elapsed() < Duration::from_secs(2), "not awaited: the server takes three seconds");
        assert!(outcome.spoken);
        assert_eq!(outcome.content, "Запущено: Медленное дело. Скажу, когда будет готово.");
        let work = layer.works().all(None, None).remove(0);
        assert_eq!((work.kind.as_str(), work.executor.as_str()), (TOOL, TOOL_EXECUTOR));
        assert!(work.going());
        assert_eq!(work.title, "Медленное дело");
        let id = work.id.clone();
        let done = || layer.works().get(&id).is_some_and(|work| work.state == WorkState::Done);
        until("the work is done", done, Duration::from_secs(10)).await;
        let result = layer.works().get(&id).unwrap().result.unwrap();
        assert_eq!(result.line, "Медленное дело: готово. Подробности в чате.");
        assert_eq!(result.data.as_deref(), Some("slow done"));
        s.mcp.shutdown().await;
    }

    #[tokio::test]
    async fn the_follow_up_reads_with_the_same_servers_reading_tools_and_its_words_are_the_retelling() {
        use crate::dialog::dialog_service::tests::{scripted, words};
        use crate::dialog::llm::{AssistantTurn, LlmEvent};
        let (model, dialog) = scripted(Box::new(|n, _| match n {
            0 => {
                let input = json!({ "text": "данные" }).as_object().unwrap().clone();
                let call =
                    ToolCall { id: "f1".into(), name: "mcp_fixture__echo".into(), input, error: None, written: None };
                let turn = AssistantTurn { tool_calls: vec![call], ..AssistantTurn::default() };
                vec![Ok(LlmEvent::Turn(turn))]
            }
            _ => words("Найдено три позиции. Первая дешевле всех. Вторая с доставкой. Третьей нет в наличии."),
        }));
        let (s, layer) = background_with(json!({ "background": true }), Some(&dialog)).await;
        let origin = Origin::computer(Activator::Text);
        offer(&s).run(&slow_call(), &CancellationToken::new(), Some(origin.clone())).await.unwrap();
        let id = layer.works().all(None, None).remove(0).id;
        let done = || layer.works().get(&id).is_some_and(|work| work.state == WorkState::Done);
        until("the work is done", done, Duration::from_secs(10)).await;
        let offered: Vec<String> =
            model.requests.lock().unwrap()[0].tools.iter().map(|tool| tool.name.clone()).collect();
        assert_eq!(offered, ["mcp_fixture__echo", "wait"], "only what reads, and the pause");
        let work = layer.works().get(&id).unwrap();
        let result = work.result.clone().unwrap();
        assert_eq!(result.data.as_deref(), Some("echo: данные"), "the data the follow-up fetched");
        assert_eq!(result.summary.as_deref(), Some("Найдено три позиции. Первая дешевле всех."));
        assert_eq!(
            result.line, "Готово. Найдено три позиции. Первая дешевле всех. Рассказать подробнее?",
            "the retelling tells which work it was; one pointer: more is told aloud, so the panel is not named (R2 of \
             the hand check of 11.12)"
        );
        assert_eq!(work.question.as_ref().and_then(|question| question.kind), Some(Kind::More));
        let more = layer.answer(origin.clone(), &id, Kind::More, false, Answer::Yes).await;
        assert_eq!(more, "Вторая с доставкой. Третьей нет в наличии.");
        assert_eq!(layer.answer(origin, &id, Kind::More, false, Answer::No).await, "Хорошо.");
        s.mcp.shutdown().await;
    }

    #[tokio::test]
    async fn a_paid_run_is_asked_first_and_stop_cancels_it() {
        let (s, layer) = background(json!({ "background": true, "paid": true })).await;
        let origin = Origin::computer(Activator::Text).from_place(crate::core::danger::Place::Window);
        let outcome = offer(&s).run(&slow_call(), &CancellationToken::new(), Some(origin.clone())).await.unwrap();
        assert_eq!(outcome.content, "Запуск платный: Медленное дело. Запускать?");
        assert!(layer.works().all(None, None).is_empty(), "no work until «да»");
        let question = layer.asked.open(COMPUTER).unwrap();
        assert_eq!(question.kind, Kind::Run);
        let said = layer.answer(origin.clone(), &question.work, Kind::Run, false, Answer::No).await;
        assert_eq!(said, "Хорошо, не запускаю.");
        assert!(layer.works().all(None, None).is_empty());

        offer(&s).run(&slow_call(), &CancellationToken::new(), Some(origin.clone())).await.unwrap();
        let question = layer.asked.open(COMPUTER).unwrap();
        let said = layer.answer(origin.clone(), &question.work, Kind::Run, false, Answer::Yes).await;
        assert_eq!(said, "Запущено: Медленное дело. Скажу, когда будет готово.");
        let work = layer.works().all(None, None).remove(0);
        let status = layer.act(&origin, "status", None).await.unwrap();
        assert!(status.starts_with("Медленное дело: идёт"), "{status}");
        let stopped = layer.act(&origin, "stop", None).await.unwrap();
        assert_eq!(stopped, "Остановлено: Медленное дело.");
        let id = work.id.clone();
        let stopped = || layer.works().get(&id).is_some_and(|work| work.state == WorkState::Stopped);
        until("the work is stopped", stopped, Duration::from_secs(5)).await;
        s.mcp.shutdown().await;
    }

    /// A server's question during a background call (elicitation, stage 8 of docs/plans/work-systems.md): the work's
    /// question by voice, the admin's «да» goes back as the answer; with no background work on the server it is
    /// declined. A question of words is the chat's field (docs/plans/mcp-apps.md, stage 0).
    #[tokio::test]
    async fn a_servers_question_during_a_background_call_is_the_works_question() {
        let (s, layer) = background(json!({ "background": true })).await;
        let server = s.mcp.view().servers[0].id.clone();
        let schema = json!({ "type": "object", "properties": { "go": { "type": "boolean" } } });
        assert_eq!(s.mcp.elicit_for_tests(&server, "Продолжить?", schema.clone()).await, None, "no work waits");
        let origin = Origin::computer(Activator::Text);
        offer(&s).run(&slow_call(), &CancellationToken::new(), Some(origin.clone())).await.unwrap();
        let work = layer.works().all(None, None).remove(0);
        let mcp = s.mcp.clone();
        let (at, ask) = (server.clone(), schema.clone());
        let asked =
            tokio::spawn(async move { mcp.elicit_for_tests(&at, "Взять платный тариф?", ask).await });
        let id = work.id.clone();
        let asks = || {
            layer
                .works()
                .get(&id)
                .and_then(|work| work.question)
                .is_some_and(|question| question.kind == Some(Kind::Permission))
        };
        until("the question is the work's", asks, Duration::from_secs(5)).await;
        let question = layer.works().get(&work.id).unwrap().question.unwrap();
        assert_eq!(question.text, "Fixture спрашивает: Взять платный тариф?");
        let mut admin = origin.clone();
        admin.role = Some(Role::Admin);
        layer.answer(admin, &work.id, Kind::Permission, false, Answer::Yes).await;
        assert_eq!(asked.await.unwrap(), Some(serde_json::Map::from_iter([("go".to_string(), json!(true))])));
        let free = json!({ "type": "object", "properties": { "city": { "type": "string" } } });
        let mcp = s.mcp.clone();
        let asked = tokio::spawn(async move { mcp.elicit_for_tests(&server, "Какой город?", free).await });
        let field =
            || layer.works().get(&id).and_then(|work| work.question).filter(|question| question.text.contains("город"));
        until("the question of words is the work's", || field().is_some(), Duration::from_secs(5)).await;
        assert_eq!(field().unwrap().expects, Some(Expects::Free), "the chat's field");
        let mut admin = origin.clone();
        admin.role = Some(Role::Admin);
        layer.reply_work(admin, &work.id, Reply::Free("Казань".into())).await;
        assert_eq!(asked.await.unwrap(), Some(serde_json::Map::from_iter([("city".to_string(), json!("Казань"))])));
        s.mcp.shutdown().await;
    }

    /// A layer with the executor and one of its works going on a target, no server call under it: the test asks the
    /// server's forms on it itself.
    fn asking() -> (crate::mcp::mcp_service::tests::Setup, Arc<TalkLayer>, Arc<ToolExecutor>, Work) {
        let s = setup();
        let layer = TalkLayer::new(None, EventBus::new());
        let executor = ToolExecutor::new(&layer, &s.mcp, None);
        let work = layer.works.create(NewWork {
            kind: TOOL,
            face: None,
            executor: TOOL_EXECUTOR.into(),
            target: None,
            title: "Подписка".into(),
            brief: String::new(),
            origin: Origin::computer(Activator::Text),
            again: false,
        });
        let target = format!("call{}", work.id);
        let work = layer
            .works
            .update(&work.id, |work| {
                work.target = Some(target);
                work.state = WorkState::Working;
            })
            .unwrap();
        (s, layer, executor, work)
    }

    /// The work's question once it is a new one.
    async fn next_question(layer: &TalkLayer, id: &str, before: &str) -> crate::talk::works::Question {
        let fresh = || layer.works().get(id).and_then(|work| work.question).filter(|question| question.text != before);
        until("the next question", || fresh().is_some(), Duration::from_secs(5)).await;
        fresh().unwrap()
    }

    #[tokio::test]
    async fn a_servers_form_is_asked_field_by_field_in_its_order_and_answered_in_its_types() {
        let (_s, layer, executor, work) = asking();
        let schema = json!({
            "type": "object",
            "properties": {
                "seats": { "type": "integer", "title": "Сколько мест", "minimum": 1, "maximum": 10 },
                "plan": { "type": "string", "title": "Тариф", "oneOf": [
                    { "const": "base", "title": "Базовый" }, { "const": "pro", "title": "Про" }
                ] },
                "extras": { "type": "array", "title": "Добавки", "items": { "type": "string", "enum": ["backup", "support"] } },
                "monthly": { "type": "boolean", "title": "Платить помесячно" },
            },
            "required": ["plan", "seats"],
        });
        let order = ["plan", "seats", "extras", "monthly"].map(String::from).to_vec();
        let form = Form { message: "Оформляю подписку.".into(), schema, order };
        let (asker, target) = (executor.clone(), work.target.clone().unwrap());
        let asked = tokio::spawn(async move { asker.ask_form(&target, "Fixture", form).await });
        let mut admin = Origin::computer(Activator::Text);
        admin.role = Some(Role::Admin);

        let plan = next_question(&layer, &work.id, "").await;
        assert_eq!(plan.text, "Fixture спрашивает: Оформляю подписку. Тариф?");
        assert_eq!(plan.expects, Some(Expects::Choice { options: vec!["Базовый".into(), "Про".into()] }));
        let said = layer.answer(admin.clone(), &work.id, Kind::Permission, false, Answer::Yes).await;
        assert_eq!(said, "Это разрешают только кнопкой в пульте.", "a choice without a default is not a «да»");
        layer.reply_work(admin.clone(), &work.id, Reply::Choice(1)).await;

        let seats = next_question(&layer, &work.id, &plan.text).await;
        assert_eq!(seats.text, "Fixture спрашивает: Оформляю подписку. Сколько мест?");
        assert_eq!(seats.expects, Some(Expects::Free));
        layer.reply_work(admin.clone(), &work.id, Reply::Free("2,5".into())).await;
        let again = next_question(&layer, &work.id, &seats.text).await;
        assert_eq!(again.text, "Fixture спрашивает: Нужно целое число. Оформляю подписку. Сколько мест?");
        layer.reply_work(admin.clone(), &work.id, Reply::Free(" 3 ".into())).await;

        let extras = next_question(&layer, &work.id, &again.text).await;
        assert_eq!(extras.expects, Some(Expects::Choice { options: vec!["backup".into(), "support".into()] }));
        layer.reply_work(admin.clone(), &work.id, Reply::Free("Support".into())).await;

        let monthly = next_question(&layer, &work.id, &extras.text).await;
        assert_eq!(monthly.expects, None, "yes or no");
        layer.answer(admin.clone(), &work.id, Kind::Permission, false, Answer::No).await;

        let answer = asked.await.unwrap().unwrap();
        assert_eq!(
            Value::Object(answer),
            json!({ "plan": "pro", "seats": 3, "extras": ["support"], "monthly": false }),
            "each field in the schema's type"
        );
    }

    #[tokio::test]
    async fn a_form_is_declined_on_a_no_to_a_field_and_a_second_wrong_reply() {
        let (_s, layer, executor, work) = asking();
        let target = work.target.clone().unwrap();
        let mut admin = Origin::computer(Activator::Text);
        admin.role = Some(Role::Admin);
        let form = |schema: Value| Form { message: "Нужны данные".into(), order: Vec::new(), schema };

        let city = form(json!({ "type": "object", "properties": { "city": { "type": "string" } } }));
        let (asker, at) = (executor.clone(), target.clone());
        let asked = tokio::spawn(async move { asker.ask_form(&at, "Fixture", city).await });
        let question = next_question(&layer, &work.id, "").await;
        assert_eq!(question.text, "Fixture спрашивает: Нужны данные: city?");
        layer.reply_work(admin.clone(), &work.id, Reply::No).await;
        assert_eq!(asked.await.unwrap(), None, "«нет» to a field declines the form");

        let mail = form(json!({ "type": "object", "properties": { "mail": { "type": "string", "format": "email" } } }));
        let (asker, at) = (executor.clone(), target.clone());
        let asked = tokio::spawn(async move { asker.ask_form(&at, "Fixture", mail).await });
        let first = next_question(&layer, &work.id, &question.text).await;
        layer.reply_work(admin.clone(), &work.id, Reply::Free("нет почты".into())).await;
        let again = next_question(&layer, &work.id, &first.text).await;
        assert!(again.text.contains("Нужен адрес почты."), "{}", again.text);
        layer.reply_work(admin.clone(), &work.id, Reply::Free("всё ещё нет".into())).await;
        assert_eq!(asked.await.unwrap(), None, "asked once more, then declined");

        let deep = form(json!({ "type": "object", "properties": { "where": { "type": "object" } } }));
        assert_eq!(executor.ask_form(&target, "Fixture", deep).await, None, "a field that cannot be asked");
    }

    #[test]
    fn reads_a_forms_fields_in_the_servers_order_with_their_kinds() {
        let form = Form {
            message: String::new(),
            schema: json!({ "type": "object", "properties": {
                "b": { "type": "string", "enum": ["x", "y"], "enumNames": ["Икс", "Игрек"], "default": "y" },
                "a": { "type": "number", "minimum": 0.5, "description": "Сумма" },
                "c": { "type": "array", "minItems": 2, "items": { "anyOf": [{ "const": "1", "title": "Один" }] } },
            } }),
            order: vec!["b".into(), "a".into()],
        };
        assert_eq!(fields_of(&form), None, "a list that needs two options is not asked");
        let mut form = form;
        form.schema["properties"].as_object_mut().unwrap().remove("c");
        let fields = fields_of(&form).unwrap();
        assert_eq!(fields.iter().map(|field| field.name.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        let choice = Ask::Choice {
            options: vec!["Икс".into(), "Игрек".into()],
            values: vec![json!("x"), json!("y")],
            many: false,
        };
        assert_eq!(fields[0].ask, choice);
        assert_eq!(took(&fields[0], Reply::Yes), Took::Value(json!("y")), "«да» takes the default");
        assert_eq!(took(&fields[0], Reply::Free("игрек".into())), Took::Value(json!("y")));
        assert_eq!(fields[1].label, "Сумма");
        assert_eq!(fields[1].ask, Ask::Number { integer: false, min: Some(0.5), max: None });
        assert_eq!(took(&fields[1], Reply::Free("1 200,75".into())), Took::Value(json!(1200.75)));
        assert_eq!(took(&fields[1], Reply::Free("0,1".into())), Took::Again("Нужно число не меньше 0.5.".into()));
        assert_eq!(took(&fields[1], Reply::Yes), Took::Declined, "no default");
        let empty =
            Form { message: "Подтвердить?".into(), schema: json!({ "type": "object" }), order: Vec::new() };
        assert_eq!(fields_of(&empty), Some(Vec::new()), "a confirmation");
    }

    #[test]
    fn the_retelling_says_two_sentences_and_keeps_the_rest_for_more() {
        let (summary, more) = crate::talk::task_work::split_summary(
            "48 отзывов. В основном хвалят десерты. Жалуются на очередь по утрам. Цены называют высокими.",
        );
        assert_eq!(summary.as_deref(), Some("48 отзывов. В основном хвалят десерты."));
        assert_eq!(more.as_deref(), Some("Жалуются на очередь по утрам. Цены называют высокими."));
        let (summary, more) = crate::talk::task_work::split_summary("Готово, 3 позиции.");
        assert_eq!(summary.as_deref(), Some("Готово, 3 позиции."));
        assert_eq!(more, None);
        let long = (1..=50).map(|n| format!("слово{n}")).collect::<Vec<_>>().join(" ");
        let (summary, more) = crate::talk::task_work::split_summary(&long);
        assert!(summary.unwrap().ends_with("слово40…"));
        assert!(more.unwrap().starts_with("слово41"));
        assert_eq!(crate::talk::task_work::split_summary("  "), (None, None));
    }

    #[test]
    fn a_failure_is_said_in_a_few_words() {
        let told = failed("error: the server did not answer (request timed out after a very long wait)");
        assert_eq!(told.error.as_deref(), Some("the server did not answer (request timed out"));
    }
}
