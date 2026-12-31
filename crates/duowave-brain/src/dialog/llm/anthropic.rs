//! Claude over the Messages API, streamed, with raw HTTP: the request the Node gateway sent through
//! @anthropic-ai/sdk 1.3.0 (`client.beta.messages.stream`) and the message its stream helper put together.
//!
//! Thinking stays adaptive (Opus 5.5 cannot turn it off) and the effort, low by default, keeps the first words
//! quick. When a safety classifier declines, the API retries on the model Anthropic picks for that category
//! (`fallbacks: "default"`); Haiku has no fallback. Tools are client tools: their calls come back once the turn is
//! over, with the turn to continue from. The stable part of the instructions, with the tools before it, is marked
//! for the prompt cache when it is long; the time and the lookup's data come after the mark.
//!
//! As the SDK: `anthropic-version: 2026-10-21`, the key as `Authorization: Bearer`, one retry (connection errors,
//! 408, 409, 429, 5xx, or what `x-should-retry` says; after `retry-after(-ms)` or half a second), ten minutes for the
//! response to start. Not sent: the SDK's telemetry headers (`X-Stainless-*`, its User-Agent).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail};
use futures::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::describe_http_error as describe;
use super::llm_client::{
    bearer_of, describe_models, interrupted, AssistantTurn, LlmClient, LlmEvent, LlmMessage, LlmRequest, LlmSettings,
    LlmStream, LlmUsage, ToolCall, ToolCallCut, ToolChoice,
};
use super::sse::{Lines, SseDecoder, SseEvent};
use crate::dialog::generator::{generate, Yielder};
use crate::utils::http::client;

/// Where Claude is asked when a panel provider names no other address (the environment's is not borrowed).
pub const ANTHROPIC_BASE_URL: &str = "https://api.anthropic.com";

/// The API version the SDK sent.
pub const ANTHROPIC_VERSION: &str = "2026-10-21";

/// The beta that lets the API answer a declined request with the fallback model.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// The beta that lets a request say what to do with thinking whose earlier talk changed.
const BINDING_BETA: &str = "thinking-binding-controls-2026-08-01";

/// Its refusal's words that stay (Anthropic: match on these alone, the error has no code of its own).
const OTHER_TALK: &str = "The block is bound to a different conversation";

/// Below this many characters of tools and instructions the prefix is not marked for the cache: Anthropic caches
/// only long prefixes, and a write costs more than a plain read. MCP tools make the prefix long.
const CACHE_MIN_CHARS: usize = 6000;

/// A spoken answer cannot wait out a long backoff.
const MAX_RETRIES: u32 = 1;

/// The SDK's timeout: for the response to start, not for the whole stream.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(600);

pub struct AnthropicLlm {
    settings: LlmSettings,
    description: String,
    bound: Bound,
}

/// The models that refused thinking after a talk that changed: asked from then on to leave out what no longer fits, so
/// a caller that cuts its earlier messages at each step (ScreenWave keeps only the newest frame) pays one refusal, not
/// one a step (fix 39 of docs/plans/continuous-talk-b9-fixes.md).
type Bound = Arc<Mutex<HashSet<String>>>;

impl AnthropicLlm {
    pub fn new(settings: LlmSettings) -> AnthropicLlm {
        let description = format!("{} via Anthropic, effort {}", describe_models(&settings.models), settings.effort);
        AnthropicLlm { settings, description, bound: Bound::default() }
    }
}

impl LlmClient for AnthropicLlm {
    fn description(&self) -> String {
        self.description.clone()
    }

    fn tools(&self) -> bool {
        true
    }

    fn stream(&self, request: LlmRequest, cancel: CancellationToken) -> LlmStream {
        let settings = self.settings.clone();
        let bound = self.bound.clone();
        generate(move |y| async move {
            let limits = settings.limits.clone();
            let result = match super::llm_client::claim(limits.as_ref()) {
                Ok(_) => run(&settings, &bound, &request, &cancel, &y).await,
                Err(paused) => Err(paused),
            };
            super::llm_client::settle(limits.as_ref(), &result);
            if let Err(error) = result {
                y.send(Err(error)).await;
            }
        })
    }
}

async fn run(
    settings: &LlmSettings,
    bound: &Bound,
    request: &LlmRequest,
    cancel: &CancellationToken,
    y: &Yielder<anyhow::Result<LlmEvent>>,
) -> anyhow::Result<()> {
    let key = credentials(settings).await?;
    let model = request.model.clone().filter(|model| !model.is_empty()).unwrap_or_else(|| settings.model.clone());
    let haiku = model.contains("haiku");
    let mut body = body_of(settings, request, &model, haiku);
    let mut headers = headers_of(settings, &key, haiku)?;
    let url = messages_url(settings.base_url.as_deref().filter(|url| !url.is_empty()).unwrap_or(ANTHROPIC_BASE_URL));
    let limits = settings.limits.as_ref();
    let known = bound.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(&model);
    if known && has_thinking(&body) {
        drop_what_changed(&mut body, &mut headers, haiku)?;
    }
    let response = match open(&url, headers.clone(), body.to_string(), cancel, limits).await {
        // Thinking after a talk that changed: once more, the API leaving out what no longer fits (fix 34 of
        // docs/plans/continuous-talk-b9-fixes.md). The answer matters more than the thinking of earlier turns.
        Err(error) if error.to_string().contains(OTHER_TALK) => {
            tracing::warn!(target: "llm", "{model}: thinking of a changed talk is left out: {error}");
            bound.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(model.clone());
            drop_what_changed(&mut body, &mut headers, haiku)?;
            open(&url, headers, body.to_string(), cancel, limits).await?
        }
        opened => opened?,
    };

    let mut message = Message::default();
    let mut text = String::new();
    let mut lines = Lines::default();
    let mut decoder = SseDecoder::default();
    let mut chunks = response.bytes_stream();
    loop {
        let chunk = tokio::select! {
            _ = cancel.cancelled() => return Err(aborted()),
            chunk = chunks.next() => chunk,
        };
        let (got, ended) = match chunk {
            Some(Ok(bytes)) => (lines.push(&bytes), false),
            Some(Err(error)) => return Err(interrupted(format!("Anthropic stream broke: {}", describe(&error)))),
            None => (lines.finish().into_iter().collect(), true),
        };
        for line in got {
            let Some(event) = decoder.line(&line) else { continue };
            if let Some(delta) = handle(&mut message, event)? {
                text.push_str(&delta);
                y.send(Ok(LlmEvent::Text(delta))).await;
            }
        }
        if ended {
            break;
        }
    }
    let turn = message.finish(text)?;
    for call in &turn.tool_calls {
        y.send(Ok(LlmEvent::Tool(call.clone()))).await;
    }
    y.send(Ok(LlmEvent::Turn(turn))).await;
    Ok(())
}

/// Asks the API to leave out the thinking whose earlier talk changed, in place of a refusal.
fn drop_what_changed(body: &mut Value, headers: &mut HeaderMap, haiku: bool) -> anyhow::Result<()> {
    body["thinking"] = json!({
        "type": "adaptive",
        "block_binding": { "prefix_mismatch_behavior": "drop_block" },
    });
    let betas = if haiku { BINDING_BETA.to_string() } else { format!("{FALLBACK_BETA},{BINDING_BETA}") };
    headers.insert("anthropic-beta", HeaderValue::from_str(&betas)?);
    Ok(())
}

