//! OpenAI's `POST /responses` with `stream: true`: what the ChatGPT plan takes through «Sign in with ChatGPT»
//! (src/oauth, docs/plans/provider-sign-in.md). The plan's rules: `store: false`, so every request carries the whole
//! conversation in `input` (no `previous_response_id`); no temperature and no output limit; the instructions in
//! `instructions` (a system message is refused); functions grouped in a namespace, and a call comes back — and goes
//! back — with it. The plan's limit can fail a response after it began (`response.failed`): the station says so in
//! words, and the provider's card shows it.
//!
//! OpenAI's own key asks the newer models here too (openai_by_model.rs), by the API's plain rules: functions as they
//! are, an output limit, and how much to think; its refusals are said as the chat client says them.

use anyhow::anyhow;
use futures::StreamExt;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::describe_http_error as describe;
use super::llm_client::{
    describe_models, interrupted, AssistantTurn, LlmClient, LlmEvent, LlmMessage, LlmRequest, LlmSettings, LlmStream,
    LlmUsage, SpokenFailure, ToolCall, ToolCallCut, ToolChoice,
};
use super::openai_chat::{aborted, head, parse_arguments, request_headers, starts_with_error, OPENAI_BASE_URL};
use super::sse::{Lines, SseDecoder};
use crate::dialog::generator::{generate, Yielder};
use crate::utils::http::client;

/// The namespace our functions travel in: the plan takes functions only grouped.
pub const NAMESPACE: &str = "duowave";

/// The instructions of a request that has none. OpenAI's own API may be asked without the field, but whether the plan's
/// service may is not known: it takes the instructions in this field alone, so it always gets it with words.
const NO_INSTRUCTIONS: &str = "Answer the message.";

/// Said when the plan's limit is reached.
fn limit_phrase() -> String {
    format!(
        "{} {}",
        crate::tr!(services::title_subscription_limit, title = "ChatGPT"),
        crate::tr!(services::choose_another_model)
    )
}

/// Said when ChatGPT does not take the sign-in any more.
fn sign_in_phrase() -> String {
    crate::tr!(services::with_refused_signin, with = "ChatGPT")
}

pub struct OpenAiResponsesLlm {
    settings: LlmSettings,
    base_url: String,
    description: String,
}

impl OpenAiResponsesLlm {
    pub fn new(settings: LlmSettings) -> OpenAiResponsesLlm {
        let base_url = settings.base_url.as_deref().unwrap_or(OPENAI_BASE_URL).trim_end_matches('/').to_string();
        let description = format!("{} via {base_url}/responses", describe_models(&settings.models));
        OpenAiResponsesLlm { settings, base_url, description }
    }
}

impl LlmClient for OpenAiResponsesLlm {
    fn description(&self) -> String {
        self.description.clone()
    }

    fn tools(&self) -> bool {
        true
    }

    fn stream(&self, request: LlmRequest, cancel: CancellationToken) -> LlmStream {
        let settings = self.settings.clone();
        let url = format!("{}/responses", self.base_url);
        generate(move |y| async move {
            let limits = settings.limits.clone();
            let result = match super::llm_client::claim(limits.as_ref()) {
                Ok(_) => run(&settings, &url, &request, &cancel, &y).await,
                Err(paused) => Err(paused),
            };
            super::llm_client::settle(limits.as_ref(), &result);
            if let Err(error) = result {
                y.send(Err(error)).await;
            }
        })
    }
}

/// Whether this is the ChatGPT plan: its access is a sign-in, a key of one's own has none.
fn by_plan(settings: &LlmSettings) -> bool {
    settings.access.is_some()
}

