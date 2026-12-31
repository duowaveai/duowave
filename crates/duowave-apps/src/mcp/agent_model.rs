//! The model door for an agent (docs/plans/own-agent/home-agent.md, decisions 12–14, stage 1): an agent that holds no
//! key of an outside service — Hermes in its own machine on a Mac, or one the person connected by its address
//! (agent_link.rs) — thinks with «Мышление»'s model. It asks in OpenAI's chat format with its `vgw_` key, and DuoWave
//! answers with the model «Мозг» stands on and DuoWave's own key.
//!
//! - `POST /agent/v1/chat/completions`: OpenAI's chat in; out streamed (`stream: true`, server-sent chunks) or whole.
//!   The request is not passed on as it came: it is read into the dialog's own words (`LlmRequest`) and asked through
//!   the router's door (`DialogService::agent_turn`), so every provider of «Мышление» answers it — OpenAI-compatible,
//!   Claude, the ChatGPT plan, DuoWave's cloud — with their limits, «Выход в интернет» and «Запасная».
//! - `GET /agent/v1/models`: the two choices, `duowave/fast` and `duowave/smart`, with their context when it is known.
//! - Which model: `duowave/fast` — the fast profile's, `duowave/smart` — the smart one's, `<provider>/<model>` — that
//!   model of «Мышление» while its provider is there; anything else — the smart profile's.
//! - Each answer is a deal of the router on the seat «Агент», under `agent:<key id>`: «Расход» shows it.
//! - The agent's day has a budget, «Агент» (docs/plans/always-on.md, section 11): at 80% the router's table may name a
//!   cheaper model, at 100% the door refuses with 429 until tomorrow, and the person gets one line a day.
//! - The key needs the grant `agent.model`, and the call comes from this computer or the home network.
//! - Errors are in OpenAI's shape: before the stream with their status — the honest words when no model may be asked
//!   (503, a limit 429) —, in it as `data: {"error": …}`.
//! - What a provider adds to a turn and needs back with it (Claude's thinking, Gemini's signatures, DeepSeek's
//!   reasoning) has no place in OpenAI's format: it stays here, by the turn's calls, for the last turns, and goes back
//!   into the turn when the agent sends it again to the same model. A restart forgets it.
//! - Pictures in the person's messages (`image_url` parts with a `data:` address) go on to a model that sees them
//!   (docs/plans/chat-attach.md, section 8); a model that does not see gets the words only. A picture by a web address,
//!   sound and files are not passed on.
//! - A step of a connected agent's going task (agent_link.rs, `AgentLinks::at_step`) takes the person's words said
//!   while it works, as their message after its talk: the agent reads them at its next step, not after its whole run
//!   (М3 of docs/plans/continuous-talk-b9-fixes.md).

use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use futures::StreamExt;
use serde_json::{json, Map, Value};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::CancellationToken;

use super::agent_link::AgentLinks;
use crate::config::{DialogProvider, ModelProfile};
use crate::core::identity::permissions::AGENT_MODEL;
use crate::core::identity::Principal;
use crate::dialog::dialog_service::AgentTurn;
use crate::dialog::llm::brain::WORDS_PROVIDER;
use crate::dialog::llm::limits::asks_first;
use crate::dialog::llm::{
    AssistantTurn, LlmEvent, LlmMessage, LlmPicture, LlmRequest, LlmStream, LlmTool, LlmUsage, SpokenFailure, ToolCall,
    ToolCallCut, ToolChoice, ToolResult,
};
use crate::dialog::{BrainProfile, DialogContext, DialogService};
use crate::door::Urgency;
use crate::outbox::{sources, NewItem, Outbox, Why};
use crate::platform::http::{ApiError, Caller, Provides, RouteState, Uses, Zone};
use crate::router::budgets::Act;
use crate::router::{Outcome, Seat, Tokens};
use crate::secrets::SecretsService;
use crate::settings::definitions::BrainPick;
use crate::utils::time::now_ms;

/// The chat: OpenAI's path under the door's own.
pub const COMPLETIONS: &str = "/agent/v1/chat/completions";
/// The choices.
pub const MODELS: &str = "/agent/v1/models";
/// The fast profile's model, as an agent names it.
pub const FAST: &str = "duowave/fast";
/// The smart profile's model: also what an agent gets for a name the door does not know.
pub const SMART: &str = "duowave/smart";
/// The largest request read: an agent's long history with its tools' results. It is read once the key is let in.
const BODY_MAX: usize = 16 * 1024 * 1024;
/// A comment line this often while the model writes nothing; and the longest a stream waits for its first event before
/// it begins, so a failure before it still goes back with its status.
pub(super) const KEEPALIVE: Duration = Duration::from_secs(10);
/// The turns whose provider's parts are kept: the oldest go first.
const KEPT_TURNS: usize = 128;
/// The most those parts take in all, as JSON; a turn's parts larger than this are not kept.
const KEPT_BYTES: usize = 8 * 1024 * 1024;
/// The most of a provider's error an agent reads, in characters.
const ERROR_MAX: usize = 500;

/// The door's routes, for the gateway's router: `POST /agent/v1/chat/completions` and `GET /agent/v1/models`.
pub fn routes<S>() -> Router<S>
where
    S: RouteState
        + Provides<Arc<DialogService>>
        + Provides<Arc<crate::router::Router>>
        + Provides<Arc<SecretsService>>
        + Provides<Arc<Outbox>>
        + Provides<Arc<AgentLinks>>,
{
    Router::new().route(COMPLETIONS, post(completions)).route(MODELS, get(models))
}

/// The caller: from this computer or the home network, with a key that has `agent.model`.
fn allowed(caller: &Caller) -> Result<Principal, Refusal> {
    caller.zone_at_least(Zone::Home).map_err(Refusal::of_caller)?;
    caller.permitted(AGENT_MODEL).cloned().map_err(Refusal::of_caller)
}

/// `POST /agent/v1/chat/completions`: the turn, streamed or whole.
async fn completions(
    Uses(dialog): Uses<Arc<DialogService>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    Uses(router): Uses<Arc<crate::router::Router>>,
    Uses(outbox): Uses<Arc<Outbox>>,
    Uses(links): Uses<Arc<AgentLinks>>,
    caller: Caller,
    body: axum::body::Body,
) -> Response {
    let principal = match allowed(&caller) {
        Ok(principal) => principal,
        Err(refusal) => return refusal.response(),
    };
    let asked = match read(body).await {
        Ok(asked) => asked,
        Err(refusal) => return refusal.response(),
    };
    let mut context = context_of(&asked.model);
    let key = format!("agent:{}", principal.id);
    // The agent's day against «Агент»: a cheaper model at 80%, no turn at 100%.
    let (step, spent, budget) = day_of_agent(&router, &key);
    if matches!(step, Some(Act::Ask | Act::Stop)) {
        spent_line(&outbox, &principal, spent, budget);
        let words = crate::tr!(always_on::agent_s_budget);
        return Refusal::new(StatusCode::TOO_MANY_REQUESTS, "insufficient_quota", "budget_spent", words).response();
    }
    context.step = step;
    let Some(turn) = dialog.agent_turn(&key, &context, &asked.request) else {
        let words = crate::tr!(plugins::no_model_chosen);
        let refusal = Refusal::new(StatusCode::SERVICE_UNAVAILABLE, "server_error", "model_not_chosen", words);
        return refusal.response();
    };
    let mut request = asked.request;
    // The person's words for its going task, at this step (М3): before the provider's parts go back by their calls.
    let work = links.work_of_step(&principal.id, &request);
    links.at_step(&principal.id, &mut request);
    let before = natives().attach(&principal.id, &turn.answering(), &mut request);
    let cancel = CancellationToken::new();
    let mut events = turn.ask(request, cancel.clone());
    let profile = context.profile.unwrap_or(ModelProfile::Smart);
    let answer = Answer { turn, dialog, secrets, links, key: principal.id, work, profile, before };
    let model = if asked.model.is_empty() { SMART.to_string() } else { asked.model };
    if !asked.stream {
        return whole(&answer, events, &model).await;
    }
    // The first event, waited for a little: a failure before it goes back with its status, not as a chunk.
    let first = match tokio::time::timeout(KEEPALIVE, events.next()).await {
        Ok(Some(Err(error))) if error.downcast_ref::<ToolCallCut>().is_none() => {
            return answer.failure(&error).response();
        }
        Ok(first) => Some(first),
        Err(_) => None,
    };
    streamed(answer, events, first, Chunks::new(&model, asked.usage), cancel)
}

/// `GET /agent/v1/models`: the two choices, each with its model's context when the router's prices know it. No
/// network.
async fn models(
    Uses(dialog): Uses<Arc<DialogService>>,
    Uses(router): Uses<Arc<crate::router::Router>>,
    caller: Caller,
) -> Response {
    if let Err(refusal) = allowed(&caller) {
        return refusal.response();
    }
    let profiles = dialog.brain().profiles;
    let data: Vec<Value> = [(FAST, profiles.fast), (SMART, profiles.smart)]
        .into_iter()
        .filter_map(|(id, profile)| {
            let profile = profile?;
            let mut model = json!({ "id": id, "object": "model", "created": 0, "owned_by": "duowave" });
            let preset = router.pool.book(&profile.provider).preset;
            if let Some(context) = router.pool.context(&profile.provider, preset.as_deref(), &profile.model) {
                model["context_length"] = json!(context);
            }
            Some(model)
        })
        .collect();
    axum::Json(json!({ "object": "list", "data": data })).into_response()
}

// ───────── The request ─────────

/// What an agent asked, in the dialog's words.
#[derive(Debug)]
struct Asked {
    /// The model as the agent named it: the answer names it back.
    model: String,
    stream: bool,
    /// `stream_options.include_usage`: a last chunk with the tokens.
    usage: bool,
    request: LlmRequest,
}

/// The request, read once the caller is let in.
async fn read(body: axum::body::Body) -> Result<Asked, Refusal> {
    let invalid = |why: String| Refusal::new(StatusCode::BAD_REQUEST, "invalid_request_error", "invalid_request", why);
    let Ok(bytes) = axum::body::to_bytes(body, BODY_MAX).await else {
        let why = "the request is over 16 MB".to_string();
        return Err(Refusal::new(StatusCode::PAYLOAD_TOO_LARGE, "invalid_request_error", "request_too_large", why));
    };
    let body: Value =
        serde_json::from_slice(&bytes).map_err(|error| invalid(format!("the request is not JSON: {error}")))?;
    asked(&body).map_err(invalid)
}