/// Whether the request sends back thinking of earlier turns.
fn has_thinking(body: &Value) -> bool {
    let messages = body["messages"].as_array().into_iter().flatten();
    messages
        .filter_map(|message| message["content"].as_array())
        .flatten()
        .any(|block| matches!(block["type"].as_str(), Some("thinking" | "redacted_thinking")))
}

/// The key. From .env: LLM_API_KEY, else ANTHROPIC_API_KEY or ANTHROPIC_AUTH_TOKEN (LlmSettings::from_dialog). A
/// panel provider uses its own key (or its sign-in's access) only: without one every request fails with a plain reason
/// instead of quietly spending the environment's key. (The SDK's `ant auth login` profiles are not read.)
async fn credentials(settings: &LlmSettings) -> anyhow::Result<String> {
    match bearer_of(settings).await? {
        Some(key) => Ok(key),
        None if settings.explicit => bail!("no API key: add it to the provider in the panel"),
        None => bail!("no API key: set LLM_API_KEY or ANTHROPIC_API_KEY"),
    }
}

/// `{base}/v1/messages`, joined as the SDK joined a path to its base URL.
fn messages_url(base: &str) -> String {
    if base.ends_with('/') {
        format!("{base}v1/messages")
    } else {
        format!("{base}/v1/messages")
    }
}

/// Claude's tool search (BM25 over the deferred tools' names and descriptions), for Thinking's delivery `deferred`.
pub const TOOL_SEARCH: &str = "tool_search_tool_bm25_20251119";
pub const TOOL_SEARCH_NAME: &str = "tool_search_tool_bm25";

/// Characters as JavaScript counted them: the cache threshold is the Node gateway's.
fn js_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn body_of(settings: &LlmSettings, request: &LlmRequest, model: &str, haiku: bool) -> Value {
    let mut tools: Vec<Value> = request
        .tools
        .iter()
        .map(|tool| {
            let mut entry = json!({
                "name": tool.name,
                "description": tool.description,
                "input_schema": tool.parameters,
                "eager_input_streaming": true,
            });
            // Thinking's delivery `deferred`: sent, loaded only when the model finds it.
            if request.deferred.contains(&tool.name) {
                entry["defer_loading"] = json!(true);
            }
            entry
        })
        .collect();
    // The search for the deferred tools; at least one tool stays loaded (the search itself counts).
    if request.tool_search && request.tools.iter().any(|tool| request.deferred.contains(&tool.name)) {
        tools.push(json!({"type": TOOL_SEARCH, "name": TOOL_SEARCH_NAME}));
    }
    let tools_chars =
        if request.tools.is_empty() { 0 } else { js_len(&serde_json::to_string(&request.tools).unwrap_or_default()) };
    let (stable, tail) = request.instructions();
    let mut system: Vec<Value> = Vec::new();
    if let Some(stable) = stable {
        let mut block = json!({"type": "text", "text": stable});
        if js_len(stable) + tools_chars >= CACHE_MIN_CHARS {
            block["cache_control"] = json!({"type": "ephemeral"});
        }
        system.push(block);
    }
    system.extend(tail.map(|tail| json!({"type": "text", "text": tail})));
    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("max_tokens".into(), json!(request.max_tokens.unwrap_or(settings.max_tokens)));
    if !system.is_empty() {
        body.insert("system".into(), Value::Array(system));
    }
    let mut messages = merged(request.messages.iter().map(to_param).collect());
    if request.cache_history {
        mark_last(&mut messages);
    }
    body.insert("messages".into(), Value::Array(messages));
    // A turn before this one spent its whole answer on thinking: this one thinks less.
    let effort = if request.think_less { "low" } else { settings.effort.as_str() };
    body.insert("output_config".into(), json!({ "effort": effort }));
    if !tools.is_empty() {
        body.insert("tools".into(), Value::Array(tools));
        if request.tool_choice == ToolChoice::None {
            body.insert("tool_choice".into(), json!({"type": "none"}));
        }
    }
    if !haiku {
        body.insert("fallbacks".into(), json!("default"));
    }
    body.insert("stream".into(), json!(true));
    Value::Object(body)
}

/// The cache's mark on the last block of the last message: everything up to it is read from the cache next time
/// (docs/plans/audio-interface.md, «кэш истории»). A plain text message becomes one text block for it.
fn mark_last(messages: &mut [Value]) {
    let Some(last) = messages.last_mut() else { return };
    if let Value::String(text) = &last["content"] {
        last["content"] = json!([{ "type": "text", "text": text }]);
    }
    if let Some(block) = last["content"].as_array_mut().and_then(|blocks| blocks.last_mut()) {
        block["cache_control"] = json!({ "type": "ephemeral" });
    }
}

/// Neighbouring messages of the person's side as one: the tools' results and the words that came after them (the
/// workshop's «Вдогонку: …») go as one turn of blocks, so the turns alternate as Claude reads them.
fn merged(messages: Vec<Value>) -> Vec<Value> {
    let blocks = |content: &Value| -> Vec<Value> {
        match content {
            Value::Array(blocks) => blocks.clone(),
            Value::String(text) => vec![json!({"type": "text", "text": text})],
            other => vec![other.clone()],
        }
    };
    let mut out: Vec<Value> = Vec::with_capacity(messages.len());
    for message in messages {
        match out.last_mut() {
            Some(last) if last["role"] == "user" && message["role"] == "user" => {
                let mut content = blocks(&last["content"]);
                content.extend(blocks(&message["content"]));
                last["content"] = Value::Array(content);
            }
            _ => out.push(message),
        }
    }
    out
}

/// Whether JavaScript took a value for true: the Node gateway sent `native` back when it was.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// A picture as Claude takes it, in a person's message and in a tool's result alike.
fn picture_block(picture: &crate::dialog::llm::LlmPicture) -> Value {
    json!({"type": "image", "source": {
        "type": "base64", "media_type": picture.media_type, "data": picture.base64(),
    }})
}

fn to_param(message: &LlmMessage) -> Value {
    match message {
        LlmMessage::Tool(results) => {
            let content: Vec<Value> = results
                .iter()
                .map(|result| {
                    let mut block = json!({"type": "tool_result", "tool_use_id": result.id, "content": result.content});
                    if !result.pictures.is_empty() {
                        let mut content = vec![json!({"type": "text", "text": result.content})];
                        content.retain(|_| !result.content.trim().is_empty());
                        content.extend(result.pictures.iter().map(picture_block));
                        block["content"] = Value::Array(content);
                    }
                    if result.is_error {
                        block["is_error"] = json!(true);
                    }
                    block
                })
                .collect();
            json!({"role": "user", "content": content})
        }
        // Thinking blocks are valid only as the model wrote them: the turn goes back as it came.
        LlmMessage::Assistant(turn) if turn.native.as_ref().is_some_and(truthy) => {
            json!({"role": "assistant", "content": turn.native})
        }
        LlmMessage::Assistant(turn) if !turn.tool_calls.is_empty() => {
            let mut content = Vec::new();
            if !turn.content.trim().is_empty() {
                content.push(json!({"type": "text", "text": turn.content}));
            }
            for call in &turn.tool_calls {
                content.push(json!({"type": "tool_use", "id": call.id, "name": call.name, "input": call.input}));
            }
            json!({"role": "assistant", "content": content})
        }
        LlmMessage::Assistant(turn) => json!({"role": "assistant", "content": turn.content}),
        LlmMessage::User(text) => json!({"role": "user", "content": text}),
        LlmMessage::UserPictures { text, pictures } => {
            let mut content: Vec<Value> = pictures.iter().map(picture_block).collect();
            if !text.trim().is_empty() {
                content.push(json!({"type": "text", "text": text}));
            }
            json!({"role": "user", "content": content})
        }
    }
}