/// A turn as input items: the user's text, the model's text and calls (with their namespace at the plan), the calls'
/// results.
fn to_input(message: &LlmMessage, plan: bool) -> Vec<Value> {
    match message {
        LlmMessage::User(text) => vec![json!({"role": "user", "content": text})],
        LlmMessage::UserPictures { text, pictures } => {
            let mut content: Vec<Value> = pictures
                .iter()
                .map(|picture| json!({"type": "input_image", "image_url": picture.data_url()}))
                .collect();
            if !text.is_empty() {
                content.push(json!({"type": "input_text", "text": text}));
            }
            vec![json!({"role": "user", "content": content})]
        }
        LlmMessage::Assistant(turn) => {
            let mut items = Vec::new();
            if !turn.content.is_empty() {
                items.push(json!({"role": "assistant", "content": turn.content}));
            }
            for call in &turn.tool_calls {
                let arguments = serde_json::to_string(&call.input).unwrap_or_else(|_| "{}".into());
                let mut item =
                    json!({"type": "function_call", "call_id": call.id, "name": call.name, "arguments": arguments});
                if plan {
                    item["namespace"] = json!(NAMESPACE);
                }
                items.push(item);
            }
            items
        }
        LlmMessage::Tool(results) => results
            .iter()
            .map(|result| {
                // The format has no error flag: the text says it.
                let output = if result.is_error && !starts_with_error(&result.content) {
                    format!("error: {}", result.content)
                } else {
                    result.content.clone()
                };
                if result.pictures.is_empty() {
                    return json!({"type": "function_call_output", "call_id": result.id, "output": output});
                }
                let mut parts = vec![json!({"type": "input_text", "text": output})];
                let pictures = result.pictures.iter();
                parts.extend(pictures.map(|picture| json!({"type": "input_image", "image_url": picture.data_url()})));
                json!({"type": "function_call_output", "call_id": result.id, "output": parts})
            })
            .collect(),
    }
}

/// The request's body by the plan's rules, or by the API's own with a key.
fn body_of(settings: &LlmSettings, request: &LlmRequest) -> Value {
    let instructions = request.instructions_as_one().unwrap_or_else(|| NO_INSTRUCTIONS.into());
    let model = request.model.clone().filter(|model| !model.is_empty()).unwrap_or_else(|| settings.model.clone());
    let plan = by_plan(settings);
    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("instructions".into(), json!(instructions));
    let input = request.messages.iter().flat_map(|message| to_input(message, plan)).collect();
    body.insert("input".into(), Value::Array(input));
    if !plan {
        // A turn before this one spent its whole answer on thinking: this one thinks less.
        let effort = if request.think_less { "low" } else { settings.effort.as_str() };
        body.insert("reasoning".into(), json!({ "effort": effort }));
        body.insert("max_output_tokens".into(), json!(request.max_tokens.unwrap_or(settings.max_tokens)));
    }
    if !request.tools.is_empty() {
        let functions: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({"type": "function", "name": tool.name, "description": tool.description, "parameters": tool.parameters})
            })
            .collect();
        let tools = if plan {
            json!([{
                "type": "namespace",
                "name": NAMESPACE,
                "description": "DuoWave: the station's commands, lookups and the connected services.",
                "tools": functions,
            }])
        } else {
            Value::Array(functions)
        };
        body.insert("tools".into(), tools);
        if request.tool_choice == ToolChoice::None {
            body.insert("tool_choice".into(), json!("none"));
        }
    }
    body.insert("store".into(), json!(false));
    body.insert("stream".into(), json!(true));
    Value::Object(body)
}

/// A failure of the service as the owner can act on it: the plan's limit and a sign-in it does not take are said in
/// words; the rest is a plain error with the code (the service's own text, cut, goes to the log only).
fn failure(settings: &LlmSettings, status: Option<u16>, error: &Value) -> anyhow::Error {
    let code = error.get("code").and_then(Value::as_str).filter(|code| !code.is_empty()).unwrap_or("unknown_error");
    let message = error.get("message").and_then(Value::as_str).unwrap_or_default();
    let code_status = status;
    let status = status.map(|status| format!("HTTP {status}: ")).unwrap_or_default();
    let who = if by_plan(settings) { "ChatGPT" } else { "OpenAI" };
    let detail = if message.is_empty() {
        format!("{who}: {status}{code}")
    } else {
        format!("{who}: {status}{code}: {}", head(message, 200))
    };
    match code {
        "subscription_sharing_usage_limit_exceeded" => {
            if let Some(access) = &settings.access {
                access.0.limited();
            }
            // With the provider's limits: a pause, said with its time when the service told it (limits.rs).
            if let Some(cell) = &settings.limits {
                let body = json!({ "error": error }).to_string();
                let headers = reqwest::header::HeaderMap::new();
                let now = chrono::Utc::now();
                if let Some(limit) =
                    super::limits::limit_of(cell.words(), code_status.unwrap_or(429), &headers, &body, now)
                {
                    cell.refused(&limit);
                    return super::limits::failure(cell, &limit, code_status, code);
                }
            }
            anyhow::Error::new(SpokenFailure { phrase: limit_phrase(), detail, held: None })
        }
        "subscription_sharing_invalid_user" => {
            anyhow::Error::new(SpokenFailure { phrase: sign_in_phrase(), detail, held: None })
        }
        _ => anyhow!(detail),
    }
}