/// OpenAI's chat request in the dialog's words; why not, for the agent. What the dialog has no words for is left out:
/// the sampling, the formats of the answer, more than one choice.
fn asked(body: &Value) -> Result<Asked, String> {
    let body = body.as_object().ok_or("the request is not a JSON object")?;
    let model = body.get("model").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let stream = body.get("stream").and_then(Value::as_bool).unwrap_or(false);
    let usage = body
        .get("stream_options")
        .and_then(|options| options.get("include_usage"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let list = body
        .get("messages")
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty())
        .ok_or("messages: at least one message is needed")?;
    let (system, messages) = messages_of(list)?;
    if messages.is_empty() {
        return Err("messages: none besides the instructions".into());
    }
    let tool_choice = match body.get("tool_choice").and_then(Value::as_str) {
        Some("none") => ToolChoice::None,
        _ => ToolChoice::Auto,
    };
    let max_tokens = ["max_completion_tokens", "max_tokens"]
        .iter()
        .find_map(|field| body.get(*field).and_then(Value::as_u64))
        .filter(|tokens| *tokens > 0)
        .map(|tokens| tokens.min(u64::from(u32::MAX)) as u32);
    let request = LlmRequest {
        system,
        messages,
        tools: tools_of(body.get("tools")),
        tool_choice,
        max_tokens,
        ..LlmRequest::default()
    };
    Ok(Asked { model, stream, usage, request })
}

/// The messages: the instructions (`system`, `developer`) joined into one, the rest in order — the person's words, the
/// model's turns with their calls, the calls' results (the results in a row as one message). Empty words are left out.
fn messages_of(list: &[Value]) -> Result<(String, Vec<LlmMessage>), String> {
    let mut system: Vec<String> = Vec::new();
    let mut messages: Vec<LlmMessage> = Vec::new();
    for (at, message) in list.iter().enumerate() {
        let role = message.get("role").and_then(Value::as_str).unwrap_or_default();
        let text = text_of(message.get("content"));
        let worded = !text.trim().is_empty();
        match role {
            "system" | "developer" if worded => system.push(text),
            "system" | "developer" => {}
            "user" => {
                let pictures = pictures_of(message.get("content"));
                if !pictures.is_empty() {
                    messages.push(LlmMessage::UserPictures { text, pictures });
                } else if worded {
                    messages.push(LlmMessage::User(text));
                }
            }
            "assistant" => {
                let tool_calls = calls_of(message.get("tool_calls"));
                if worded || !tool_calls.is_empty() {
                    let content = if worded { text } else { String::new() };
                    messages.push(LlmMessage::Assistant(AssistantTurn {
                        content,
                        tool_calls,
                        ..AssistantTurn::default()
                    }));
                }
            }
            "tool" => {
                let id = message.get("tool_call_id").and_then(Value::as_str).unwrap_or_default().to_string();
                let result = ToolResult { id, content: text, is_error: false, ..ToolResult::default() };
                match messages.last_mut() {
                    Some(LlmMessage::Tool(results)) => results.push(result),
                    _ => messages.push(LlmMessage::Tool(vec![result])),
                }
            }
            other => return Err(format!("messages[{at}].role: {other:?} is not a role of the chat")),
        }
    }
    Ok((system.join("\n\n"), messages))
}

/// A message's words: its text, or the text parts of its list.
fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.as_str().or_else(|| part.get("text").and_then(Value::as_str)))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// A message's pictures: its `image_url` parts with a `data:` address of a picture a model takes (`input_image` too).
fn pictures_of(content: Option<&Value>) -> Vec<LlmPicture> {
    let Some(Value::Array(parts)) = content else { return Vec::new() };
    parts
        .iter()
        .filter_map(|part| {
            let url = part.pointer("/image_url/url").or_else(|| part.get("image_url")).and_then(Value::as_str)?;
            LlmPicture::from_data_url(url)
        })
        .collect()
}

/// The calls of a turn the agent sends back. Arguments that are not a JSON object go as `{}`, with why.
fn calls_of(calls: Option<&Value>) -> Vec<ToolCall> {
    let Some(calls) = calls.and_then(Value::as_array) else { return Vec::new() };
    calls
        .iter()
        .filter_map(|call| {
            let id = call.get("id").and_then(Value::as_str).filter(|id| !id.is_empty())?;
            let function = call.get("function")?;
            let name = function.get("name").and_then(Value::as_str).filter(|name| !name.is_empty())?;
            let (input, error, written) = match function.get("arguments") {
                Some(Value::String(text)) => {
                    let (input, error) = arguments_of(text);
                    let written = error.is_some().then(|| text.clone());
                    (input, error, written)
                }
                Some(Value::Object(input)) => (input.clone(), None, None),
                None | Some(Value::Null) => (Map::new(), None, None),
                Some(other) => {
                    (Map::new(), Some("the arguments are not a JSON object".to_string()), Some(other.to_string()))
                }
            };
            Some(ToolCall { id: id.to_string(), name: name.to_string(), input, error, written })
        })
        .collect()
}

/// A call's arguments as written: a JSON object, or `{}` and why not.
fn arguments_of(text: &str) -> (Map<String, Value>, Option<String>) {
    if text.trim().is_empty() {
        return (Map::new(), None);
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(input)) => (input, None),
        Ok(_) => (Map::new(), Some("the arguments are not a JSON object".into())),
        Err(error) => (Map::new(), Some(format!("the arguments are not valid JSON: {error}"))),
    }
}

/// The functions offered; tools of other kinds are not passed on.
fn tools_of(tools: Option<&Value>) -> Vec<LlmTool> {
    let Some(tools) = tools.and_then(Value::as_array) else { return Vec::new() };
    tools
        .iter()
        .filter(|tool| tool.get("type").and_then(Value::as_str).is_none_or(|kind| kind == "function"))
        .filter_map(|tool| {
            let function = tool.get("function")?;
            let name = function.get("name").and_then(Value::as_str).map(str::trim).filter(|name| !name.is_empty())?;
            Some(LlmTool {
                name: name.to_string(),
                description: function.get("description").and_then(Value::as_str).unwrap_or_default().to_string(),
                parameters: function
                    .get("parameters")
                    .filter(|parameters| parameters.is_object())
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "object", "properties": {} })),
            })
        })
        .collect()
}

/// An agent's day against its budget «Агент»: the step reached, the dollars spent and the limit. The simple agent's
/// tasks count too (their keys are under the agent's).
pub(crate) fn day_of_agent(router: &crate::router::Router, key: &str) -> (Option<Act>, f64, f64) {
    let budget = router.general().agent;
    let since = crate::clock::day_start(now_ms(), crate::talk::chat::home_zone());
    let spent = router.spent_by_key(key, since);
    (budget.step(&spent).map(|step| step.act), budget.used(&spent), budget.limit)
}

/// One line a day to the person when an agent's day is spent: in the chat, with no sound.
pub(crate) fn spent_line(outbox: &Arc<Outbox>, principal: &Principal, spent: f64, limit: f64) {
    let day = crate::talk::chat::day_of(now_ms(), crate::talk::chat::home_zone());
    let text = crate::tr!(
        always_on::name_spent_spent,
        name = &principal.name,
        spent = format!("{spent:.2}"),
        limit = format!("{limit:.2}")
    );
    let item = NewItem::new(&format!("agent-{}", principal.id), sources::SYSTEM, Why::Asked, Urgency::Whenever, &text)
        .idem(&format!("budget:agent-{}:{day}", principal.id));
    let _ = outbox.put(item);
}

/// The dialog's context for a model as the agent named it, on the seat «Агент»: the aliases first (DuoWave's cloud is
/// the row `duowave` of «Мышление» too), then `<provider>/<model>` of «Мышление» — split at the first `/`, a model's
/// own name may have more — with the smart profile behind it; anything else is the smart profile.
fn context_of(model: &str) -> DialogContext {
    let mut context =
        DialogContext { profile: Some(ModelProfile::Smart), seat: Some(Seat::Agent), ..DialogContext::default() };
    let model = model.trim();
    if model.eq_ignore_ascii_case(FAST) {
        context.profile = Some(ModelProfile::Fast);
    } else if !model.eq_ignore_ascii_case(SMART) {
        context.model = model
            .split_once('/')
            .filter(|(row, name)| !row.is_empty() && !name.is_empty())
            .map(|(row, name)| BrainPick { provider: row.to_string(), model: name.to_string() });
    }
    context
}

// ───────── The answer ─────────

/// One answer's parts, for the stream's task and the whole answer alike.
struct Answer {
    turn: AgentTurn,
    dialog: Arc<DialogService>,
    secrets: Arc<SecretsService>,
    links: Arc<AgentLinks>,
    /// The key that asked: its turns' parts are kept under it.
    key: String,
    /// The task whose step this is, when it is one.
    work: Option<String>,
    profile: ModelProfile,
    /// What stood before this turn: its parts go back only after the same (`Natives::attach`).
    before: Before,
}

impl Answer {
    /// How a failure of the model goes to the agent: a limit when the words answer because a limit ran out. A budget
    /// of the home's account at DuoWave, or its plan, goes as the agent's own day budget does, so a program does not
    /// try again and again; the task is held and asks the person (docs/plans/cloud-subscription.md, stage 3).
    fn failure(&self, error: &anyhow::Error) -> Refusal {
        if asks_first(error) {
            if let Some(work) = &self.work {
                self.links.refused_at_step(&self.key, work);
            }
            let words = error.downcast_ref::<SpokenFailure>().map(|words| words.phrase.clone()).unwrap_or_default();
            return Refusal::new(StatusCode::TOO_MANY_REQUESTS, "insufficient_quota", "budget_spent", words);
        }
        let limited = self.turn.answering().provider == WORDS_PROVIDER && self.dialog.limit(self.profile).is_some();
        Refusal::of_model(error, limited, &self.secrets)
    }

    /// A turn the model ended: its provider's parts kept for when the agent sends it back.
    fn keep(&self, turn: &AssistantTurn) {
        natives().keep(&self.key, &self.turn.answering(), turn, &self.before);
    }
}

/// The answer whole (`stream: false`): one `chat.completion`.
async fn whole(answer: &Answer, mut events: LlmStream, model: &str) -> Response {
    let (mut text, mut calls, mut done, mut cut) = (String::new(), Vec::new(), None, false);
    while let Some(event) = events.next().await {
        match event {
            Ok(LlmEvent::Text(piece)) => text.push_str(&piece),
            Ok(LlmEvent::Tool(call)) => calls.push(call),
            Ok(LlmEvent::Turn(turn)) => {
                answer.keep(&turn);
                done = Some(turn);
            }
            Err(error) if error.downcast_ref::<ToolCallCut>().is_some() => cut = true,
            Err(error) => return answer.failure(&error).response(),
        }
    }
    let turn = done.unwrap_or_default();
    let content = if turn.content.is_empty() { text } else { turn.content.clone() };
    let calls = if turn.tool_calls.is_empty() { calls } else { turn.tool_calls.clone() };
    let finish = if cut {
        "length"
    } else {
        finish_of(&AssistantTurn {
            tool_calls: calls.clone(),
            out_of_tokens: turn.out_of_tokens,
            ..AssistantTurn::default()
        })
    };
    let content = if content.is_empty() && !calls.is_empty() { Value::Null } else { json!(content) };
    let mut message = json!({ "role": "assistant", "content": content });
    if !calls.is_empty() {
        message["tool_calls"] = calls.iter().map(|call| call_of(call, None)).collect();
    }
    let mut body = json!({
        "id": chat_id(),
        "object": "chat.completion",
        "created": chrono::Utc::now().timestamp(),
        "model": model,
        "choices": [{ "index": 0, "message": message, "finish_reason": finish }],
    });
    if let Some(usage) = &turn.usage {
        body["usage"] = usage_of(usage, answer.turn.answering().kind);
    }
    axum::Json(body).into_response()
}