fn headers_of(settings: &LlmSettings, key: &str, haiku: bool) -> anyhow::Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert("anthropic-version", HeaderValue::from_static(ANTHROPIC_VERSION));
    let mut bearer =
        HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| anyhow!("the API key is not a header value"))?;
    bearer.set_sensitive(true);
    headers.insert(AUTHORIZATION, bearer);
    // The provider's own headers over those, as the SDK's defaultHeaders were.
    for (name, value) in &settings.headers {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| anyhow!("not a header name: {name}"))?;
        let value = HeaderValue::from_str(value).map_err(|_| anyhow!("not a value for the header {name}"))?;
        headers.insert(name, value);
    }
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    if !haiku {
        headers.insert("anthropic-beta", HeaderValue::from_static(FALLBACK_BETA));
    }
    Ok(headers)
}

fn aborted() -> anyhow::Error {
    anyhow!("Request was aborted.")
}

/// The request until the response starts, retried once as the SDK did.
async fn open(
    url: &str,
    headers: HeaderMap,
    body: String,
    cancel: &CancellationToken,
    limits: Option<&super::llm_client::ProviderCell>,
) -> anyhow::Result<reqwest::Response> {
    if let Some(refused) = super::llm_client::egress_refusal(url) {
        return Err(refused);
    }
    let mut retries = MAX_RETRIES;
    loop {
        let send = client().post(url).headers(headers.clone()).body(body.clone()).send();
        let outcome = tokio::select! {
            _ = cancel.cancelled() => return Err(aborted()),
            outcome = tokio::time::timeout(RESPONSE_TIMEOUT, send) => outcome,
        };
        let asked_wait = match outcome {
            Ok(Ok(response)) if response.status().is_success() => return Ok(response),
            Ok(Ok(response)) => {
                // A long wait asked (a limit until a time) is not waited out here: the limit says it.
                let long = retry_after(response.headers()).is_some_and(|wait| wait > LONGEST_RETRY_WAIT);
                if retries == 0 || long || !should_retry(&response) {
                    let status = response.status().as_u16();
                    let headers = response.headers().clone();
                    let text = tokio::select! {
                        _ = cancel.cancelled() => return Err(aborted()),
                        text = response.text() => text.unwrap_or_else(|error| error.to_string()),
                    };
                    if let Some(refused) =
                        limits.and_then(|cell| super::llm_client::refusal(cell, status, &headers, &text))
                    {
                        return Err(refused);
                    }
                    return Err(status_error(status, &text));
                }
                retry_after(response.headers())
            }
            // The person reads words; the transport's details stay in the log.
            Ok(Err(error)) if retries == 0 => {
                tracing::warn!(target: "llm", "cannot reach Anthropic: Connection error. ({})", describe(&error));
                return Err(interrupted(unreachable()));
            }
            Err(_) if retries == 0 => {
                tracing::warn!(target: "llm", "cannot reach Anthropic: Request timed out.");
                return Err(interrupted(timed_out()));
            }
            Ok(Err(_)) | Err(_) => None,
        };
        let wait = asked_wait.unwrap_or_else(|| default_retry_delay(MAX_RETRIES - retries));
        retries -= 1;
        tokio::select! {
            _ = cancel.cancelled() => return Err(aborted()),
            _ = tokio::time::sleep(wait) => {}
        }
    }
}

/// The longest `retry-after` the one retry waits out: longer is a limit until a time (limits.rs).
const LONGEST_RETRY_WAIT: Duration = Duration::from_secs(60);

/// Anthropic could not be reached: said to the person (the brain's check, «Спросить мозг»).
fn unreachable() -> String {
    crate::tr!(services::claude_is_unavailable)
}

/// Anthropic took the request and did not answer in time.
fn timed_out() -> String {
    crate::tr!(services::claude_is_unavailable_now)
}

fn should_retry(response: &reqwest::Response) -> bool {
    match response.headers().get("x-should-retry").and_then(|value| value.to_str().ok()) {
        Some("true") => return true,
        Some("false") => return false,
        _ => {}
    }
    let status = response.status().as_u16();
    matches!(status, 408 | 409 | 429) || status >= 500
}

/// The wait the API asked for: `retry-after-ms`, or `retry-after` in seconds or as a date; None for none usable.
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).map(str::trim);
    // A zero `retry-after-ms` does not count, as for the SDK: `retry-after` decides then.
    let ms =
        header("retry-after-ms").and_then(|value| value.parse::<f64>().ok()).filter(|ms| *ms != 0.0).or_else(|| {
            let value = header("retry-after")?;
            match value.parse::<f64>() {
                Ok(seconds) => Some(seconds * 1000.0),
                Err(_) => chrono::DateTime::parse_from_rfc2822(value)
                    .ok()
                    .map(|at| (at.timestamp_millis() - chrono::Utc::now().timestamp_millis()) as f64),
            }
        })?;
    (ms > 0.0 && ms <= 2f64.powi(31) - 1.0).then(|| Duration::from_secs_f64(ms / 1000.0))
}

/// Half a second, doubling per retry up to eight, less up to a quarter of jitter.
fn default_retry_delay(retries_done: u32) -> Duration {
    let seconds = (0.5 * 2f64.powi(retries_done as i32)).min(8.0);
    let jitter = 1.0 - rand::random::<f64>() * 0.25;
    Duration::from_secs_f64(seconds * jitter)
}

/// The SDK's error message for a status: «401 {"type":"error",…}», its body's message when it has one.
fn api_message(status: u16, text: &str) -> String {
    let detail = match serde_json::from_str::<Value>(text) {
        Ok(json) => match json.get("message") {
            Some(Value::String(message)) if !message.is_empty() => message.clone(),
            Some(message) if truthy(message) => message.to_string(),
            _ => json.to_string(),
        },
        Err(_) if text.is_empty() => return format!("{status} status code (no body)"),
        Err(_) => text.to_string(),
    };
    format!("{status} {detail}")
}

/// Readable reasons for the log, as the Node gateway explained the SDK's typed errors.
fn status_error(status: u16, text: &str) -> anyhow::Error {
    let message = api_message(status, text);
    match status {
        401 => anyhow!("Anthropic rejected the API key"),
        404 => anyhow!("Anthropic does not know the model: {message}"),
        429 => anyhow!("Anthropic rate limit: {message}"),
        _ => anyhow!("Anthropic API {status}: {message}"),
    }
}

/// One server-sent event: the text it adds, if any. Events without a name and pings are skipped, as by the SDK.
fn handle(message: &mut Message, event: SseEvent) -> anyhow::Result<Option<String>> {
    match event.event.as_deref() {
        None | Some("ping") => Ok(None),
        // An error mid-answer. The service overloaded or failing on its side (529, 500) may pass: asked again later.
        Some("error") => {
            let data: Option<Value> = serde_json::from_str(&event.data).ok();
            let message = format!("Anthropic API ?: {}", event.data);
            match data.as_ref().and_then(|data| data.pointer("/error/type")).and_then(Value::as_str) {
                Some("overloaded_error" | "api_error") => Err(interrupted(message)),
                _ => Err(anyhow!(message)),
            }
        }
        Some(_) if event.data.is_empty() => Ok(None),
        Some(_) => {
            let data: Value = serde_json::from_str(&event.data)
                .map_err(|error| anyhow!("Anthropic sent an event that is not JSON: {error}"))?;
            message.apply(&data)
        }
    }
}