/// The error of an answer that is not a stream: `{"error": {...}}`, or `{"detail": "..."}` before one opens.
fn refused(settings: &LlmSettings, status: u16, text: &str) -> anyhow::Error {
    let body: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let error = match body.get("error") {
        Some(error @ Value::Object(_)) => error.clone(),
        _ => {
            json!({"code": format!("http_{status}"), "message": body.get("detail").and_then(Value::as_str).unwrap_or(text)})
        }
    };
    if status == 401 && error.get("code").and_then(Value::as_str).is_none_or(|code| code.starts_with("http_")) {
        return anyhow::Error::new(SpokenFailure {
            phrase: sign_in_phrase(),
            detail: format!("ChatGPT: HTTP 401: {}", head(text, 200)),
            held: None,
        });
    }
    failure(settings, Some(status), &error)
}

fn usage_of(usage: &Value) -> Option<LlmUsage> {
    let count = |name: &str| usage.get(name).and_then(Value::as_u64);
    Some(LlmUsage {
        input: count("input_tokens")?,
        output: count("output_tokens").unwrap_or(0),
        cache_read: usage
            .get("input_tokens_details")
            .and_then(|details| details.get("cached_tokens"))
            .and_then(Value::as_u64),
        cache_write: None,
        charged: None,
    })
}