/// The answer as server-sent chunks, from its first event (none — still waited for), then `[DONE]`. The agent hanging
/// up stops the model.
fn streamed(
    answer: Answer,
    events: LlmStream,
    first: Option<Option<anyhow::Result<LlmEvent>>>,
    chunks: Chunks,
    cancel: CancellationToken,
) -> Response {
    let (send, receive) = mpsc::channel::<String>(32);
    tokio::spawn(pump(answer, events, first, chunks, send, cancel.clone()));
    // The agent hanging up drops the body, and that stops the model.
    let guard = cancel.drop_guard();
    let body = ReceiverStream::new(receive).map(move |line| {
        let _ = &guard;
        Ok::<_, Infallible>(line)
    });
    let mut response = (StatusCode::OK, axum::body::Body::from_stream(body)).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream; charset=utf-8"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache, no-transform"));
    headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
    response
}

/// The model's events as chunks, and a comment line while it writes nothing. An error ends the stream as an error,
/// with no `[DONE]`; a call cut by the output limit ends it as `length`.
async fn pump(
    answer: Answer,
    mut events: LlmStream,
    mut first: Option<Option<anyhow::Result<LlmEvent>>>,
    mut chunks: Chunks,
    send: mpsc::Sender<String>,
    cancel: CancellationToken,
) {
    loop {
        let event = match first.take() {
            Some(event) => event,
            None => tokio::select! {
                _ = cancel.cancelled() => return,
                event = events.next() => event,
                _ = tokio::time::sleep(KEEPALIVE) => {
                    if send.send(": keepalive\n\n".into()).await.is_err() {
                        return;
                    }
                    continue;
                }
            },
        };
        let lines = match event {
            Some(Ok(LlmEvent::Text(text))) => vec![chunks.text(&text)],
            Some(Ok(LlmEvent::Tool(call))) => vec![chunks.call(&call)],
            Some(Ok(LlmEvent::Turn(turn))) => {
                answer.keep(&turn);
                chunks.end(&turn, answer.turn.answering().kind)
            }
            Some(Err(error)) if error.downcast_ref::<ToolCallCut>().is_some() => vec![chunks.finish("length")],
            Some(Err(error)) => {
                let _ = send.send(answer.failure(&error).chunk()).await;
                return;
            }
            None => {
                let mut lines = Vec::new();
                if !chunks.ended {
                    lines.push(chunks.finish("stop"));
                }
                lines.push("data: [DONE]\n\n".to_string());
                lines
            }
        };
        let over = lines.last().is_some_and(|line| line.starts_with("data: [DONE]"));
        for line in lines {
            if send.send(line).await.is_err() {
                return;
            }
        }
        if over {
            return;
        }
    }
}

/// The answer's chunks as OpenAI streams them.
struct Chunks {
    id: String,
    created: i64,
    model: String,
    /// The tokens asked for at the end.
    usage: bool,
    /// The first chunk says whose it is.
    began: bool,
    /// Words came as they were written: the turn's text is not said again.
    worded: bool,
    /// The calls said, by id; their number is the next one's index.
    calls: Vec<String>,
    /// Why the turn ended is said.
    ended: bool,
}

impl Chunks {
    fn new(model: &str, usage: bool) -> Chunks {
        Chunks {
            id: chat_id(),
            created: chrono::Utc::now().timestamp(),
            model: model.to_string(),
            usage,
            began: false,
            worded: false,
            calls: Vec::new(),
            ended: false,
        }
    }

    fn chunk(&mut self, mut delta: Value, finish: Option<&str>) -> String {
        if !self.began {
            delta["role"] = json!("assistant");
            self.began = true;
        }
        let chunk = json!({
            "id": self.id,
            "object": "chat.completion.chunk",
            "created": self.created,
            "model": self.model,
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
        });
        format!("data: {chunk}\n\n")
    }

    fn text(&mut self, text: &str) -> String {
        self.worded = true;
        self.chunk(json!({ "content": text }), None)
    }

    fn call(&mut self, call: &ToolCall) -> String {
        let index = self.calls.len();
        self.calls.push(call.id.clone());
        self.chunk(json!({ "tool_calls": [call_of(call, Some(index))] }), None)
    }

    fn finish(&mut self, reason: &str) -> String {
        self.ended = true;
        self.chunk(json!({}), Some(reason))
    }

    /// The end of the turn: what of it was not said yet, why it ended, and the tokens when they were asked for.
    fn end(&mut self, turn: &AssistantTurn, kind: DialogProvider) -> Vec<String> {
        let mut lines = Vec::new();
        if !self.worded && !turn.content.is_empty() {
            lines.push(self.text(&turn.content));
        }
        for call in &turn.tool_calls {
            if !self.calls.contains(&call.id) {
                lines.push(self.call(call));
            }
        }
        lines.push(self.finish(finish_of(turn)));
        if let Some(usage) = turn.usage.as_ref().filter(|_| self.usage) {
            let chunk = json!({
                "id": self.id,
                "object": "chat.completion.chunk",
                "created": self.created,
                "model": self.model,
                "choices": [],
                "usage": usage_of(usage, kind),
            });
            lines.push(format!("data: {chunk}\n\n"));
        }
        lines
    }
}

fn chat_id() -> String {
    format!("chatcmpl-{}", uuid::Uuid::new_v4().simple())
}

/// A call as OpenAI writes it, its arguments as JSON text; in a chunk, with its index. Arguments that are not a JSON
/// object go as the model wrote them: the agent's own reading answers the model, and the model can set them right (the
/// hand check of 11.12: an empty `{}` in their place left Hermes's model repeating a card it could not see was lost).
fn call_of(call: &ToolCall, index: Option<usize>) -> Value {
    let arguments = match (&call.error, &call.written) {
        (Some(why), Some(written)) => {
            tracing::warn!(target: "mcp", "agent model door: the call {} ({}) goes as written: {why}", call.id, call.name);
            written.clone()
        }
        _ => serde_json::to_string(&call.input).unwrap_or_else(|_| "{}".into()),
    };
    let mut out =
        json!({ "id": call.id, "type": "function", "function": { "name": call.name, "arguments": arguments } });
    if let Some(index) = index {
        out["index"] = json!(index);
    }
    out
}

/// Why a turn ended: in calls, at its output limit, or done.
fn finish_of(turn: &AssistantTurn) -> &'static str {
    if !turn.tool_calls.is_empty() {
        "tool_calls"
    } else if turn.out_of_tokens {
        "length"
    } else {
        "stop"
    }
}

/// The tokens as OpenAI counts them: the prompt holds what was read from the cache and what was written to it.
fn usage_of(usage: &LlmUsage, kind: DialogProvider) -> Value {
    let tokens = Tokens::of(usage, kind);
    let prompt = tokens.input + tokens.cache_read + tokens.cache_write;
    json!({
        "prompt_tokens": prompt,
        "completion_tokens": tokens.output,
        "total_tokens": prompt + tokens.output,
        "prompt_tokens_details": { "cached_tokens": tokens.cache_read },
    })
}

// ───────── Errors ─────────

/// A refusal as OpenAI words it — its status, type, code and words —, built here: the gateway's `ApiError` would get
/// the gateway's own shape on the way out (platform/http/api.rs, `error_bodies`), and the agent's client reads this one
/// as OpenAI's own.
struct Refusal {
    status: StatusCode,
    kind: &'static str,
    code: &'static str,
    message: String,
}

impl Refusal {
    fn new(status: StatusCode, kind: &'static str, code: &'static str, message: String) -> Refusal {
        Refusal { status, kind, code, message }
    }

    /// The gateway's refusal of the caller: who it is, from where.
    fn of_caller(error: ApiError) -> Refusal {
        let (kind, code) = match error.status {
            StatusCode::UNAUTHORIZED => ("authentication_error", "invalid_api_key"),
            StatusCode::FORBIDDEN => ("permission_error", "permission_denied"),
            _ => ("invalid_request_error", "invalid_request"),
        };
        Refusal::new(error.status, kind, code, error.message)
    }

    /// A failure of the model. The words of one the owner can act on, as they are: 429 for a limit, else 503. Any
    /// other with no secret in it: a provider's refusal of the request itself (400: a history too long for the model)
    /// as it came, the rest as a failure behind the gateway (502).
    fn of_model(error: &anyhow::Error, limited: bool, secrets: &SecretsService) -> Refusal {
        let limit = limited || Outcome::of_error(error) == Outcome::Limit || paused(error);
        let message = match error.downcast_ref::<SpokenFailure>() {
            Some(words) if !limit => {
                let message = words.phrase.clone();
                return Refusal::new(StatusCode::SERVICE_UNAVAILABLE, "server_error", "model_unavailable", message);
            }
            Some(words) => words.phrase.clone(),
            None => secrets.redact(&format!("{error:#}")).chars().take(ERROR_MAX).collect(),
        };
        if limit {
            return Refusal::new(StatusCode::TOO_MANY_REQUESTS, "rate_limit_error", "rate_limit_exceeded", message);
        }
        match status_in(&message) {
            Some(400 | 413 | 422) => {
                Refusal::new(StatusCode::BAD_REQUEST, "invalid_request_error", "invalid_request", message)
            }
            _ => Refusal::new(StatusCode::BAD_GATEWAY, "server_error", "upstream_error", message),
        }
    }

    fn body(&self) -> Value {
        json!({ "error": { "message": self.message, "type": self.kind, "code": self.code } })
    }

    fn response(&self) -> Response {
        (self.status, axum::Json(self.body())).into_response()
    }

    /// In a stream begun: its last chunk.
    fn chunk(&self) -> String {
        format!("data: {}\n\n", self.body())
    }
}

/// A provider paused by its limit refuses before anything goes out (dialog/llm/limits.rs, `failure`: «<title>: paused
/// (…)»).
fn paused(error: &anyhow::Error) -> bool {
    error.downcast_ref::<SpokenFailure>().is_some_and(|words| words.detail.contains(": paused ("))
}

/// The status a provider refused with, as the clients word it: «HTTP 400: …», «Anthropic API 400: …».
fn status_in(text: &str) -> Option<u16> {
    ["HTTP ", "API "].iter().find_map(|sign| {
        let at = text.find(sign)? + sign.len();
        text.get(at..at + 3).filter(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()))?.parse().ok()
    })
}

// ───────── A provider's own parts of a turn ─────────

/// A turn's own parts (`AssistantTurn::native`), kept: the key it was written for, who wrote it, its calls.
struct Kept {
    key: String,
    provider: String,
    model: String,
    calls: Vec<String>,
    native: Value,
    bytes: usize,
    before: Before,
}

/// What a turn was written after. Claude's thinking is good only after the same instructions, tools and messages, and
/// after the same thinking before it: else its API refuses the whole request (fix 34 of
/// docs/plans/continuous-talk-b9-fixes.md; platform.claude.com, «Prefix checks on thinking blocks»).
#[derive(Clone, Default, PartialEq, Eq)]
struct Before {
    /// Prints of the instructions, of the tools, then of each message, its thinking left out.
    prints: Vec<u64>,
    /// The turn whose thinking went last before it, by its first call's id.
    thinking: Option<String>,
}