/// The message as the stream builds it: content blocks with their deltas applied, the stop reason, the usage.
#[derive(Debug, Default)]
struct Message {
    started: bool,
    stopped: bool,
    content: Vec<Value>,
    /// The partial JSON of tool inputs, by block.
    inputs: HashMap<usize, String>,
    /// A finished block's input as it streamed: a cut-off call names its file from it.
    streamed: HashMap<usize, String>,
    /// A tool input that did not parse.
    unparsed: Option<String>,
    stop_reason: Option<String>,
    stop_details: Value,
    usage: Usage,
}

#[derive(Debug, Default)]
struct Usage {
    input: u64,
    output: u64,
    cache_read: Option<u64>,
    cache_write: Option<u64>,
}

fn count(usage: Option<&Value>, name: &str) -> Option<u64> {
    usage.and_then(|usage| usage.get(name)).and_then(Value::as_u64)
}

/// The blocks whose input streams as JSON.
fn takes_input(kind: &str) -> bool {
    matches!(kind, "tool_use" | "server_tool_use" | "mcp_tool_use")
}

fn append(block: &mut Map<String, Value>, field: &str, piece: &str) {
    let mut text = block.get(field).and_then(Value::as_str).unwrap_or("").to_string();
    text.push_str(piece);
    block.insert(field.into(), Value::String(text));
}