async fn run(
    settings: &LlmSettings,
    url: &str,
    request: &LlmRequest,
    cancel: &CancellationToken,
    y: &Yielder<anyhow::Result<LlmEvent>>,
) -> anyhow::Result<()> {
    let body = body_of(settings, request);
    let headers = tokio::select! {
        _ = cancel.cancelled() => return Err(aborted()),
        headers = request_headers(settings) => headers?,
    };
    if let Some(refused) = super::llm_client::egress_refusal(url) {
        return Err(refused);
    }
    let send = client().post(url).headers(headers).body(body.to_string()).send();
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(aborted()),
        response = send => response.map_err(|error| interrupted(format!("cannot reach {url}: {}", describe(&error))))?,
    };
    if !response.status().is_success() {
        let status = response.status().as_u16();
        let refused_headers = response.headers().clone();
        let text = tokio::select! {
            _ = cancel.cancelled() => return Err(aborted()),
            text = response.text() => text.unwrap_or_default(),
        };
        if by_plan(settings) {
            return Err(refused(settings, status, &text));
        }
        // With a key: a limit or a refused key in the words the chat client says, the rest as the service wrote it.
        let cell = settings.limits.as_ref();
        return Err(cell
            .and_then(|cell| super::llm_client::refusal(cell, status, &refused_headers, &text))
            .unwrap_or_else(|| anyhow!("HTTP {status}: {}", head(&text, 300))));
    }

    // Server-sent events, each a JSON object with its `type`; the answer is whole at `response.completed`.
    let mut chunks = response.bytes_stream();
    let mut lines = Lines::default();
    let mut decoder = SseDecoder::default();
    let mut text = String::new();
    let mut calls: Vec<ToolCall> = Vec::new();
    // Calls begun and not yet done: their item, name and arguments so far (an answer the limit cut names them).
    let mut begun: Vec<(String, String, String)> = Vec::new();
    let mut usage = None;
    let mut ended = false;
    let mut done = false;
    // The limit ended the answer before it called anything (`AssistantTurn::out_of_tokens`).
    let mut out_of_tokens = false;
    while !done && !ended {
        let chunk = tokio::select! {
            _ = cancel.cancelled() => return Err(aborted()),
            chunk = chunks.next() => chunk,
        };
        let got: Vec<String> = match chunk {
            Some(Ok(bytes)) => lines.push(&bytes),
            Some(Err(error)) => return Err(interrupted(format!("the answer broke off: {}", describe(&error)))),
            None => {
                ended = true;
                // A last event without its blank line still counts.
                lines.finish().into_iter().chain([String::new()]).collect()
            }
        };
        for line in got {
            let Some(event) = decoder.line(&line) else { continue };
            if event.data.is_empty() || event.data == "[DONE]" {
                continue;
            }
            let data: Value =
                serde_json::from_str(&event.data).map_err(|error| anyhow!("a streamed event is not JSON: {error}"))?;
            let kind = data.get("type").and_then(Value::as_str).or(event.event.as_deref()).unwrap_or_default();
            match kind {
                "response.output_text.delta" => {
                    if let Some(delta) = data.get("delta").and_then(Value::as_str).filter(|delta| !delta.is_empty()) {
                        text.push_str(delta);
                        y.send(Ok(LlmEvent::Text(delta.to_string()))).await;
                    }
                }
                "response.output_item.added" => {
                    let item = &data["item"];
                    if item.get("type").and_then(Value::as_str) == Some("function_call") {
                        let field = |name: &str| item.get(name).and_then(Value::as_str).unwrap_or_default();
                        begun.push((field("id").to_string(), field("name").to_string(), String::new()));
                    }
                }
                "response.function_call_arguments.delta" => {
                    let item = data.get("item_id").and_then(Value::as_str).unwrap_or_default();
                    let delta = data.get("delta").and_then(Value::as_str).unwrap_or_default();
                    if let Some((_, _, arguments)) = begun.iter_mut().find(|(id, _, _)| id == item) {
                        arguments.push_str(delta);
                    }
                }
                "response.output_item.done" => {
                    let item = &data["item"];
                    if item.get("type").and_then(Value::as_str) == Some("function_call") {
                        let field = |name: &str| item.get(name).and_then(Value::as_str).unwrap_or_default();
                        begun.retain(|(id, _, _)| id != field("id"));
                        let id = Some(field("call_id")).filter(|id| !id.is_empty()).unwrap_or(field("id"));
                        let (input, error) = parse_arguments(field("arguments"));
                        let written = error.is_some().then(|| field("arguments").to_string());
                        let (id, name) = (id.to_string(), field("name").to_string());
                        calls.push(ToolCall { id, name, input, error, written });
                    }
                }
                "response.completed" => {
                    usage = data.get("response").and_then(|response| response.get("usage")).and_then(usage_of);
                    done = true;
                }
                "response.incomplete" => {
                    let reason = data.pointer("/response/incomplete_details/reason").and_then(Value::as_str);
                    tracing::warn!(target: "dialog", "the service ended the answer early: {}", reason.unwrap_or("no reason"));
                    // The limit cut a call short: it is not run.
                    if let (Some("max_output_tokens"), Some((_, name, arguments))) = (reason, begun.last()) {
                        return Err(anyhow::Error::new(ToolCallCut::new("the model", name, arguments)));
                    }
                    out_of_tokens = reason == Some("max_output_tokens");
                    done = true;
                }
                "response.failed" => {
                    let error = data.pointer("/response/error").cloned().unwrap_or(Value::Null);
                    return Err(failure(settings, None, &error));
                }
                "error" => {
                    let error = match data.get("error") {
                        Some(error @ Value::Object(_)) => error.clone(),
                        _ => data.clone(),
                    };
                    return Err(failure(settings, None, &error));
                }
                _ => {}
            }
        }
    }
    if !done {
        return Err(interrupted("the answer broke off before it was complete"));
    }
    if let Some(access) = &settings.access {
        access.0.ok();
    }
    for call in &calls {
        y.send(Ok(LlmEvent::Tool(call.clone()))).await;
    }
    y.send(Ok(LlmEvent::Turn(AssistantTurn { content: text, tool_calls: calls, native: None, usage, out_of_tokens })))
        .await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use axum::extract::State;
    use axum::http::{HeaderMap as Headers, StatusCode};
    use axum::response::IntoResponse;
    use axum::routing::post;
    use futures::future::BoxFuture;
    use reqwest::header::CONTENT_TYPE;

    use super::*;

    const LIMIT: &str = "Лимит подписки ChatGPT закончился. Выберите в пульте другую модель или подождите.";
    const SIGN_IN: &str = "ChatGPT не принял вход. Войдите снова в пульте, в «Мышлении».";
    use crate::config::{DialogProvider, ModelPair};
    use crate::dialog::llm::{Access, AccessSource, LlmApi, LlmTool, ToolResult};

    #[derive(Clone, Default)]
    struct Stub {
        requests: Arc<Mutex<Vec<(Value, Headers)>>>,
        /// What the next answer streams, or (status, body) for a refusal.
        events: Arc<Mutex<Vec<Value>>>,
        refusal: Arc<Mutex<Option<(u16, String)>>>,
    }

    async fn responses(State(stub): State<Stub>, headers: Headers, body: String) -> axum::response::Response {
        stub.requests.lock().unwrap().push((serde_json::from_str(&body).unwrap(), headers));
        if let Some((status, body)) = stub.refusal.lock().unwrap().clone() {
            return (StatusCode::from_u16(status).unwrap(), body).into_response();
        }
        let mut out = String::new();
        for event in stub.events.lock().unwrap().iter() {
            out.push_str(&format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap()));
        }
        ([(CONTENT_TYPE, "text/event-stream")], out).into_response()
    }

    async fn stub() -> (Stub, String) {
        let stub = Stub::default();
        let app = axum::Router::new().route("/v1/responses", post(responses)).with_state(stub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (stub, url)
    }

    /// A sign-in's access: a fixed token, and what the client told it.
    #[derive(Default)]
    struct Signed {
        asked: AtomicUsize,
        limited: AtomicUsize,
        ok: AtomicUsize,
    }

    impl AccessSource for Signed {
        fn bearer(&self) -> BoxFuture<'_, anyhow::Result<String>> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok("plan-access-token".to_string()) })
        }
        fn ok(&self) {
            self.ok.fetch_add(1, Ordering::SeqCst);
        }
        fn limited(&self) {
            self.limited.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn settings(url: &str, access: Arc<Signed>) -> LlmSettings {
        LlmSettings {
            provider: DialogProvider::OpenAi,
            model: "gpt-plan".into(),
            models: ModelPair { fast: "gpt-plan".into(), smart: "gpt-plan".into() },
            base_url: Some(url.into()),
            api_key: None,
            max_tokens: 300,
            effort: "low".into(),
            explicit: true,
            headers: BTreeMap::new(),
            tokens_field: Default::default(),
            reasoning_effort: false,
            access: Some(Access(access)),
            api: LlmApi::Responses,
            limits: None,
        }
    }

    fn tool() -> LlmTool {
        LlmTool {
            name: "set_volume".into(),
            description: "Громкость".into(),
            parameters: json!({"type": "object", "properties": {"level": {"type": "integer"}}}),
        }
    }

    async fn events(llm: &OpenAiResponsesLlm, request: LlmRequest) -> anyhow::Result<Vec<LlmEvent>> {
        llm.stream(request, CancellationToken::new()).collect::<Vec<_>>().await.into_iter().collect()
    }

    /// The plan's service takes the instructions in their own field alone: it never goes empty.
    #[test]
    fn the_instructions_are_never_empty() {
        let of = |system: &str, tail: Option<&str>| {
            let request =
                LlmRequest { system: system.into(), system_tail: tail.map(str::to_string), ..LlmRequest::default() };
            body_of(&settings("http://127.0.0.1:1", Arc::new(Signed::default())), &request)["instructions"].clone()
        };
        assert_eq!(of("", None), json!(NO_INSTRUCTIONS));
        assert_eq!(of(" ", Some("")), json!(NO_INSTRUCTIONS));
        assert_eq!(of("", Some("Сейчас 10:00.")), json!("Сейчас 10:00."));
        assert_eq!(of("Ты Алиса.", Some("Сейчас 10:00.")), json!("Ты Алиса.\n\nСейчас 10:00."));
    }

    #[tokio::test]
    async fn a_call_the_plans_limit_cut_short_is_not_run_and_says_its_file() {
        let (stub, url) = stub().await;
        *stub.events.lock().unwrap() = vec![
            json!({"type": "response.output_item.added", "item": {"type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "write_file", "arguments": ""}}),
            json!({"type": "response.function_call_arguments.delta", "item_id": "fc_1", "delta": "{\"path\": \"panel.js\", "}),
            json!({"type": "response.function_call_arguments.delta", "item_id": "fc_1", "delta": "\"content\": \"export"}),
            json!({"type": "response.incomplete", "response": {"incomplete_details": {"reason": "max_output_tokens"}}}),
        ];
        let llm = OpenAiResponsesLlm::new(settings(&url, Arc::new(Signed::default())));
        let request = LlmRequest { system: "s".into(), tools: vec![tool()], ..LlmRequest::default() };
        let error = events(&llm, request).await.unwrap_err();
        let cut = error.downcast_ref::<ToolCallCut>().expect("a typed cut");
        assert_eq!((cut.tool.as_str(), cut.path.as_deref()), ("write_file", Some("panel.js")));
    }

    #[tokio::test]
    async fn asks_by_the_plans_rules_and_streams_the_text_then_the_namespaced_call() {
        let (stub, url) = stub().await;
        *stub.events.lock().unwrap() = vec![
            json!({"type": "response.created", "response": {"id": "resp_1"}}),
            json!({"type": "response.output_text.delta", "delta": "Сейчас "}),
            json!({"type": "response.output_text.delta", "delta": "сделаю."}),
            json!({"type": "response.output_item.done", "item": {"type": "function_call", "id": "fc_1", "call_id": "call_7", "namespace": "duowave", "name": "set_volume", "arguments": "{\"level\":5}"}}),
            json!({"type": "response.completed", "response": {"usage": {"input_tokens": 120, "output_tokens": 9, "input_tokens_details": {"cached_tokens": 100}}}}),
        ];
        let access = Arc::new(Signed::default());
        let llm = OpenAiResponsesLlm::new(settings(&url, access.clone()));
        assert!(llm.description().ends_with("/v1/responses"), "{}", llm.description());
        let earlier = AssistantTurn {
            content: "Смотрю.".into(),
            tool_calls: vec![ToolCall {
                id: "call_1".into(),
                name: "set_volume".into(),
                input: Map::new(),
                error: None,
                written: None,
            }],
            native: None,
            usage: None,
            out_of_tokens: false,
        };
        let request = LlmRequest {
            system: "Ты Алиса.".into(),
            system_tail: Some("Сейчас 10:00.".into()),
            messages: vec![
                LlmMessage::User("Громче".into()),
                LlmMessage::Assistant(earlier),
                LlmMessage::Tool(vec![ToolResult {
                    id: "call_1".into(),
                    content: "нет колонки".into(),
                    is_error: true,
                    ..ToolResult::default()
                }]),
            ],
            model: Some("gpt-plan-mini".into()),
            tools: vec![tool()],
            tool_choice: ToolChoice::Auto,
            max_tokens: None,
            think_less: false,
            cache_history: false,
            deferred: Vec::new(),
            tool_search: false,
            mark: None,
        };
        let got = events(&llm, request).await.unwrap();
        assert_eq!(got[0], LlmEvent::Text("Сейчас ".into()));
        assert_eq!(got[1], LlmEvent::Text("сделаю.".into()));
        let mut level = Map::new();
        level.insert("level".into(), json!(5));
        let call =
            ToolCall { id: "call_7".into(), name: "set_volume".into(), input: level, error: None, written: None };
        assert_eq!(got[2], LlmEvent::Tool(call.clone()));
        let LlmEvent::Turn(turn) = &got[3] else { panic!("{got:?}") };
        assert_eq!((turn.content.as_str(), turn.tool_calls.clone()), ("Сейчас сделаю.", vec![call]));
        assert_eq!(
            turn.usage,
            Some(LlmUsage { input: 120, output: 9, cache_read: Some(100), cache_write: None, charged: None })
        );
        assert_eq!((access.asked.load(Ordering::SeqCst), access.ok.load(Ordering::SeqCst)), (1, 1));

        let (body, headers) = stub.requests.lock().unwrap()[0].clone();
        assert_eq!(headers["authorization"], "Bearer plan-access-token");
        assert_eq!(body["model"], json!("gpt-plan-mini"));
        assert_eq!(body["instructions"], json!("Ты Алиса.\n\nСейчас 10:00."));
        assert_eq!((body["store"].clone(), body["stream"].clone()), (json!(false), json!(true)));
        for absent in ["max_output_tokens", "temperature", "previous_response_id", "tool_choice"] {
            assert!(body.get(absent).is_none(), "{absent}: {body}");
        }
        assert_eq!(
            body["input"],
            json!([
                {"role": "user", "content": "Громче"},
                {"role": "assistant", "content": "Смотрю."},
                {"type": "function_call", "call_id": "call_1", "name": "set_volume", "namespace": "duowave", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "error: нет колонки"},
            ])
        );
        assert_eq!(body["tools"][0]["type"], json!("namespace"));
        assert_eq!(body["tools"][0]["name"], json!("duowave"));
        assert_eq!(body["tools"][0]["tools"][0]["name"], json!("set_volume"));
        assert_eq!(body["tools"][0]["tools"][0]["type"], json!("function"));
    }

    /// With a key of one's own the same API is asked by its plain rules: functions as they are, a limit, the effort; a
    /// refusal is no word on ChatGPT's sign-in.
    #[tokio::test]
    async fn a_key_asks_by_the_apis_plain_rules() {
        let (stub, url) = stub().await;
        *stub.events.lock().unwrap() = vec![json!({"type": "response.completed", "response": {"id": "resp_3"}})];
        let own = LlmSettings {
            access: None,
            api_key: Some("sk-test-own-0001".into()),
            effort: "medium".into(),
            max_tokens: 700,
            ..settings(&url, Arc::new(Signed::default()))
        };
        let llm = OpenAiResponsesLlm::new(own);
        let mut input = Map::new();
        input.insert("level".into(), json!(3));
        let call = ToolCall { id: "call_1".into(), name: "set_volume".into(), input, error: None, written: None };
        let request = LlmRequest {
            messages: vec![
                LlmMessage::User("Громче".into()),
                LlmMessage::Assistant(AssistantTurn { tool_calls: vec![call], ..AssistantTurn::default() }),
            ],
            tools: vec![tool()],
            ..LlmRequest::default()
        };
        events(&llm, request.clone()).await.unwrap();
        events(&llm, LlmRequest { think_less: true, max_tokens: Some(4000), ..request.clone() }).await.unwrap();
        let sent = stub.requests.lock().unwrap().clone();
        assert_eq!(sent[0].1["authorization"], "Bearer sk-test-own-0001");
        assert_eq!(
            (&sent[0].0["max_output_tokens"], &sent[0].0["reasoning"]),
            (&json!(700), &json!({"effort": "medium"}))
        );
        assert_eq!(
            (&sent[1].0["max_output_tokens"], &sent[1].0["reasoning"]),
            (&json!(4000), &json!({"effort": "low"}))
        );
        assert_eq!(
            (&sent[0].0["tools"][0]["type"], &sent[0].0["tools"][0]["name"]),
            (&json!("function"), &json!("set_volume"))
        );
        assert!(sent[0].0["input"][1].get("namespace").is_none(), "{}", sent[0].0);
        *stub.refusal.lock().unwrap() = Some((401, json!({"error": {"message": "Incorrect API key"}}).to_string()));
        let error = events(&llm, request).await.unwrap_err();
        assert!(error.to_string().contains("HTTP 401") && !error.to_string().contains("ChatGPT"), "{error}");
    }

    #[tokio::test]
    async fn the_plans_limit_is_said_in_words_and_noted_for_the_card() {
        let (stub, url) = stub().await;
        *stub.events.lock().unwrap() = vec![
            json!({"type": "response.created", "response": {"id": "resp_2"}}),
            json!({"type": "response.failed", "response": {"error": {"code": "subscription_sharing_usage_limit_exceeded", "message": "Usage limit reached"}}}),
        ];
        let access = Arc::new(Signed::default());
        let llm = OpenAiResponsesLlm::new(settings(&url, access.clone()));
        let request = LlmRequest { messages: vec![LlmMessage::User("Привет".into())], ..LlmRequest::default() };
        let error = events(&llm, request.clone()).await.unwrap_err();
        let spoken = error.downcast_ref::<SpokenFailure>().expect("said in words");
        assert_eq!(spoken.phrase, LIMIT);
        assert!(spoken.detail.contains("subscription_sharing_usage_limit_exceeded"), "{}", spoken.detail);
        assert_eq!((access.limited.load(Ordering::SeqCst), access.ok.load(Ordering::SeqCst)), (1, 0));

        // Before a stream opens: the same code in the body of a 429, and a 401 that asks for a new sign-in.
        *stub.refusal.lock().unwrap() =
            Some((429, json!({"error": {"code": "subscription_sharing_usage_limit_exceeded"}}).to_string()));
        let error = events(&llm, request.clone()).await.unwrap_err();
        assert_eq!(error.downcast_ref::<SpokenFailure>().map(|f| f.phrase.as_str()), Some(LIMIT));
        *stub.refusal.lock().unwrap() = Some((401, r#"{"detail":"Unauthorized"}"#.into()));
        let error = events(&llm, request.clone()).await.unwrap_err();
        assert_eq!(error.downcast_ref::<SpokenFailure>().map(|f| f.phrase.as_str()), Some(SIGN_IN));
        *stub.refusal.lock().unwrap() = Some((
            400,
            json!({"error": {"code": "subscription_sharing_unsupported_capability", "param": "tools"}}).to_string(),
        ));
        let error = events(&llm, request).await.unwrap_err();
        assert!(error.downcast_ref::<SpokenFailure>().is_none());
        assert!(error.to_string().contains("subscription_sharing_unsupported_capability"), "{error}");
    }

    #[tokio::test]
    async fn an_answer_cut_before_completed_fails_and_the_last_round_asks_for_words() {
        let (stub, url) = stub().await;
        *stub.events.lock().unwrap() = vec![json!({"type": "response.output_text.delta", "delta": "Обры"})];
        let llm = OpenAiResponsesLlm::new(settings(&url, Arc::new(Signed::default())));
        let request = LlmRequest {
            messages: vec![LlmMessage::User("Привет".into())],
            tools: vec![tool()],
            tool_choice: ToolChoice::None,
            ..LlmRequest::default()
        };
        let error = events(&llm, request).await.unwrap_err();
        assert!(error.to_string().contains("broke off"), "{error}");
        assert_eq!(stub.requests.lock().unwrap()[0].0["tool_choice"], json!("none"));
    }

    #[test]
    fn a_message_with_pictures_goes_as_input_images_then_its_words() {
        let picture = crate::dialog::llm::LlmPicture::jpeg(vec![1, 2, 3]);
        let message = LlmMessage::UserPictures { text: String::new(), pictures: vec![picture] };
        assert_eq!(
            super::to_input(&message, true),
            vec![serde_json::json!({ "role": "user", "content": [
                { "type": "input_image", "image_url": "data:image/jpeg;base64,AQID" }
            ] })],
            "no empty words"
        );
    }

    #[test]
    fn a_tools_pictures_go_in_its_output_after_the_words() {
        let picture = crate::dialog::llm::LlmPicture::jpeg(vec![1, 2, 3]);
        let result = crate::dialog::llm::ToolResult {
            id: "a".into(),
            content: "[picture g-1]".into(),
            pictures: vec![picture],
            ..Default::default()
        };
        assert_eq!(
            super::to_input(&LlmMessage::Tool(vec![result]), true),
            vec![serde_json::json!({ "type": "function_call_output", "call_id": "a", "output": [
                { "type": "input_text", "text": "[picture g-1]" },
                { "type": "input_image", "image_url": "data:image/jpeg;base64,AQID" }
            ] })]
        );
    }
}