impl Before {
    /// The first thing that is not as it was, for the log.
    fn changed(&self, now: &[u64]) -> String {
        match self.prints.iter().zip(now).position(|(was, is)| was != is) {
            Some(0) => "the instructions".into(),
            Some(1) => "the tools".into(),
            Some(n) => format!("message {}", n - 2),
            None => format!(
                "{} messages before it, now {}",
                self.prints.len().saturating_sub(2),
                now.len().saturating_sub(2)
            ),
        }
    }
}

fn print_of(value: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.to_string().hash(&mut hasher);
    hasher.finish()
}

/// A message's print: what the model reads of it but its thinking, the same whether its own parts are on it or not.
fn message_print(message: &LlmMessage) -> u64 {
    print_of(&match message {
        LlmMessage::User(text) => json!(["user", text]),
        LlmMessage::UserPictures { text, pictures } => {
            json!(["user", text, pictures.iter().map(|picture| picture.base64()).collect::<Vec<_>>()])
        }
        LlmMessage::Tool(results) => json!(["tool", results]),
        LlmMessage::Assistant(turn) => {
            let calls: Vec<Value> =
                turn.tool_calls.iter().map(|call| json!([call.id, call.name, call.input])).collect();
            json!(["assistant", turn.content, calls])
        }
    })
}

/// The kept turns, by the key and a call's id; the oldest first in `order`.
#[derive(Default)]
struct Natives {
    by_call: HashMap<(String, String), Arc<Kept>>,
    order: VecDeque<Arc<Kept>>,
    bytes: usize,
}

impl Natives {
    /// A turn with calls and parts of its provider's, written by `by` for the key `key`. Not one whose calls' ids the
    /// client made up (`call_0`: the provider gave none): the next turn would make up the same.
    fn keep(&mut self, key: &str, by: &BrainProfile, turn: &AssistantTurn, before: &Before) {
        let Some(native) = turn.native.as_ref().filter(|native| !native.is_null()) else {
            if !turn.tool_calls.is_empty() {
                tracing::info!(target: "mcp", "agent model door: a turn with calls and no parts of its provider for {key}");
            }
            return;
        };
        let calls: Vec<String> = turn.tool_calls.iter().map(|call| call.id.clone()).collect();
        if calls.is_empty() || calls.iter().any(|id| made_up(id)) {
            if !calls.is_empty() {
                tracing::info!(target: "mcp", "agent model door: the provider gave the calls no ids, nothing kept for {key}");
            }
            return;
        }
        let bytes = serde_json::to_vec(native).map_or(usize::MAX, |text| text.len());
        if bytes > KEPT_BYTES {
            return;
        }
        let kept = Arc::new(Kept {
            key: key.to_string(),
            provider: by.provider.clone(),
            model: by.model.clone(),
            calls,
            native: native.clone(),
            bytes,
            before: before.clone(),
        });
        for id in &kept.calls {
            self.by_call.insert((kept.key.clone(), id.clone()), kept.clone());
        }
        self.bytes += bytes;
        self.order.push_back(kept);
        while self.order.len() > KEPT_TURNS || self.bytes > KEPT_BYTES {
            let Some(old) = self.order.pop_front() else { break };
            self.bytes -= old.bytes;
            for id in &old.calls {
                let at = (old.key.clone(), id.clone());
                if self.by_call.get(&at).is_some_and(|now| Arc::ptr_eq(now, &old)) {
                    self.by_call.remove(&at);
                }
            }
        }
    }

    /// The parts back into the turns the agent sends without them, for the model that wrote them: the same key, the
    /// same calls in the same order, the same provider and model. Claude's go back only while all that stood before
    /// them is as it was; a turn left without them goes on by its words and calls. Told: what the next turn is
    /// written after.
    fn attach(&self, key: &str, by: &BrainProfile, request: &mut LlmRequest) -> Before {
        let mut prints = vec![print_of(&json!([request.system, request.system_tail])), print_of(&json!(request.tools))];
        prints.extend(request.messages.iter().map(message_print));
        let mut thinking: Option<String> = None;
        for (at, message) in request.messages.iter_mut().enumerate() {
            let LlmMessage::Assistant(turn) = message else { continue };
            let Some(first) = turn.tool_calls.first().filter(|_| turn.native.is_none()) else { continue };
            let Some(kept) = self.by_call.get(&(key.to_string(), first.id.clone())) else {
                // Seen when a model wants its thinking back and the agent's ids are not the ones it was given (the
                // hand check of 09.12, finding 22): the console says so.
                tracing::info!(target: "mcp", "agent model door: no kept parts for the call {} of {key}", first.id);
                continue;
            };
            let same = kept.provider == by.provider
                && kept.model == by.model
                && kept.calls.iter().eq(turn.tool_calls.iter().map(|call| &call.id));
            if !same {
                continue;
            }
            if by.kind == DialogProvider::Anthropic {
                let now = &prints[..at + 2];
                if kept.before.prints != now {
                    tracing::info!(target: "mcp",
                        "agent model door: the thinking of message {at} of {key} stays here, changed before it: {}",
                        kept.before.changed(now));
                    continue;
                }
                // The first thinking sent may lack the ones before it; none may be left out in between.
                if thinking.is_some() && kept.before.thinking != thinking {
                    tracing::info!(target: "mcp",
                        "agent model door: the thinking of message {at} of {key} stays here, other thinking before it");
                    continue;
                }
            }
            thinking = Some(first.id.clone());
            turn.native = Some(kept.native.clone());
        }
        Before { prints, thinking }
    }
}