impl Message {
    fn apply(&mut self, event: &Value) -> anyhow::Result<Option<String>> {
        let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
        let index = event.get("index").and_then(Value::as_u64).map(|index| index as usize);
        match kind {
            "message_start" => {
                if self.started {
                    bail!("Unexpected event order, got message_start before receiving \"message_stop\"");
                }
                self.started = true;
                let message = event.get("message");
                self.content = message
                    .and_then(|message| message.get("content"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                self.stop_reason =
                    message.and_then(|message| message.get("stop_reason")).and_then(Value::as_str).map(str::to_string);
                let usage = message.and_then(|message| message.get("usage"));
                self.usage = Usage {
                    input: count(usage, "input_tokens").unwrap_or(0),
                    output: count(usage, "output_tokens").unwrap_or(0),
                    cache_read: count(usage, "cache_read_input_tokens"),
                    cache_write: count(usage, "cache_creation_input_tokens"),
                };
            }
            "content_block_start" if self.started => {
                self.content.push(event.get("content_block").cloned().unwrap_or(Value::Null));
            }
            "content_block_delta" => {
                let delta = event.get("delta").unwrap_or(&Value::Null);
                let delta_kind = delta.get("type").and_then(Value::as_str).unwrap_or("");
                if let (true, Some(index)) = (self.started, index) {
                    self.merge(index, delta_kind, delta);
                }
                if delta_kind == "text_delta" {
                    return Ok(Some(delta.get("text").and_then(Value::as_str).unwrap_or("").to_string()));
                }
            }
            "content_block_stop" if self.started => {
                if let Some(index) = index {
                    self.close(index);
                }
            }
            "message_delta" if self.started => {
                let delta = event.get("delta");
                self.stop_reason =
                    delta.and_then(|delta| delta.get("stop_reason")).and_then(Value::as_str).map(str::to_string);
                self.stop_details = delta.and_then(|delta| delta.get("stop_details")).cloned().unwrap_or(Value::Null);
                // The counters are whole-message totals, sent when they apply: overwritten, never added.
                let usage = event.get("usage");
                if let Some(output) = count(usage, "output_tokens") {
                    self.usage.output = output;
                }
                if let Some(input) = count(usage, "input_tokens") {
                    self.usage.input = input;
                }
                if let Some(written) = count(usage, "cache_creation_input_tokens") {
                    self.usage.cache_write = Some(written);
                }
                if let Some(read) = count(usage, "cache_read_input_tokens") {
                    self.usage.cache_read = Some(read);
                }
            }
            "message_stop" if self.started => self.stopped = true,
            _ => {}
        }
        Ok(None)
    }

    fn merge(&mut self, index: usize, delta_kind: &str, delta: &Value) {
        let Some(block) = self.content.get_mut(index).and_then(Value::as_object_mut) else { return };
        let kind = block.get("type").and_then(Value::as_str).unwrap_or("").to_string();
        let piece = |field: &str| delta.get(field).and_then(Value::as_str).unwrap_or("");
        match (delta_kind, kind.as_str()) {
            ("text_delta", "text") => append(block, "text", piece("text")),
            ("citations_delta", "text") => {
                let mut citations = block.get("citations").and_then(Value::as_array).cloned().unwrap_or_default();
                citations.push(delta.get("citation").cloned().unwrap_or(Value::Null));
                block.insert("citations".into(), Value::Array(citations));
            }
            ("input_json_delta", kind) if takes_input(kind) => {
                self.inputs.entry(index).or_default().push_str(piece("partial_json"));
            }
            ("thinking_delta", "thinking") => append(block, "thinking", piece("thinking")),
            ("signature_delta", "thinking") => {
                block.insert("signature".into(), delta.get("signature").cloned().unwrap_or(Value::Null));
            }
            ("compaction_delta", "compaction") => {
                block.insert("content".into(), delta.get("content").cloned().unwrap_or(Value::Null));
                if let Some(encrypted) = delta.get("encrypted_content") {
                    block.insert("encrypted_content".into(), encrypted.clone());
                }
            }
            _ => {}
        }
    }

    /// A finished block: a tool's streamed input becomes its `input` ({} when nothing streamed).
    fn close(&mut self, index: usize) {
        let Some(buffer) = self.inputs.remove(&index) else { return };
        let Some(block) = self.content.get_mut(index).and_then(Value::as_object_mut) else { return };
        let input = if buffer.is_empty() {
            Value::Object(Map::new())
        } else {
            serde_json::from_str(&buffer).unwrap_or_else(|error| {
                self.unparsed.get_or_insert(format!(
                    "Unable to parse tool parameter JSON from model. Please retry your request or adjust your prompt. \
                     Error: {error}. JSON: {buffer}"
                ));
                Value::Object(Map::new())
            })
        };
        block.insert("input".into(), input);
        self.streamed.insert(index, buffer);
    }

    /// The turn, once the stream is over: its tool calls, its blocks as they came (`native`) and the usage.
    fn finish(self, text: String) -> anyhow::Result<AssistantTurn> {
        let out_of_tokens = self.stop_reason.as_deref() == Some("max_tokens");
        // A cut-off input fails as running out of tokens below (the SDK parsed partial JSON); a broken one fails here.
        if let (Some(problem), false) = (&self.unparsed, out_of_tokens) {
            bail!("{problem}");
        }
        // The connection closed before the message was whole: a broken stream, as the network's fault.
        if !self.started {
            return Err(interrupted("request ended without sending any chunks"));
        }
        if !self.stopped {
            return Err(interrupted("stream ended without producing a Message with role=assistant"));
        }
        if self.stop_reason.as_deref() == Some("refusal") {
            let category = self.stop_details.get("category").and_then(Value::as_str).unwrap_or("no category");
            bail!("Claude declined to answer ({category})");
        }
        let mut calls = Vec::new();
        for (index, block) in self.content.iter().enumerate() {
            if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                continue;
            }
            // A cut-off turn may hold a truncated input: no command is run on it.
            if out_of_tokens {
                let name = block.get("name").and_then(Value::as_str).unwrap_or_default();
                let streamed = self.streamed.get(&index).or_else(|| self.inputs.get(&index));
                return Err(anyhow::Error::new(ToolCallCut::new(
                    "Claude",
                    name,
                    streamed.map(String::as_str).unwrap_or_default(),
                )));
            }
            calls.push(ToolCall {
                id: block.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                name: block.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                input: block.get("input").and_then(Value::as_object).cloned().unwrap_or_default(),
                error: None,
                written: None,
            });
        }
        let usage = LlmUsage {
            input: self.usage.input,
            output: self.usage.output,
            cache_read: self.usage.cache_read.filter(|n| *n > 0),
            cache_write: self.usage.cache_write.filter(|n| *n > 0),
            charged: None,
        };
        Ok(AssistantTurn {
            content: text,
            tool_calls: calls,
            native: Some(Value::Array(self.content)),
            usage: Some(usage),
            out_of_tokens,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DialogProvider, ModelPair};
    use crate::dialog::llm::{LlmTool, ToolResult};
    use axum::extract::State;
    use axum::http::HeaderMap as Headers;
    use axum::response::IntoResponse;
    use axum::routing::post;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    type Recorded = Arc<Mutex<Vec<(Value, Headers)>>>;

    struct Stub {
        url: String,
        requests: Recorded,
        /// The events of the next answers; one text block «Привет.» when empty.
        script: Arc<Mutex<Vec<String>>>,
    }

    fn event(name: &str, data: Value) -> String {
        format!("event: {name}\ndata: {data}\n\n")
    }

    /// Anthropic's streaming Messages API, enough for the client: one text block «Привет.».
    fn hello() -> String {
        [
            event(
                "message_start",
                json!({"type": "message_start", "message": {"id": "msg_1", "type": "message", "role": "assistant",
                    "model": "claude-test", "content": [], "stop_reason": null, "stop_sequence": null,
                    "usage": {"input_tokens": 12, "output_tokens": 1, "cache_read_input_tokens": 2000}}}),
            ),
            event(
                "content_block_start",
                json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
            ),
            event("ping", json!({"type": "ping"})),
            event(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "Привет."}}),
            ),
            event("content_block_stop", json!({"type": "content_block_stop", "index": 0})),
            event(
                "message_delta",
                json!({"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": null},
                    "usage": {"output_tokens": 3}}),
            ),
            event("message_stop", json!({"type": "message_stop"})),
        ]
        .concat()
    }

    async fn messages(
        State((requests, script)): State<(Recorded, Arc<Mutex<Vec<String>>>)>,
        headers: Headers,
        body: String,
    ) -> axum::response::Response {
        requests.lock().unwrap().push((serde_json::from_str(&body).unwrap(), headers));
        let next = script.lock().unwrap().pop();
        ([(CONTENT_TYPE, "text/event-stream")], next.unwrap_or_else(hello)).into_response()
    }

    async fn stub() -> Stub {
        let requests: Recorded = Arc::default();
        let script: Arc<Mutex<Vec<String>>> = Arc::default();
        let app =
            axum::Router::new().route("/v1/messages", post(messages)).with_state((requests.clone(), script.clone()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        Stub { url, requests, script }
    }

    fn settings(url: &str, explicit: bool, key: Option<&str>) -> LlmSettings {
        LlmSettings {
            provider: DialogProvider::Anthropic,
            model: "claude-haiku-test".into(),
            models: ModelPair { fast: "claude-haiku-test".into(), smart: "claude-haiku-test".into() },
            base_url: Some(url.into()),
            api_key: key.map(str::to_string),
            max_tokens: 300,
            effort: "low".into(),
            explicit,
            headers: BTreeMap::new(),
            tokens_field: Default::default(),
            reasoning_effort: false,
            access: None,
            api: Default::default(),
            limits: None,
        }
    }

    fn ask(text: &str) -> Vec<LlmMessage> {
        vec![LlmMessage::User(text.into())]
    }

    async fn events(llm: &AnthropicLlm, request: LlmRequest) -> anyhow::Result<Vec<LlmEvent>> {
        llm.stream(request, CancellationToken::new()).collect::<Vec<_>>().await.into_iter().collect()
    }

    /// Rehearsal 16.11: «Спросить мозг» showed «cannot reach Anthropic: Connection error. (…)». Words now, the
    /// details in the log; the brain's card still reads it as an address that does not answer.
    #[tokio::test]
    async fn an_unreachable_anthropic_is_said_in_words() {
        use crate::dialog::llm::Interrupted;
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let llm = AnthropicLlm::new(settings(&format!("http://127.0.0.1:{port}"), true, Some("panel-key")));
        let request = LlmRequest { system: "s".into(), messages: ask("q"), ..LlmRequest::default() };
        let error = events(&llm, request).await.unwrap_err();
        assert!(error.is::<Interrupted>(), "{error}");
        assert_eq!(format!("{error:#}"), "Claude сейчас недоступен: нет связи с Anthropic.");
    }

    #[tokio::test]
    async fn a_stream_cut_short_or_overloaded_is_interrupted_and_a_refused_one_is_not() {
        use crate::dialog::llm::Interrupted;
        let server = stub().await;
        let cut = hello().split("event: message_stop").next().unwrap().to_string();
        let error = |kind: &str| event("error", json!({"type": "error", "error": {"type": kind, "message": "x"}}));
        // Answers go from the end: the cut stream first.
        server.script.lock().unwrap().extend([error("invalid_request_error"), error("overloaded_error"), cut]);
        let llm = AnthropicLlm::new(settings(&server.url, true, Some("panel-key")));
        let request = || LlmRequest { system: "s".into(), messages: ask("q"), ..LlmRequest::default() };
        let cut_short = events(&llm, request()).await.unwrap_err();
        assert!(cut_short.is::<Interrupted>(), "{cut_short}");
        let overloaded = events(&llm, request()).await.unwrap_err();
        assert!(overloaded.is::<Interrupted>() && overloaded.to_string().contains("overloaded_error"), "{overloaded}");
        let refused = events(&llm, request()).await.unwrap_err();
        assert!(!refused.is::<Interrupted>() && refused.to_string().contains("invalid_request_error"), "{refused}");
    }

    /// A turn before this one spent its whole answer on thinking: this one thinks less than the owner's effort.
    #[tokio::test]
    async fn thinks_less_after_a_turn_the_thinking_took_whole() {
        let server = stub().await;
        let llm =
            AnthropicLlm::new(LlmSettings { effort: "high".into(), ..settings(&server.url, true, Some("panel-key")) });
        let request =
            |think_less| LlmRequest { system: "s".into(), messages: ask("q"), think_less, ..LlmRequest::default() };
        let effort = || server.requests.lock().unwrap().last().unwrap().0["output_config"].clone();
        events(&llm, request(false)).await.unwrap();
        assert_eq!(effort(), json!({"effort": "high"}));
        events(&llm, request(true)).await.unwrap();
        assert_eq!(effort(), json!({"effort": "low"}));
    }

    #[tokio::test]
    async fn never_borrows_the_environments_key_for_a_provider_from_the_panel() {
        let server = stub().await;
        let llm = AnthropicLlm::new(settings(&server.url, true, None));
        let request = LlmRequest { system: "s".into(), messages: ask("q"), ..LlmRequest::default() };
        let error = events(&llm, request).await.unwrap_err();
        assert!(error.to_string().contains("no API key"), "{error}");
        assert!(server.requests.lock().unwrap().is_empty(), "nothing is sent without the provider's own key");
    }

    #[tokio::test]
    async fn uses_the_panel_key_marks_a_long_stable_prefix_for_the_cache_and_puts_the_time_after_it() {
        let server = stub().await;
        let llm = AnthropicLlm::new(settings(&server.url, true, Some("panel-key")));
        let tools = vec![LlmTool {
            name: "search".into(),
            description: "Search.".into(),
            parameters: json!({"type": "object", "properties": {}}),
        }];
        let request = LlmRequest {
            system: "Характер. ".repeat(700),
            system_tail: Some("Сейчас 10:00.".into()),
            messages: ask("q"),
            tools,
            tool_choice: ToolChoice::None,
            ..LlmRequest::default()
        };
        let out = events(&llm, request).await.unwrap();
        let (body, headers) = server.requests.lock().unwrap().last().cloned().unwrap();
        assert_eq!(headers["authorization"], "Bearer panel-key");
        assert_eq!(headers["anthropic-version"], ANTHROPIC_VERSION);
        assert!(headers.get("anthropic-beta").is_none(), "Haiku has no fallback");
        assert!(!format!("{headers:?}").contains("environment-key"));
        assert_eq!(body["system"][0]["cache_control"], json!({"type": "ephemeral"}));
        assert_eq!(body["system"][1], json!({"type": "text", "text": "Сейчас 10:00."}));
        assert_eq!(body["tool_choice"], json!({"type": "none"}));
        assert_eq!(body["tools"][0]["input_schema"], json!({"type": "object", "properties": {}}));
        assert_eq!(body["tools"][0]["eager_input_streaming"], json!(true));
        assert_eq!(body["output_config"], json!({"effort": "low"}));
        assert_eq!(body["stream"], json!(true));
        assert_eq!(body["max_tokens"], json!(300));
        assert!(body.get("fallbacks").is_none());
        assert_eq!(out[0], LlmEvent::Text("Привет.".into()));
        let Some(LlmEvent::Turn(turn)) = out.last() else { panic!("no turn: {out:?}") };
        assert_eq!(
            turn.usage,
            Some(LlmUsage { input: 12, output: 3, cache_read: Some(2000), cache_write: None, charged: None })
        );
        assert_eq!(turn.content, "Привет.");
        assert_eq!(turn.native, Some(json!([{"type": "text", "text": "Привет."}])));
    }

    /// Live, 25.12: an agent asked about a picture with no instructions at all, and every such request came back «system:
    /// text content blocks must be non-empty». No block without words leaves, in the instructions or in the messages.
    #[tokio::test]
    async fn sends_no_instructions_when_there_are_none_and_no_block_without_words() {
        let server = stub().await;
        let llm = AnthropicLlm::new(settings(&server.url, true, Some("panel-key")));
        let picture = crate::dialog::llm::LlmPicture::jpeg(vec![1, 2, 3]);
        let messages = vec![LlmMessage::UserPictures { text: " ".into(), pictures: vec![picture] }];
        let request = |system: &str, tail: Option<&str>| LlmRequest {
            system: system.into(),
            system_tail: tail.map(str::to_string),
            messages: messages.clone(),
            ..LlmRequest::default()
        };
        let sent = || server.requests.lock().unwrap().last().unwrap().0.clone();
        for (system, tail) in [("", None), ("", Some("")), (" \n", Some("  "))] {
            events(&llm, request(system, tail)).await.unwrap();
            assert!(sent().get("system").is_none(), "{system:?} {tail:?}: {}", sent()["system"]);
        }
        assert_eq!(sent()["messages"][0]["content"].as_array().unwrap().len(), 1, "the picture alone");
        events(&llm, request("", Some("Сейчас 10:00."))).await.unwrap();
        assert_eq!(sent()["system"], json!([{"type": "text", "text": "Сейчас 10:00."}]));
        events(&llm, request("Коротко.\n", Some("Сейчас 10:00."))).await.unwrap();
        let both = json!([{"type": "text", "text": "Коротко.\n"}, {"type": "text", "text": "Сейчас 10:00."}]);
        assert_eq!(sent()["system"], both, "with words they go as they are: the cache reads them by the byte");
    }

    #[tokio::test]
    async fn does_not_mark_a_short_prompt_for_the_cache_a_write_would_cost_more_than_it_saves() {
        let server = stub().await;
        let llm = AnthropicLlm::new(settings(&server.url, true, Some("panel-key")));
        events(&llm, LlmRequest { system: "Коротко.".into(), messages: ask("q"), ..LlmRequest::default() })
            .await
            .unwrap();
        let (body, _) = server.requests.lock().unwrap().last().cloned().unwrap();
        assert_eq!(body["system"], json!([{"type": "text", "text": "Коротко."}]));
    }

    #[tokio::test]
    async fn gives_back_thinking_and_tool_calls_as_they_came_and_asks_the_fallback_for_a_big_model() {
        let server = stub().await;
        let turn_with_tool = [
            event(
                "message_start",
                json!({"type": "message_start", "message": {"content": [], "usage": {"input_tokens": 5, "output_tokens": 0}}}),
            ),
            event(
                "content_block_start",
                json!({"type": "content_block_start", "index": 0,
                    "content_block": {"type": "thinking", "thinking": "", "signature": ""}}),
            ),
            event(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": "Ищу."}}),
            ),
            event(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "sig"}}),
            ),
            event("content_block_stop", json!({"type": "content_block_stop", "index": 0})),
            event(
                "content_block_start",
                json!({"type": "content_block_start", "index": 1,
                    "content_block": {"type": "tool_use", "id": "toolu_1", "name": "search", "input": {}}}),
            ),
            event(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 1,
                    "delta": {"type": "input_json_delta", "partial_json": "{\"q\": \"ко"}}),
            ),
            event(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 1,
                    "delta": {"type": "input_json_delta", "partial_json": "фе\"}"}}),
            ),
            event("content_block_stop", json!({"type": "content_block_stop", "index": 1})),
            event(
                "message_delta",
                json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"},
                    "usage": {"output_tokens": 9, "cache_creation_input_tokens": 7000}}),
            ),
            event("message_stop", json!({"type": "message_stop"})),
        ]
        .concat();
        server.script.lock().unwrap().push(turn_with_tool);
        let mut config = settings(&server.url, false, Some("env-key"));
        config.model = "claude-opus-test".into();
        config.headers.insert("X-Team".into(), "home".into());
        let llm = AnthropicLlm::new(config);
        let out = events(&llm, LlmRequest { system: "s".into(), messages: ask("Найди кофе"), ..LlmRequest::default() })
            .await
            .unwrap();
        let (body, headers) = server.requests.lock().unwrap().last().cloned().unwrap();
        assert_eq!(headers["anthropic-beta"], FALLBACK_BETA);
        assert_eq!(headers["x-team"], "home");
        assert_eq!(body["fallbacks"], json!("default"));
        assert_eq!(body["model"], json!("claude-opus-test"));
        let call = ToolCall {
            id: "toolu_1".into(),
            name: "search".into(),
            input: json!({"q": "кофе"}).as_object().cloned().unwrap(),
            error: None,
            written: None,
        };
        assert_eq!(out[0], LlmEvent::Tool(call.clone()));
        let LlmEvent::Turn(turn) = out[1].clone() else { panic!("{out:?}") };
        assert_eq!(turn.tool_calls, vec![call]);
        assert_eq!(
            turn.usage,
            Some(LlmUsage { input: 5, output: 9, cache_read: None, cache_write: Some(7000), charged: None })
        );
        let native = json!([
            {"type": "thinking", "thinking": "Ищу.", "signature": "sig"},
            {"type": "tool_use", "id": "toolu_1", "name": "search", "input": {"q": "кофе"}},
        ]);
        assert_eq!(turn.native, Some(native.clone()));

        // The next round sends the turn back unchanged, then the result.
        let next = LlmRequest {
            system: "s".into(),
            messages: vec![
                LlmMessage::User("Найди кофе".into()),
                LlmMessage::Assistant(turn),
                LlmMessage::Tool(vec![ToolResult {
                    id: "toolu_1".into(),
                    content: "нет".into(),
                    is_error: true,
                    ..ToolResult::default()
                }]),
            ],
            ..LlmRequest::default()
        };
        events(&llm, next).await.unwrap();
        let (body, _) = server.requests.lock().unwrap().last().cloned().unwrap();
        assert_eq!(body["messages"][1], json!({"role": "assistant", "content": native}));
        assert_eq!(
            body["messages"][2],
            json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_1", "content": "нет", "is_error": true}]})
        );
    }

    /// The history of a long run is cached too: the last message carries the cache's mark (and only with
    /// `cache_history`).
    #[test]
    fn marks_the_last_message_for_the_cache_when_the_history_is_cached() {
        let mut messages = vec![
            json!({"role": "user", "content": "Сделай виджет"}),
            json!({"role": "assistant", "content": "Пишу."}),
            json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}),
        ];
        mark_last(&mut messages);
        assert_eq!(messages[2]["content"][0]["cache_control"], json!({"type": "ephemeral"}));
        assert!(messages[0]["content"].is_string(), "only the last one");
        let mut plain = vec![json!({"role": "user", "content": "Привет"})];
        mark_last(&mut plain);
        assert_eq!(
            plain[0]["content"],
            json!([{"type": "text", "text": "Привет", "cache_control": {"type": "ephemeral"}}])
        );
        let settings = settings("http://127.0.0.1:9", true, Some("key"));
        let request = LlmRequest { messages: vec![LlmMessage::User("Привет".into())], ..LlmRequest::default() };
        let body = body_of(&settings, &request, "claude", false);
        assert!(body["messages"][0]["content"].is_string(), "not without cache_history");
        let request = LlmRequest { cache_history: true, ..request };
        let body = body_of(&settings, &request, "claude", false);
        assert_eq!(body["messages"][0]["content"][0]["cache_control"], json!({"type": "ephemeral"}));
    }

    /// Thinking's delivery `deferred` (docs/plans/thinking.md, §6): the deferred tools are marked and the tool search
    /// comes with them; without deferred tools there is no search.
    #[test]
    fn deferred_tools_are_marked_and_the_search_comes_with_them() {
        let settings = settings("http://127.0.0.1:9", true, Some("key"));
        let tool =
            |name: &str| LlmTool { name: name.into(), description: "d".into(), parameters: json!({"type": "object"}) };
        let request = LlmRequest {
            messages: vec![LlmMessage::User("Привет".into())],
            tools: vec![tool("recall"), tool("set_reminder")],
            deferred: vec!["set_reminder".into()],
            tool_search: true,
            ..LlmRequest::default()
        };
        let body = body_of(&settings, &request, "claude", false);
        assert!(body["tools"][0].get("defer_loading").is_none(), "the card's tool is loaded");
        assert_eq!(body["tools"][1]["defer_loading"], json!(true));
        assert_eq!(body["tools"][2], json!({"type": TOOL_SEARCH, "name": TOOL_SEARCH_NAME}));
        let plain = LlmRequest { deferred: Vec::new(), ..request };
        let body = body_of(&settings, &plain, "claude", false);
        assert_eq!(body["tools"].as_array().map(Vec::len), Some(2), "no search without deferred tools");
    }

    /// The workshop's «Вдогонку: …» after the tools' results goes in the same turn of the person's side: the turns
    /// alternate.
    #[test]
    fn the_words_after_the_tools_results_join_their_turn() {
        let messages = vec![
            json!({"role": "user", "content": "Сделай виджет"}),
            json!({"role": "assistant", "content": [{"type": "tool_use", "id": "t1", "name": "check", "input": {}}]}),
            json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}),
            json!({"role": "user", "content": "Вдогонку: и ещё кнопку."}),
        ];
        let merged = merged(messages);
        assert_eq!(merged.len(), 3);
        assert_eq!(
            merged[2],
            json!({"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "t1", "content": "ok"},
                {"type": "text", "text": "Вдогонку: и ещё кнопку."}
            ]})
        );
        assert_eq!(merged[0], json!({"role": "user", "content": "Сделай виджет"}), "a lone turn stays as it was");
    }

    #[tokio::test]
    async fn explains_failures_and_refusals() {
        assert_eq!(status_error(401, r#"{"type":"error"}"#).to_string(), "Anthropic rejected the API key");
        let unknown = status_error(404, r#"{"type":"error","error":{"type":"not_found_error","message":"model: x"}}"#)
            .to_string();
        assert!(unknown.starts_with("Anthropic does not know the model: 404 {"), "{unknown}");
        assert!(unknown.contains(r#""message":"model: x""#), "the body, compact: {unknown}");
        assert_eq!(status_error(429, r#"{"message":"slow down"}"#).to_string(), "Anthropic rate limit: 429 slow down");
        assert_eq!(status_error(400, "").to_string(), "Anthropic API 400: 400 status code (no body)");
        assert_eq!(status_error(400, "plain").to_string(), "Anthropic API 400: 400 plain");
        let mut refused = Message { started: true, stopped: true, ..Message::default() };
        refused.stop_reason = Some("refusal".into());
        refused.stop_details = json!({"category": "cyber"});
        assert_eq!(refused.finish(String::new()).unwrap_err().to_string(), "Claude declined to answer (cyber)");
        let mut cut = Message { started: true, stopped: true, ..Message::default() };
        cut.content = vec![json!({"type": "tool_use", "id": "t", "name": "n", "input": {}})];
        cut.stop_reason = Some("max_tokens".into());
        cut.unparsed = Some("Unable to parse".into());
        assert_eq!(cut.finish(String::new()).unwrap_err().to_string(), "Claude ran out of tokens in a tool call");
        assert!(Message::default().finish(String::new()).is_err());
    }

    #[test]
    fn a_call_cut_off_by_the_limit_says_which_tool_and_file_it_was_writing() {
        for closed in [true, false] {
            let mut message = Message::default();
            let mut events = vec![
                json!({"type": "message_start", "message": {"content": [], "usage": {"input_tokens": 9}}}),
                json!({"type": "content_block_start", "index": 0, "content_block": {"type": "tool_use", "id": "toolu_1", "name": "write_file", "input": {}}}),
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": "{\"path\": \"panel.js\", \"content\": \"export function App() {"}}),
            ];
            if closed {
                events.push(json!({"type": "content_block_stop", "index": 0}));
            }
            events.push(json!({"type": "message_delta", "delta": {"stop_reason": "max_tokens"}, "usage": {"output_tokens": 4096}}));
            events.push(json!({"type": "message_stop"}));
            for event in &events {
                message.apply(event).unwrap();
            }
            let error = message.finish(String::new()).unwrap_err();
            let cut = error.downcast_ref::<ToolCallCut>().expect("a typed cut");
            assert_eq!((cut.tool.as_str(), cut.path.as_deref()), ("write_file", Some("panel.js")), "closed: {closed}");
        }
    }

    #[test]
    fn a_request_may_ask_for_a_longer_answer_than_the_client_gives() {
        let settings = settings("http://127.0.0.1:9", true, Some("k"));
        let usual = LlmRequest { system: "s".into(), messages: ask("q"), ..LlmRequest::default() };
        assert_eq!(body_of(&settings, &usual, "claude-opus-5-5", false)["max_tokens"], json!(300));
        let longer = LlmRequest { max_tokens: Some(16_000), ..usual };
        assert_eq!(body_of(&settings, &longer, "claude-opus-5-5", false)["max_tokens"], json!(16_000));
    }

    /// Thinking whose earlier talk changed (fix 34 of docs/plans/continuous-talk-b9-fixes.md): the refusal is asked
    /// once more with that thinking left out, and the answer comes; another refusal is not.
    #[tokio::test]
    async fn asks_once_more_without_the_thinking_of_a_changed_talk() {
        for (refusal, asked) in [(OTHER_TALK, 2), ("prompt is too long", 1)] {
            let seen: Recorded = Arc::default();
            let kept = seen.clone();
            let app = axum::Router::new().route(
                "/v1/messages",
                post(move |headers: Headers, body: String| {
                    let kept = kept.clone();
                    async move {
                        let body: Value = serde_json::from_str(&body).unwrap();
                        let dropped = body["thinking"]["block_binding"]["prefix_mismatch_behavior"] == "drop_block";
                        kept.lock().unwrap().push((body, headers));
                        if dropped {
                            return ([(CONTENT_TYPE, "text/event-stream")], hello()).into_response();
                        }
                        let error = json!({"type": "error", "error": {"type": "invalid_request_error",
                            "message": format!("messages.3.content.0: Invalid `signature` in `thinking` block. {refusal}.")}});
                        (axum::http::StatusCode::BAD_REQUEST, error.to_string()).into_response()
                    }
                }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(listener, app).await });
            let model = Some("claude-sonnet-5-6".to_string());
            let llm = AnthropicLlm::new(settings(&url, true, Some("k")));
            let thought = AssistantTurn {
                native: Some(json!([{ "type": "thinking", "thinking": "…", "signature": "s" }])),
                ..AssistantTurn::default()
            };
            let messages = [ask("q"), vec![LlmMessage::Assistant(thought)], ask("more")].concat();
            let request = LlmRequest { messages, model, ..LlmRequest::default() };
            let answer = events(&llm, request.clone()).await;
            assert_eq!(answer.is_ok(), asked == 2, "{answer:?}");
            if asked == 2 {
                // Known of the model now: the next step asks so at once; one with no thinking goes as ever (fix 39).
                events(&llm, request.clone()).await.unwrap();
                assert_eq!(seen.lock().unwrap().len(), 3, "no second refusal");
                events(&llm, LlmRequest { messages: ask("q"), ..request }).await.unwrap();
                assert!(seen.lock().unwrap()[3].0.get("thinking").is_none());
            }
            let seen = seen.lock().unwrap();
            assert!(asked == 2 || seen.len() == 1, "another refusal is not asked again");
            assert!(seen[0].0.get("thinking").is_none(), "nothing asked of it before the refusal");
            if let Some((_, headers)) = seen.get(1) {
                assert_eq!(headers["anthropic-beta"], format!("{FALLBACK_BETA},{BINDING_BETA}"));
            }
        }
    }

    #[tokio::test]
    async fn retries_once_after_what_the_api_asks_and_stops_when_cancelled() {
        let attempts = Arc::new(Mutex::new(0));
        let counted = attempts.clone();
        let app = axum::Router::new().route(
            "/v1/messages",
            post(move || {
                let counted = counted.clone();
                async move {
                    *counted.lock().unwrap() += 1;
                    (axum::http::StatusCode::SERVICE_UNAVAILABLE, [("retry-after-ms", "10")], r#"{"type":"error"}"#)
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let llm = AnthropicLlm::new(settings(&url, true, Some("k")));
        let error = events(&llm, LlmRequest { messages: ask("q"), ..LlmRequest::default() }).await.unwrap_err();
        assert_eq!(*attempts.lock().unwrap(), 2, "one retry");
        assert!(error.to_string().starts_with("Anthropic API 503: 503 "), "{error}");

        let cancel = CancellationToken::new();
        cancel.cancel();
        let out: Vec<_> =
            llm.stream(LlmRequest { messages: ask("q"), ..LlmRequest::default() }, cancel).collect().await;
        assert_eq!(out.len(), 1);
        assert!(out[0].as_ref().unwrap_err().to_string().contains("aborted"));
        let mut headers = HeaderMap::new();
        headers.insert("retry-after", HeaderValue::from_static("2"));
        assert_eq!(retry_after(&headers), Some(Duration::from_secs(2)));
        headers.insert("retry-after", HeaderValue::from_static("0"));
        assert_eq!(retry_after(&headers), None);
        assert!(
            default_retry_delay(0) <= Duration::from_millis(500)
                && default_retry_delay(0) >= Duration::from_millis(375)
        );
    }

    #[test]
    fn joins_the_path_to_the_base_as_the_sdk_did() {
        assert_eq!(messages_url("https://api.anthropic.com"), "https://api.anthropic.com/v1/messages");
        assert_eq!(messages_url("http://proxy:8080/"), "http://proxy:8080/v1/messages");
        let to_tool = to_param(&LlmMessage::Assistant(AssistantTurn {
            content: "Ищу.".into(),
            tool_calls: vec![ToolCall {
                id: "t".into(),
                name: "n".into(),
                input: Map::new(),
                error: None,
                written: None,
            }],
            ..AssistantTurn::default()
        }));
        assert_eq!(
            to_tool,
            json!({"role": "assistant", "content": [{"type": "text", "text": "Ищу."}, {"type": "tool_use", "id": "t", "name": "n", "input": {}}]})
        );
    }

    #[test]
    fn a_message_with_pictures_goes_as_image_blocks_then_its_words() {
        let picture = crate::dialog::llm::LlmPicture::jpeg(vec![1, 2, 3]);
        let message = LlmMessage::UserPictures { text: "Что тут?".into(), pictures: vec![picture] };
        assert_eq!(
            to_param(&message),
            json!({ "role": "user", "content": [
                { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": "AQID" } },
                { "type": "text", "text": "Что тут?" }
            ] })
        );
    }

    #[test]
    fn a_picture_comes_only_from_a_data_address_of_a_type_models_take() {
        use crate::dialog::llm::LlmPicture;
        let png = LlmPicture::from_data_url("data:image/png;base64,AQID").unwrap();
        assert_eq!((png.media_type.as_str(), png.bytes.as_slice()), ("image/png", &[1u8, 2, 3][..]));
        assert_eq!(png.data_url(), "data:image/png;base64,AQID");
        assert!(LlmPicture::from_data_url("https://example.com/a.png").is_none());
        assert!(LlmPicture::from_data_url("data:image/svg+xml;base64,AQID").is_none());
        assert!(LlmPicture::from_data_url("data:image/png;base64,").is_none());
    }

    #[test]
    fn a_tools_pictures_go_inside_its_result_after_the_words() {
        let picture = crate::dialog::llm::LlmPicture::jpeg(vec![1, 2, 3]);
        let result = ToolResult {
            id: "a".into(),
            content: "[picture g-1]".into(),
            pictures: vec![picture],
            ..Default::default()
        };
        let sent = to_param(&LlmMessage::Tool(vec![result]));
        assert_eq!(
            sent["content"][0]["content"],
            json!([
                { "type": "text", "text": "[picture g-1]" },
                { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": "AQID" } }
            ])
        );
    }
}