/// An id a client made up for a call its provider gave none (dialog/llm/openai_chat.rs: `call_<index>`).
fn made_up(id: &str) -> bool {
    id.strip_prefix("call_").is_some_and(|index| !index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The parts kept, for every agent of this gateway.
fn natives() -> MutexGuard<'static, Natives> {
    static NATIVES: LazyLock<Mutex<Natives>> = LazyLock::new(Mutex::default);
    NATIVES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::PrincipalKind;
    use crate::dialog::dialog_service::tests::words;
    use crate::dialog::llm::brain::{BrainModels, BrainOrigin, BrainProfiles, BrainStatus, ModelSlot};
    use crate::dialog::llm::LlmClient;
    use crate::dialog::BrainSource;
    use crate::platform::http::Gate;
    use crate::router::Spent;
    use crate::settings::SettingsService;
    use crate::storage::Db;
    use tower::ServiceExt;

    type Script = Box<dyn Fn(usize, &LlmRequest) -> Vec<anyhow::Result<LlmEvent>> + Send + Sync>;

    /// A model that answers its n-th request as its script says — or never, when it is silent — and keeps the
    /// requests and the tokens that stop them.
    struct Model {
        script: Script,
        silent: bool,
        asked: Mutex<Vec<LlmRequest>>,
        stops: Mutex<Vec<CancellationToken>>,
    }

    impl Model {
        fn new(script: Script) -> Arc<Model> {
            Arc::new(Model { script, silent: false, asked: Mutex::new(Vec::new()), stops: Mutex::new(Vec::new()) })
        }

        fn silent() -> Arc<Model> {
            Arc::new(Model {
                script: Box::new(|_, _| Vec::new()),
                silent: true,
                asked: Mutex::new(Vec::new()),
                stops: Mutex::new(Vec::new()),
            })
        }

        fn asked(&self, n: usize) -> LlmRequest {
            self.asked.lock().unwrap()[n].clone()
        }

        fn count(&self) -> usize {
            self.asked.lock().unwrap().len()
        }
    }

    impl LlmClient for Model {
        fn description(&self) -> String {
            "scripted".into()
        }

        fn tools(&self) -> bool {
            true
        }

        fn stream(&self, request: LlmRequest, cancel: CancellationToken) -> LlmStream {
            let mut asked = self.asked.lock().unwrap();
            let events = (self.script)(asked.len(), &request);
            asked.push(request);
            self.stops.lock().unwrap().push(cancel);
            if self.silent {
                return futures::stream::pending().boxed();
            }
            futures::stream::iter(events).boxed()
        }
    }

    fn quiet() -> Arc<Model> {
        Model::new(Box::new(|_, _| words("Тихо.")))
    }

    /// «Мышление» for the tests: a model for each profile — the fast one OpenAI-compatible, the smart one Claude — and
    /// the row `home` with its `qwen`; or the honest words alone.
    struct Brain {
        fast: Arc<Model>,
        smart: Arc<dyn LlmClient>,
        home: Arc<Model>,
        words: Option<String>,
        /// The smart one, Claude, sees pictures.
        sees: bool,
    }

    fn slot(client: Arc<dyn LlmClient>, provider: &str, model: &str, kind: DialogProvider) -> ModelSlot {
        ModelSlot {
            client,
            model: model.into(),
            provider: provider.into(),
            kind,
            title: provider.into(),
            cloud: true,
            backup: None,
            first_word_ms: None,
            // The smart one, Claude, sees pictures; the fast one does not.
            pictures: kind == DialogProvider::Anthropic,
        }
    }

    impl BrainSource for Brain {
        fn slot(&self, profile: ModelProfile) -> Option<ModelSlot> {
            if let Some(words) = &self.words {
                let unreachable = Arc::new(crate::dialog::llm::unreachable::Unreachable::new(words.clone()));
                return Some(slot(unreachable, WORDS_PROVIDER, "", DialogProvider::None));
            }
            Some(match profile {
                ModelProfile::Fast => slot(self.fast.clone(), "openrouter", "fast-model", DialogProvider::OpenAi),
                ModelProfile::Smart => ModelSlot {
                    pictures: self.sees,
                    ..slot(self.smart.clone(), "claude", "smart-model", DialogProvider::Anthropic)
                },
            })
        }

        fn slot_of(&self, provider: &str, model: &str) -> Option<ModelSlot> {
            (provider == "home" && model == "qwen")
                .then(|| slot(self.home.clone(), "home", "qwen", DialogProvider::OpenAi))
        }

        fn description(&self) -> String {
            "test".into()
        }

        fn status(&self) -> BrainStatus {
            BrainStatus {
                provider: DialogProvider::OpenAi,
                models: BrainModels { fast: "fast-model".into(), smart: "smart-model".into() },
                effort: None,
                cloud: true,
                profiles: BrainProfiles {
                    fast: self.slot(ModelProfile::Fast).map(|slot| slot.profile()),
                    smart: self.slot(ModelProfile::Smart).map(|slot| slot.profile()),
                },
                source: BrainOrigin::Panel,
            }
        }
    }

    /// The gateway around the door: the dialog behind the router's door, the secrets, the deals it closed, and three
    /// keys — an agent's with `agent.model`, another agent's, and a key of the home line alone (a connection made
    /// before the door).
    struct Stand {
        dialog: Arc<DialogService>,
        router: Arc<crate::router::Router>,
        secrets: Arc<SecretsService>,
        outbox: Arc<Outbox>,
        deals: Arc<Mutex<Vec<Spent>>>,
        links: Arc<AgentLinks>,
    }

    impl Gate for Stand {
        fn home_networks(&self) -> std::sync::Arc<Vec<String>> {
            Default::default()
        }

        fn panel_remote(&self) -> bool {
            false
        }

        fn peer_key(&self) -> Option<&str> {
            None
        }

        fn knows_person(&self, _id: &str) -> bool {
            false
        }

        fn authenticate(&self, authorization: Option<&str>) -> Result<Option<Principal>, ApiError> {
            let (id, grants): (&str, &[&str]) = match authorization {
                Some("Bearer vgw_agent") => ("k1", &[AGENT_MODEL]),
                Some("Bearer vgw_other") => ("k2", &[AGENT_MODEL]),
                Some("Bearer vgw_line") => ("k3", &["agent.say", "agent.ask", "agent.notify", "agent.desk"]),
                _ => return Ok(None),
            };
            Ok(Some(Principal {
                kind: PrincipalKind::ApiKey,
                id: id.into(),
                name: "Hermes".into(),
                role: None,
                grants: grants.iter().map(|grant| grant.to_string()).collect(),
                denies: Vec::new(),
            }))
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    impl Provides<Arc<DialogService>> for Stand {
        fn provide(&self) -> Arc<DialogService> {
            self.dialog.clone()
        }
    }

    impl Provides<Arc<crate::router::Router>> for Stand {
        fn provide(&self) -> Arc<crate::router::Router> {
            self.router.clone()
        }
    }

    impl Provides<Arc<SecretsService>> for Stand {
        fn provide(&self) -> Arc<SecretsService> {
            self.secrets.clone()
        }
    }

    impl Provides<Arc<Outbox>> for Stand {
        fn provide(&self) -> Arc<Outbox> {
            self.outbox.clone()
        }
    }

    impl Provides<Arc<AgentLinks>> for Stand {
        fn provide(&self) -> Arc<AgentLinks> {
            self.links.clone()
        }
    }

    fn stand(brain: Brain) -> Arc<Stand> {
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let env = crate::config::Env::from_pairs([("DIALOG_PROVIDER", "openai"), ("LLM_MODEL", "test-llm")]);
        let config = crate::config::Config::for_tests(&env).dialog;
        let personas = crate::dialog::PersonaService::new(&config, db.clone(), settings.clone(), events.clone());
        let brain: Arc<dyn BrainSource> = Arc::new(brain);
        let dialog = Arc::new(DialogService::new(config, Arc::new(personas.unwrap()), Some(brain)));
        let model = crate::router::pool::EnvModel { kind: DialogProvider::None, base_url: None };
        let zone = Arc::new(|| -> chrono_tz::Tz { "Europe/Moscow".parse().unwrap() });
        let outbox = Outbox::new(db.clone(), settings.clone(), false, zone, Arc::new(|| None));
        let router = crate::router::Router::new(db.clone(), settings.clone(), events, model);
        dialog.attach_router(router.clone());
        let deals = Arc::new(Mutex::new(Vec::new()));
        let closed = deals.clone();
        dialog.attach_usage(Arc::new(move |heard: crate::router::Usage<'_>| {
            if let crate::router::Usage::Answer(spent) = heard {
                closed.lock().unwrap().push(spent.clone());
            }
        }));
        let secrets = Arc::new(SecretsService::new(db, None).unwrap());
        // No agent is connected: a call asks as it came.
        let home = super::super::home_line::HomeLine::new(
            crate::talk::systems::Systems::new(),
            Arc::new(|_, _| Box::pin(async { true })),
            Arc::new(|_| Box::pin(async { Ok(()) })),
            Arc::new(|| false),
        );
        let links = AgentLinks::new(home, settings, secrets.clone(), 0);
        Arc::new(Stand { dialog, router, secrets, outbox, deals, links })
    }

    fn brain(fast: Arc<Model>, smart: Arc<Model>) -> Brain {
        Brain { fast, smart, home: quiet(), words: None, sees: true }
    }

    /// This computer, and an address outside the home.
    const HERE: &str = "127.0.0.1:50000";
    const OUTSIDE: &str = "203.0.113.9:50000";

    fn request(method: &str, path: &str, key: Option<&str>, from: &str, body: &Value) -> axum::extract::Request {
        let mut request = axum::http::Request::builder().method(method).uri(path);
        if let Some(key) = key {
            request = request.header(header::AUTHORIZATION, format!("Bearer {key}"));
        }
        let text = if body.is_null() { String::new() } else { body.to_string() };
        let mut request = request.body(axum::body::Body::from(text)).unwrap();
        request.extensions_mut().insert(axum::extract::ConnectInfo(from.parse::<SocketAddr>().unwrap()));
        request
    }

    async fn call(
        stand: &Arc<Stand>,
        method: &str,
        path: &str,
        key: Option<&str>,
        from: &str,
        body: Value,
    ) -> (StatusCode, String) {
        let response =
            routes().with_state(stand.clone()).oneshot(request(method, path, key, from, &body)).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    /// The agent's chat, from this computer with its key.
    async fn chat(stand: &Arc<Stand>, body: Value) -> (StatusCode, String) {
        call(stand, "POST", COMPLETIONS, Some("vgw_agent"), HERE, body).await
    }

    fn json_of(text: &str) -> Value {
        serde_json::from_str(text).unwrap_or_else(|error| panic!("{error}: {text}"))
    }

    /// The stream's `data:` lines as JSON, `[DONE]` as a string; the comments left out.
    fn data(text: &str) -> Vec<Value> {
        text.split("\n\n")
            .filter_map(|event| event.strip_prefix("data: "))
            .map(|data| serde_json::from_str(data).unwrap_or_else(|_| json!(data)))
            .collect()
    }

    fn finishes(text: &str) -> Vec<String> {
        data(text)
            .iter()
            .filter_map(|chunk| chunk["choices"][0]["finish_reason"].as_str().map(str::to_string))
            .collect()
    }

    fn user(text: &str) -> Value {
        json!([{ "role": "user", "content": text }])
    }

    async fn until(what: &str, check: impl Fn() -> bool) {
        for _ in 0..400 {
            if check() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("{what}: not in time");
    }

    fn search(id: &str) -> ToolCall {
        ToolCall {
            id: id.into(),
            name: "search".into(),
            input: json!({ "q": "trains" }).as_object().unwrap().clone(),
            error: None,
            written: None,
        }
    }

    #[test]
    fn reads_openais_chat_into_the_dialogs_words() {
        let body = json!({
            "model": "duowave/smart",
            "stream": true,
            "stream_options": { "include_usage": true },
            "max_completion_tokens": 900,
            "tool_choice": "none",
            "temperature": 0.2,
            "tools": [
                { "type": "function", "function": { "name": "search", "description": "Search the web.",
                    "parameters": { "type": "object", "properties": { "q": { "type": "string" } } } } },
                { "type": "function", "function": { "name": "now" } },
                { "type": "web_search" }
            ],
            "messages": [
                { "role": "system", "content": "You are Hermes." },
                { "role": "developer", "content": [{ "type": "text", "text": "Be brief." }] },
                { "role": "user", "content": [
                    { "type": "text", "text": "Find" },
                    { "type": "image_url", "image_url": { "url": "data:image/png;base64,AAAA" } },
                    { "type": "image_url", "image_url": { "url": "https://example.com/cat.png" } },
                    { "type": "text", "text": "trains." }
                ] },
                { "role": "assistant", "content": null, "tool_calls": [
                    { "id": "call_a1", "type": "function", "function": { "name": "search", "arguments": "{\"q\":\"trains\"}" } },
                    { "id": "call_b2", "type": "function", "function": { "name": "now", "arguments": "{oops" } }
                ] },
                { "role": "tool", "tool_call_id": "call_a1", "content": "Two trains." },
                { "role": "tool", "tool_call_id": "call_b2", "content": [{ "type": "text", "text": "error: no clock" }] },
                { "role": "user", "content": "   " },
                { "role": "assistant", "content": "Two trains, at 9 and at 11." }
            ]
        });
        let read = asked(&body).unwrap();
        assert_eq!((read.model.as_str(), read.stream, read.usage), ("duowave/smart", true, true));
        let request = read.request;
        assert_eq!(request.system, "You are Hermes.\n\nBe brief.");
        assert_eq!((request.max_tokens, request.tool_choice), (Some(900), ToolChoice::None));
        let tools: Vec<(&str, &str)> =
            request.tools.iter().map(|tool| (tool.name.as_str(), tool.description.as_str())).collect();
        assert_eq!(tools, [("search", "Search the web."), ("now", "")], "a tool of another kind is not passed on");
        assert_eq!(request.tools[1].parameters, json!({ "type": "object", "properties": {} }));
        assert_eq!(request.messages.len(), 4, "{:?}", request.messages);
        let LlmMessage::UserPictures { text, pictures } = &request.messages[0] else {
            panic!("{:?}", request.messages[0])
        };
        assert_eq!(text, "Find\ntrains.");
        assert_eq!(pictures.len(), 1, "a picture by a web address is not passed on");
        assert_eq!((pictures[0].media_type.as_str(), pictures[0].bytes.len()), ("image/png", 3));
        let LlmMessage::Assistant(turn) = &request.messages[1] else { panic!("{:?}", request.messages[1]) };
        assert_eq!(turn.content, "");
        assert_eq!(
            (turn.tool_calls[0].input.clone(), turn.tool_calls[0].error.as_deref()),
            (search("call_a1").input, None)
        );
        assert!(turn.tool_calls[1].input.is_empty());
        assert!(turn.tool_calls[1]
            .error
            .as_deref()
            .is_some_and(|why| why.starts_with("the arguments are not valid JSON")));
        let results = vec![
            ToolResult {
                id: "call_a1".into(),
                content: "Two trains.".into(),
                is_error: false,
                ..ToolResult::default()
            },
            ToolResult {
                id: "call_b2".into(),
                content: "error: no clock".into(),
                is_error: false,
                ..ToolResult::default()
            },
        ];
        assert_eq!(request.messages[2], LlmMessage::Tool(results), "the results in a row are one message");
        assert!(
            matches!(&request.messages[3], LlmMessage::Assistant(turn) if turn.content == "Two trains, at 9 and at 11." && turn.tool_calls.is_empty())
        );

        // An older client's `max_tokens` counts too; a `tool_choice` other than "none" leaves the model free.
        let older = asked(&json!({ "max_tokens": 300, "tool_choice": "required", "messages": user("Hi") })).unwrap();
        assert_eq!((older.request.max_tokens, older.request.tool_choice), (Some(300), ToolChoice::Auto));
        assert!(!older.stream && !older.usage && older.model.is_empty());
        // What a chat cannot be.
        assert!(asked(&json!({ "messages": [] })).is_err());
        assert!(asked(&json!({ "messages": [{ "role": "system", "content": "Only this." }] })).is_err());
        let narrator = asked(&json!({ "messages": [{ "role": "narrator", "content": "Hi" }] })).unwrap_err();
        assert!(narrator.contains("narrator"), "{narrator}");
        assert!(asked(&json!("hi")).is_err());
    }

    #[test]
    fn names_the_model_by_its_alias_then_by_its_row_and_else_the_smart_one() {
        let of = |model: &str| {
            let context = context_of(model);
            assert_eq!(context.seat, Some(Seat::Agent));
            (context.profile, context.model.map(|pick| format!("{} | {}", pick.provider, pick.model)))
        };
        assert_eq!(of("duowave/fast"), (Some(ModelProfile::Fast), None));
        assert_eq!(of("DuoWave/Smart"), (Some(ModelProfile::Smart), None));
        assert_eq!(of(""), (Some(ModelProfile::Smart), None));
        assert_eq!(of("gpt-4o"), (Some(ModelProfile::Smart), None));
        assert_eq!(
            of("openrouter/anthropic/claude-sonnet-5"),
            (Some(ModelProfile::Smart), Some("openrouter | anthropic/claude-sonnet-5".into()))
        );
        assert_eq!(of("duowave/glm-5.3"), (Some(ModelProfile::Smart), Some("duowave | glm-5.3".into())));
        assert_eq!(of("/x"), (Some(ModelProfile::Smart), None));
    }

    /// A streamed answer: the words as they come, a call whole in one chunk, why the turn ended, the tokens when asked
    /// for, `[DONE]`. A model the door does not know is the smart one; it gets the agent's request as the agent wrote
    /// it, and the answer is a deal on the seat «Агент» under the agent's key.
    #[tokio::test]
    async fn streams_the_words_and_the_calls_as_chunks_then_why_the_turn_ended_and_its_tokens() {
        let usage = LlmUsage { input: 12, output: 30, cache_read: Some(2000), cache_write: Some(500), charged: None };
        let turn = AssistantTurn {
            content: "Ищу поезда.".into(),
            tool_calls: vec![search("toolu_7")],
            usage: Some(usage),
            ..AssistantTurn::default()
        };
        let events = [
            LlmEvent::Text("Ищу ".into()),
            LlmEvent::Text("поезда.".into()),
            LlmEvent::Tool(search("toolu_7")),
            LlmEvent::Turn(turn),
        ];
        let smart = Model::new(Box::new(move |_, _| events.iter().cloned().map(Ok).collect()));
        let stand = stand(brain(quiet(), smart.clone()));
        let body = json!({
            "model": "gpt-4o",
            "stream": true,
            "stream_options": { "include_usage": true },
            "messages": [{ "role": "system", "content": "You are Hermes." }, { "role": "user", "content": "Find trains." }],
            "tools": [{ "type": "function", "function": { "name": "search", "parameters": { "type": "object" } } }]
        });
        let (status, text) = chat(&stand, body).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let chunks = data(&text);
        assert_eq!(chunks.len(), 6, "{text}");
        assert_eq!(
            (chunks[0]["object"].as_str(), chunks[0]["model"].as_str()),
            (Some("chat.completion.chunk"), Some("gpt-4o"))
        );
        assert!(chunks[0]["id"].as_str().is_some_and(|id| id.starts_with("chatcmpl-")));
        assert!(chunks[..5].iter().all(|chunk| chunk["id"] == chunks[0]["id"]), "one answer, one id");
        assert_eq!(chunks[0]["choices"][0]["delta"], json!({ "role": "assistant", "content": "Ищу " }));
        assert_eq!(chunks[0]["choices"][0]["finish_reason"], Value::Null);
        assert_eq!(
            chunks[1]["choices"][0]["delta"],
            json!({ "content": "поезда." }),
            "the turn's text is not said again"
        );
        assert_eq!(
            chunks[2]["choices"][0]["delta"]["tool_calls"],
            json!([{ "index": 0, "id": "toolu_7", "type": "function", "function": { "name": "search", "arguments": "{\"q\":\"trains\"}" } }])
        );
        assert_eq!(chunks[3]["choices"][0], json!({ "index": 0, "delta": {}, "finish_reason": "tool_calls" }));
        assert_eq!(chunks[4]["choices"], json!([]));
        assert_eq!(
            chunks[4]["usage"],
            json!({ "prompt_tokens": 2512, "completion_tokens": 30, "total_tokens": 2542, "prompt_tokens_details": { "cached_tokens": 2000 } }),
            "Claude's input holds no cached tokens, OpenAI's prompt holds them all"
        );
        assert_eq!(chunks[5], json!("[DONE]"));
        let asked = smart.asked(0);
        assert_eq!((asked.system.as_str(), asked.model.as_deref()), ("You are Hermes.", Some("smart-model")));
        assert_eq!(asked.messages, vec![LlmMessage::User("Find trains.".into())]);
        assert_eq!(asked.tools.iter().map(|tool| tool.name.as_str()).collect::<Vec<_>>(), ["search"]);
        until("the deal", || !stand.deals.lock().unwrap().is_empty()).await;
        let deals = stand.deals.lock().unwrap();
        assert_eq!((deals[0].key.as_str(), deals[0].by.seat), ("agent:k1", Seat::Agent));
        assert_eq!(
            (deals[0].by.provider.as_str(), deals[0].by.model.as_str(), deals[0].outcome),
            ("claude", "smart-model", Outcome::Ok)
        );
        assert_eq!(deals[0].tokens.cache_write, 500);
    }

    /// The budget «Агент» (docs/plans/always-on.md, section 11): an agent that spent its day's three dollars gets 429
    /// until tomorrow, the model is not asked, and the person gets one line a day.
    #[tokio::test]
    async fn an_agent_whose_day_is_spent_waits_till_tomorrow_and_the_person_gets_one_line() {
        let smart = Model::new(Box::new(|_, _| vec![Ok(LlmEvent::Turn(AssistantTurn::default()))]));
        let stand = stand(brain(quiet(), smart.clone()));
        let spent = crate::router::Deal {
            id: 0,
            at: crate::utils::time::now_ms(),
            seat: "agent".into(),
            via: "brain".into(),
            provider: "claude".into(),
            model: "smart-model".into(),
            place: "cloud".into(),
            reason: "seat".into(),
            request: None,
            work: None,
            part: None,
            tokens: Tokens::default(),
            rounds: 1,
            ms: 10,
            usd_micro: Some(3_100_000),
            price: None,
            billing: "key".into(),
            outcome: "ok".into(),
            check: None,
            key: Some("agent:k1".into()),
            course: None,
        };
        stand.router.deals.write(&spent).unwrap();
        let body = json!({ "model": "duowave/smart", "messages": [{ "role": "user", "content": "Hi" }] });
        for _ in 0..2 {
            let (status, text) = chat(&stand, body.clone()).await;
            assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{text}");
            let error: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(error["error"]["code"], "budget_spent");
        }
        assert_eq!(smart.count(), 0, "the model is not asked");
        let lines = stand.outbox.journal(Some(crate::outbox::sources::SYSTEM), 10);
        assert_eq!(lines.len(), 1, "one line a day");
        assert!(lines[0].text.contains("3.10") && lines[0].text.contains("3.00"), "{}", lines[0].text);
        // Another agent's day is its own.
        let (status, text) = call(&stand, "POST", COMPLETIONS, Some("vgw_other"), HERE, body).await;
        assert_eq!(status, StatusCode::OK, "{text}");
    }

    /// The home's budget of tasks at DuoWave is used up (docs/plans/cloud-subscription.md, stage 3): the agent's
    /// program gets the same answer as for its own spent day, in the home's words, so it does not ask on and on.
    #[tokio::test]
    async fn a_spent_budget_of_the_account_reaches_the_agent_as_a_spent_day() {
        use crate::core::account::Use;
        use crate::dialog::llm::limits::{Limit, LimitReason};
        use crate::dialog::llm::llm_client::Refused;
        let smart = Model::new(Box::new(|_, _| {
            let limit =
                Limit { reason: LimitReason::Budget, until: None, wait_seconds: None, pocket: Some("agent".into()) };
            vec![Err(anyhow::Error::new(SpokenFailure {
                phrase: "Бюджет задач закончился.".into(),
                detail: "DuoWave: HTTP 402: quota_exhausted".into(),
                held: Some(Refused { usage: Use::Agent, limit, asks: true }),
            }))]
        }));
        let stand = stand(brain(quiet(), smart.clone()));
        for stream in [false, true] {
            let ask = json!({ "model": "duowave/smart", "stream": stream, "messages": user("Привет") });
            let (status, text) = chat(&stand, ask).await;
            assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{text}");
            let error = json_of(&text)["error"].clone();
            assert_eq!((&error["type"], &error["code"]), (&json!("insufficient_quota"), &json!("budget_spent")));
            assert_eq!(error["message"], "Бюджет задач закончился.");
        }
    }

    /// Why a turn ended: its output limit (`length`), a call the limit cut (`length`, nothing of the call), or done.
    #[tokio::test]
    async fn a_turn_at_its_limit_or_cut_in_a_call_ends_as_length_and_a_whole_one_as_stop() {
        let cut =
            || Err(anyhow::Error::new(ToolCallCut::new("the model", "write_file", "{\"path\": \"a.txt\", \"con")));
        let fast = Model::new(Box::new(move |n, _| match n {
            0 => vec![
                Ok(LlmEvent::Text("Обры".into())),
                Ok(LlmEvent::Turn(AssistantTurn {
                    content: "Обры".into(),
                    out_of_tokens: true,
                    ..AssistantTurn::default()
                })),
            ],
            1 | 3 => vec![cut()],
            _ => words("Готово."),
        }));
        let stand = stand(brain(fast.clone(), quiet()));
        for expected in ["length", "length", "stop"] {
            let (status, text) =
                chat(&stand, json!({ "model": "duowave/fast", "stream": true, "messages": user("Пиши") })).await;
            assert_eq!(status, StatusCode::OK, "{text}");
            assert_eq!(finishes(&text), [expected], "{text}");
            assert!(text.ends_with("data: [DONE]\n\n"), "{text}");
        }
        let (status, text) = chat(&stand, json!({ "model": "duowave/fast", "messages": user("Пиши") })).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(json_of(&text)["choices"][0]["finish_reason"], "length");
        assert_eq!(fast.count(), 4);
    }

    /// An agent's picture on the seat of a blind model goes to the chosen one that sees; the agent still hears the
    /// name it asked by. A model at home stays with its own turn, and is told that a picture is missing.
    #[tokio::test]
    async fn pictures_go_to_a_model_that_sees_and_a_blind_one_is_told() {
        let fast = Model::new(Box::new(|_, _| words("Не вижу.")));
        let smart = Model::new(Box::new(|_, _| words("Кот.")));
        let stand = stand(brain(fast.clone(), smart.clone()));
        let picture = json!([{ "role": "user", "content": [
            { "type": "text", "text": "Что тут?" },
            { "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,/9j/" } }
        ] }]);
        let only = json!([{ "role": "user", "content": [
            { "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,/9j/" } }
        ] }]);

        let (status, text) = chat(&stand, json!({ "model": "duowave/smart", "messages": picture })).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let asked = smart.asked(0);
        let LlmMessage::UserPictures { text, pictures } = asked.messages.last().unwrap() else {
            panic!("{:?}", asked.messages)
        };
        assert_eq!((text.as_str(), pictures.len()), ("Что тут?", 1));

        let (status, text) = chat(&stand, json!({ "model": "duowave/fast", "messages": picture })).await;
        assert_eq!((status, fast.count()), (StatusCode::OK, 0), "{text}");
        assert_eq!(smart.asked(1).messages, asked.messages);
        assert_eq!(json_of(&text)["model"], "duowave/fast");
        assert_eq!(stand.deals.lock().unwrap().last().unwrap().by.reason.as_str(), "sight");

        // Without a picture in this turn the fast one answers, and an older picture is named as missing.
        let mut later = picture.as_array().unwrap().clone();
        later.extend([
            json!({ "role": "assistant", "content": "Кот." }),
            json!({ "role": "user", "content": "А цвет?" }),
        ]);
        let (status, _) = chat(&stand, json!({ "model": "duowave/fast", "messages": later })).await;
        assert_eq!(status, StatusCode::OK);
        let note = crate::dialog::UNSEEN_PICTURES;
        assert_eq!(fast.asked(0).messages[0], LlmMessage::User(format!("Что тут?\n\n{note}")));
        assert_eq!(fast.asked(0).messages[2], LlmMessage::User("А цвет?".into()));

        // Nobody sees: the model is told, with the words and without.
        let (quick, slow) = (quiet(), quiet());
        let mut blind = brain(quick.clone(), slow);
        blind.sees = false;
        let stand = self::stand(blind);
        for (messages, expected) in [(&picture, format!("Что тут?\n\n{note}")), (&only, note.to_string())] {
            let (status, _) = chat(&stand, json!({ "model": "duowave/fast", "messages": messages })).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(quick.asked(quick.count() - 1).messages, [LlmMessage::User(expected)]);
        }
    }

    /// Live, 25.12: Hermes asks `vision_analyze` with the words and the picture alone, and with Claude on the seat each
    /// came back 400, «system: text content blocks must be non-empty». The whole way, to what Claude's API receives.
    #[tokio::test]
    async fn a_picture_without_instructions_reaches_claude_without_the_system_field() {
        type Got = Arc<Mutex<Vec<Value>>>;
        async fn claude(axum::extract::State(got): axum::extract::State<Got>, body: String) -> impl IntoResponse {
            let body: Value = serde_json::from_str(&body).unwrap();
            let empty = body.get("system").is_some();
            got.lock().unwrap().push(body);
            if empty {
                return (StatusCode::BAD_REQUEST, "system: text content blocks must be non-empty".to_string());
            }
            let events = [
                json!({ "type": "message_start", "message": { "content": [], "usage": { "input_tokens": 9, "output_tokens": 1 } } }),
                json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
                json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Кот." } }),
                json!({ "type": "content_block_stop", "index": 0 }),
                json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": { "output_tokens": 2 } }),
                json!({ "type": "message_stop" }),
            ];
            let line = |event: &Value| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap());
            (StatusCode::OK, events.iter().map(line).collect())
        }
        let got = Got::default();
        let app = Router::new().route("/v1/messages", post(claude)).with_state(got.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let settings = crate::dialog::llm::LlmSettings {
            provider: DialogProvider::Anthropic,
            base_url: Some(url),
            api_key: Some("test-key".into()),
            explicit: true,
            ..crate::dialog::llm::openai_chat::tests::settings("")
        };
        let smart: Arc<dyn LlmClient> = Arc::new(crate::dialog::llm::anthropic::AnthropicLlm::new(settings));
        let stand = stand(Brain { smart, ..brain(quiet(), quiet()) });
        let messages = json!([{ "role": "user", "content": [
            { "type": "text", "text": "Что на фото?" },
            { "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,/9j/" } }
        ] }]);
        let (status, text) = chat(&stand, json!({ "model": "duowave/smart", "messages": messages })).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(json_of(&text)["choices"][0]["message"]["content"], "Кот.");
        let got = got.lock().unwrap();
        assert!(got[0].get("system").is_none(), "{}", got[0]);
        let content = &got[0]["messages"][0]["content"];
        assert_eq!((content[0]["type"].as_str(), content[1]["text"].as_str()), (Some("image"), Some("Что на фото?")));
    }

    /// `stream: false`: one `chat.completion` with the turn's words or calls, why it ended and its tokens.
    #[tokio::test]
    async fn answers_whole_when_the_agent_asks_for_no_stream() {
        let usage = LlmUsage { input: 120, output: 30, cache_read: Some(100), cache_write: None, charged: None };
        let turn =
            AssistantTurn { tool_calls: vec![search("call_x1y2")], usage: Some(usage), ..AssistantTurn::default() };
        let fast = Model::new(Box::new(move |n, _| match n {
            0 => vec![Ok(LlmEvent::Tool(search("call_x1y2"))), Ok(LlmEvent::Turn(turn.clone()))],
            _ => words("Готово."),
        }));
        let stand = stand(brain(fast, quiet()));
        let (status, text) =
            chat(&stand, json!({ "model": "duowave/fast", "stream": false, "messages": user("Найди") })).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let body = json_of(&text);
        assert_eq!((body["object"].as_str(), body["model"].as_str()), (Some("chat.completion"), Some("duowave/fast")));
        assert_eq!(
            body["choices"][0],
            json!({ "index": 0, "finish_reason": "tool_calls", "message": { "role": "assistant", "content": null, "tool_calls": [
                { "id": "call_x1y2", "type": "function", "function": { "name": "search", "arguments": "{\"q\":\"trains\"}" } }
            ] } })
        );
        assert_eq!(
            body["usage"],
            json!({ "prompt_tokens": 120, "completion_tokens": 30, "total_tokens": 150, "prompt_tokens_details": { "cached_tokens": 100 } })
        );
        let (_, text) = chat(&stand, json!({ "model": "duowave/fast", "messages": user("И?") })).await;
        let body = json_of(&text);
        assert_eq!(body["choices"][0]["message"], json!({ "role": "assistant", "content": "Готово." }));
        assert_eq!(body["choices"][0]["finish_reason"], "stop");
        assert!(body.get("usage").is_none(), "the model told no tokens");
    }

    /// The hand check of 11.12: a call whose arguments do not read goes to the agent as the model wrote it, never as an
    /// empty `{}`, and comes back so in the history: the agent's own reading tells the model what is wrong.
    #[tokio::test]
    async fn a_call_whose_arguments_do_not_read_goes_to_the_agent_as_written() {
        let broken = "{\"calls\": [{\"name\": \"show_card\", \"arguments\": {\"say\": \"Нашёл\nтри\"}}]}";
        let call = ToolCall {
            id: "call_c1".into(),
            name: "tool_call".into(),
            input: Map::new(),
            error: Some("the arguments are not valid JSON".into()),
            written: Some(broken.into()),
        };
        let turn = AssistantTurn { tool_calls: vec![call.clone()], ..AssistantTurn::default() };
        let smart = Model::new(Box::new(move |n, _| match n {
            0 => vec![Ok(LlmEvent::Tool(call.clone())), Ok(LlmEvent::Turn(turn.clone()))],
            _ => words("Готово."),
        }));
        let stand = stand(brain(quiet(), smart.clone()));
        let (status, text) =
            chat(&stand, json!({ "model": "duowave/smart", "stream": false, "messages": user("Найди") })).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let sent = json_of(&text)["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"].clone();
        assert_eq!(sent.as_str(), Some(broken), "as written, not {{}}");
        // The agent sends it back with its reading's answer: the call stays as written in what the model is asked.
        let history = json!([
            { "role": "user", "content": "Найди" },
            { "role": "assistant", "content": null, "tool_calls": [
                { "id": "call_c1", "type": "function", "function": { "name": "tool_call", "arguments": broken } }
            ] },
            { "role": "tool", "tool_call_id": "call_c1", "content": "invalid JSON" }
        ]);
        let (status, _) = chat(&stand, json!({ "model": "duowave/smart", "stream": false, "messages": history })).await;
        assert_eq!(status, StatusCode::OK);
        let asked = smart.asked(1);
        let back = asked.messages.iter().find_map(|message| match message {
            LlmMessage::Assistant(turn) => turn.tool_calls.first().cloned(),
            _ => None,
        });
        assert_eq!(back.and_then(|call| call.written).as_deref(), Some(broken));
    }

    /// The door lets in a key with `agent.model` from this computer or the home network only, and refuses in OpenAI's
    /// shape — not the gateway's — before it reads the request; no model is asked.
    #[tokio::test]
    async fn lets_in_only_a_key_with_its_grant_from_home_and_refuses_in_openais_shape() {
        let (fast, smart) = (quiet(), quiet());
        let stand = stand(brain(fast.clone(), smart.clone()));
        let body = json!({ "messages": user("Hi") });
        let error = |text: &str| json_of(text)["error"].clone();
        let (status, text) = call(&stand, "POST", COMPLETIONS, None, HERE, body.clone()).await;
        assert_eq!((status, error(&text)["type"].as_str()), (StatusCode::UNAUTHORIZED, Some("authentication_error")));
        assert_eq!(error(&text)["code"], "invalid_api_key");
        assert!(json_of(&text).get("path").is_none() && json_of(&text).get("timestamp").is_none(), "{text}");
        let (status, text) = call(&stand, "POST", COMPLETIONS, Some("vgw_line"), HERE, body.clone()).await;
        assert_eq!((status, error(&text)["type"].as_str()), (StatusCode::FORBIDDEN, Some("permission_error")));
        assert!(error(&text)["message"].as_str().is_some_and(|message| !message.is_empty()));
        let (status, _) = call(&stand, "POST", COMPLETIONS, Some("vgw_agent"), OUTSIDE, body.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "not from outside the home");
        let (status, _) = call(&stand, "GET", MODELS, Some("vgw_line"), HERE, Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, text) = call(&stand, "POST", COMPLETIONS, Some("vgw_agent"), HERE, json!("{oops")).await;
        assert_eq!((status, error(&text)["type"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_request_error")));
        let unknown = json!({ "messages": [{ "role": "narrator", "content": "Hi" }] });
        let (status, text) = chat(&stand, unknown).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(error(&text)["message"].as_str().is_some_and(|message| message.contains("narrator")), "{text}");
        assert_eq!((fast.count(), smart.count()), (0, 0));
    }

    /// When no model may be asked, the honest words go back as the error — 503, never as the model's answer — and
    /// leave no deal. A provider's limit is 429 with its words; its refusal of the request itself is 400 as it came,
    /// with no secret in it; anything else 502. After the first words a failure is the stream's last chunk.
    #[tokio::test]
    async fn the_words_and_the_models_failures_go_back_as_errors_with_their_status() {
        let words_brain = Brain {
            words: Some("Компьютер дома не на связи, а запасной модели нет.".into()),
            ..brain(quiet(), quiet())
        };
        let off = stand(words_brain);
        for stream in [true, false] {
            let (status, text) = chat(&off, json!({ "stream": stream, "messages": user("Привет") })).await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{text}");
            let error = json_of(&text)["error"].clone();
            assert_eq!(error["message"], "Компьютер дома не на связи, а запасной модели нет.");
            assert_eq!(
                (error["type"].as_str(), error["code"].as_str()),
                (Some("server_error"), Some("model_unavailable"))
            );
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(off.deals.lock().unwrap().is_empty(), "no model answered");

        let spoken = |phrase: &str, detail: &str| {
            Err(anyhow::Error::new(SpokenFailure { phrase: phrase.into(), detail: detail.into(), held: None }))
        };
        let fast = Model::new(Box::new(move |n, _| match n {
            0 => vec![spoken("Дневной лимит DuoWave исчерпан.", "DuoWave: HTTP 429: day_limit (Day)")],
            1 => vec![spoken("Лимит ChatGPT до вечера.", "ChatGPT: paused (Plan until 2026-11-30T18:00:00+00:00)")],
            2 => vec![Err(anyhow::anyhow!("HTTP 400: {{\"error\":{{\"message\":\"prompt is too long\"}}}}"))],
            3 => vec![Err(anyhow::anyhow!("HTTP 500: the key sk-test-secret-0001 is wrong"))],
            4 => vec![Err(anyhow::anyhow!("HTTP 401: the key sk-test-secret-0001 is wrong"))],
            5 => vec![Err(crate::dialog::llm::interrupted("cannot reach https://api.example.com: refused"))],
            _ => vec![Ok(LlmEvent::Text("Нач".into())), Err(anyhow::anyhow!("the answer broke off"))],
        }));
        let stand = stand(brain(fast, quiet()));
        stand.secrets.set("brain:openrouter:key", Some("sk-test-secret-0001")).unwrap();
        let ask = json!({ "model": "duowave/fast", "stream": true, "messages": user("Привет") });
        for (status, code, said) in [
            (StatusCode::TOO_MANY_REQUESTS, "rate_limit_exceeded", "Дневной лимит DuoWave исчерпан."),
            (StatusCode::TOO_MANY_REQUESTS, "rate_limit_exceeded", "Лимит ChatGPT до вечера."),
            (StatusCode::BAD_REQUEST, "invalid_request", "prompt is too long"),
            (StatusCode::BAD_GATEWAY, "upstream_error", "is wrong"),
            (StatusCode::SERVICE_UNAVAILABLE, "model_unavailable", "Сервис openrouter не принял ключ."),
            (StatusCode::BAD_GATEWAY, "upstream_error", "cannot reach"),
        ] {
            let (got, text) = chat(&stand, ask.clone()).await;
            assert_eq!(got, status, "{text}");
            let error = json_of(&text)["error"].clone();
            assert_eq!(error["code"], code, "{text}");
            assert!(error["message"].as_str().is_some_and(|message| message.contains(said)), "{text}");
            assert!(!text.contains("sk-test-secret-0001"), "{text}");
        }
        let (status, text) = chat(&stand, ask).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let chunks = data(&text);
        assert_eq!(chunks[0]["choices"][0]["delta"]["content"], "Нач");
        assert_eq!(chunks[1]["error"]["code"], "upstream_error", "{text}");
        assert!(!text.contains("[DONE]"), "a broken answer does not end as a whole one: {text}");
    }

    /// Claude's thinking, Gemini's signatures and DeepSeek's reasoning go back with the agent's turn to the model that
    /// wrote it, and to no other: not to another model, not for another key, not by an id the client made up.
    #[tokio::test]
    async fn gives_a_turns_own_parts_back_only_to_the_model_that_wrote_it() {
        let native = json!([
            { "type": "thinking", "thinking": "Ищу поезда.", "signature": "sig-1" },
            { "type": "tool_use", "id": "toolu_9", "name": "search", "input": { "q": "trains" } }
        ]);
        let written = native.clone();
        let smart = Model::new(Box::new(move |n, _| match n {
            0 => vec![Ok(LlmEvent::Turn(AssistantTurn {
                tool_calls: vec![search("toolu_9")],
                native: Some(written.clone()),
                ..AssistantTurn::default()
            }))],
            _ => words("Нашла."),
        }));
        let fast = Model::new(Box::new(|_, _| words("Нашла.")));
        let home = Model::new(Box::new(|n, _| match n {
            0 => vec![Ok(LlmEvent::Turn(AssistantTurn {
                tool_calls: vec![search("call_0")],
                native: Some(json!({ "reasoning": "Думаю." })),
                ..AssistantTurn::default()
            }))],
            _ => words("Нашла."),
        }));
        let stand =
            stand(Brain { fast: fast.clone(), smart: smart.clone(), home: home.clone(), words: None, sees: true });
        let back = |model: &str, id: &str| {
            json!({ "model": model, "messages": [
                { "role": "user", "content": "Find trains." },
                { "role": "assistant", "content": null, "tool_calls": [
                    { "id": id, "type": "function", "function": { "name": "search", "arguments": "{\"q\":\"trains\"}" } }
                ] },
                { "role": "tool", "tool_call_id": id, "content": "Two trains." }
            ] })
        };
        let native_of = |request: LlmRequest| match &request.messages[1] {
            LlmMessage::Assistant(turn) => turn.native.clone(),
            other => panic!("{other:?}"),
        };
        let (_, text) = chat(&stand, json!({ "model": "duowave/smart", "messages": user("Find trains.") })).await;
        assert_eq!(json_of(&text)["choices"][0]["finish_reason"], "tool_calls", "{text}");
        assert!(!text.contains("sig-1"), "the agent never sees them: {text}");
        chat(&stand, back("duowave/smart", "toolu_9")).await;
        assert_eq!(native_of(smart.asked(1)), Some(native.clone()), "back to the model that wrote it");
        chat(&stand, back("duowave/fast", "toolu_9")).await;
        assert_eq!(native_of(fast.asked(0)), None, "not to another model");
        call(&stand, "POST", COMPLETIONS, Some("vgw_other"), HERE, back("duowave/smart", "toolu_9")).await;
        assert_eq!(native_of(smart.asked(2)), None, "not for another key");
        chat(&stand, json!({ "model": "home/qwen", "messages": user("Find trains.") })).await;
        chat(&stand, back("home/qwen", "call_0")).await;
        assert_eq!(native_of(home.asked(1)), None, "not by an id the client made up");
    }

    /// Claude's thinking goes back only while all before it is as it was (fix 34 of
    /// docs/plans/continuous-talk-b9-fixes.md): a grown talk keeps it; a changed message, instructions or tools leave
    /// it out from there on; and none is left out between two that go.
    #[test]
    fn claudes_thinking_goes_back_only_after_the_same_talk() {
        let by = |kind| BrainProfile {
            provider: "claude".into(),
            kind,
            title: "Claude".into(),
            model: "smart-model".into(),
            cloud: true,
        };
        let claude = by(DialogProvider::Anthropic);
        let turn = |id: &str| AssistantTurn { tool_calls: vec![search(id)], ..AssistantTurn::default() };
        let tool = |id: &str| {
            LlmMessage::Tool(vec![ToolResult {
                id: id.into(),
                content: format!("found by {id}"),
                is_error: false,
                ..ToolResult::default()
            }])
        };
        let wrote = |id: &str| AssistantTurn {
            native: Some(json!([{ "type": "thinking", "thinking": "…", "signature": id }])),
            ..turn(id)
        };
        let request =
            |messages: Vec<LlmMessage>| LlmRequest { system: "Rules.".into(), messages, ..LlmRequest::default() };
        let sent = |request: &LlmRequest| -> Vec<bool> {
            let turns = request.messages.iter().filter_map(|message| match message {
                LlmMessage::Assistant(turn) => Some(turn.native.is_some()),
                _ => None,
            });
            turns.collect()
        };
        let ask = || LlmMessage::User("Plan a trip.".into());
        let mut kept = Natives::default();

        let first = kept.attach("k", &claude, &mut request(vec![ask()]));
        kept.keep("k", &claude, &wrote("toolu_1"), &first);
        let one = vec![ask(), LlmMessage::Assistant(turn("toolu_1")), tool("toolu_1")];
        let mut second = request(one.clone());
        let before = kept.attach("k", &claude, &mut second);
        assert_eq!(sent(&second), [true]);
        kept.keep("k", &claude, &wrote("toolu_2"), &before);
        let mut two = one.clone();
        two.extend([
            LlmMessage::Assistant(turn("toolu_2")),
            tool("toolu_2"),
            LlmMessage::User("Phuket, not Sochi.".into()),
        ]);
        let mut third = request(two.clone());
        kept.attach("k", &claude, &mut third);
        assert_eq!(sent(&third), [true, true], "words at the end change nothing before them");

        // A result folded by the agent after the first turn: the second's thinking no longer fits, the first's does.
        let mut folded = two.clone();
        folded[2] = LlmMessage::Tool(vec![ToolResult {
            id: "toolu_1".into(),
            content: "cut".into(),
            is_error: false,
            ..ToolResult::default()
        }]);
        let mut changed = request(folded.clone());
        let before = kept.attach("k", &claude, &mut changed);
        assert_eq!(sent(&changed), [true, false]);
        // The turn written after that talk goes back with the first, the second still left out.
        kept.keep("k", &claude, &wrote("toolu_3"), &before);
        folded.extend([LlmMessage::Assistant(turn("toolu_3")), tool("toolu_3")]);
        let mut fourth = request(folded);
        kept.attach("k", &claude, &mut fourth);
        assert_eq!(sent(&fourth), [true, false, true]);

        let mut ruled = LlmRequest { system: "Other rules.".into(), ..request(two.clone()) };
        kept.attach("k", &claude, &mut ruled);
        assert_eq!(sent(&ruled), [false, false]);
        // A service that wants its reasoning back whatever changed gets it, as before.
        let other = by(DialogProvider::OpenAi);
        let nothing = Before::default();
        kept.keep("o", &other, &wrote("toolu_1"), &nothing);
        let mut open = request(one);
        kept.attach("o", &other, &mut open);
        assert_eq!(sent(&open), [true]);
    }

    /// `GET /agent/v1/models`: the two choices, with the context the router's prices know.
    #[tokio::test]
    async fn lists_the_two_choices_with_their_context() {
        let stand = stand(brain(quiet(), quiet()));
        let written =
            crate::router::pool::Written { context: Some(200_000), ..crate::router::pool::Written::default() };
        stand.router.pool.write("claude", "smart-model", Some(&written)).unwrap();
        let (status, text) = call(&stand, "GET", MODELS, Some("vgw_agent"), HERE, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(
            json_of(&text),
            json!({ "object": "list", "data": [
                { "id": "duowave/fast", "object": "model", "created": 0, "owned_by": "duowave" },
                { "id": "duowave/smart", "object": "model", "created": 0, "owned_by": "duowave", "context_length": 200_000 }
            ] })
        );
    }

    /// A model that writes nothing: the stream begins after a little wait, a comment line keeps it open, and the agent
    /// hanging up stops the model.
    #[tokio::test(start_paused = true)]
    async fn keeps_a_quiet_stream_open_and_the_agent_hanging_up_stops_the_model() {
        let smart = Model::silent();
        let stand = stand(brain(quiet(), smart.clone()));
        let body = json!({ "stream": true, "messages": user("Думай долго") });
        let response = routes()
            .with_state(stand.clone())
            .oneshot(request("POST", COMPLETIONS, Some("vgw_agent"), HERE, &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "text/event-stream; charset=utf-8");
        let mut stream = response.into_body().into_data_stream();
        let first = stream.next().await.unwrap().unwrap();
        assert_eq!(&first[..], b": keepalive\n\n");
        let stop = smart.stops.lock().unwrap()[0].clone();
        assert!(!stop.is_cancelled());
        drop(stream);
        assert!(stop.is_cancelled(), "the agent hung up: the model stops");
    }
}
