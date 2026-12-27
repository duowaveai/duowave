//! Decision models (docs/plans/sense-decision-models.md, stage А1): a state and closed questions in, a probability for
//! each answer out. Such a model writes no text, so the operation is not a chat, and a provider that has such models
//! speaks one of two dialects:
//!
//! - **`systemone`**: `POST {base}/systemone`, TypeSafe's and Ollama's own. Confirmed by live answers on 24.12.2026.
//! - **`decisions`**: `POST {base}/decisions`, OpenRouter's. Built from its documentation of 24.12.2026 and never asked
//!   live: where the pages are silent, this dialect takes the careful side (an option always has a description, an
//!   answer with no probabilities does not read).
//!
//! Both take the same three parts: `model`, `state`, and `questions` by name. What is kept the same for both:
//!
//! - **The order is a part of the question.** The service's own pages warn that the order of the options can change
//!   an answer, so the body is written by hand: a JSON map here keeps its keys sorted, not as they were put.
//! - **The probabilities are read, never `confidence`:** that number means different things for 2 options and for 13.
//! - **An answer that does not read is left out,** not guessed: one without `probabilities`, a refusal. The caller
//!   sees a question with no answer and passes it on.
//! - **Nothing is tried twice here.** A question of «Чутьё» lives for a second or two: the cascade passes it on, and
//!   the provider's own limits (limits.rs) pause it as they pause its chat.
//!
//! The connection, the key or the sign-in, the headers and the limits are the provider's own (`LlmSettings`).

use std::time::{Duration, Instant};

use anyhow::{anyhow, bail};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::describe_http_error as describe;
use super::llm_client::{interrupted, LlmSettings, SpokenFailure};
use super::openai_chat::{aborted, head, request_headers, OPENAI_BASE_URL};
use crate::utils::http::client;

/// A request waits for its answer at most this long. The cascade of «Чутьё» cuts sooner; a check has no cascade.
pub const DECIDE_TIMEOUT: Duration = Duration::from_secs(10);
/// A provider's list of decision models waits at most this long.
const LIST_TIMEOUT: Duration = Duration::from_secs(15);

/// The answers of a question with no options: a yes or no.
pub const YES: &str = "yes";
pub const NO: &str = "no";

/// Which way a provider is asked to decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dialect {
    /// `POST {base}/systemone`: TypeSafe, Ollama.
    Systemone,
    /// `POST {base}/decisions`: OpenRouter.
    Decisions,
}

impl Dialect {
    /// The path after the provider's base address.
    pub fn path(self) -> &'static str {
        match self {
            Dialect::Systemone => "systemone",
            Dialect::Decisions => "decisions",
        }
    }
}

/// A state and closed questions.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub model: String,
    /// The state's parts by name, in the order the model reads them.
    pub state: Vec<(String, Value)>,
    pub questions: Vec<Asked>,
}

/// One closed question: its name, its words, and its options in the kind's own order, each with what it means where
/// that is known. No options: a yes or no, answered as `yes` and `no`.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub id: String,
    pub ask: String,
    pub options: Vec<(String, Option<String>)>,
}

impl Asked {
    /// A question whose options are read by their names alone.
    pub fn named(id: &str, ask: &str, options: &[String]) -> Asked {
        Asked { id: id.into(), ask: ask.into(), options: options.iter().map(|option| (option.clone(), None)).collect() }
    }
}

/// A probability for each option of a question, in the question's own order.
pub type Probabilities = Vec<(String, f32)>;

/// What a decision model answered: for each question that reads, a probability for each option. `model`: the version
/// that answered. `ms`: measured by us. `cached`: the tokens the service kept from the request before, when it says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Decided {
    pub answers: Vec<(String, Probabilities)>,
    pub model: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cached: Option<u64>,
    pub ms: u64,
}

impl Decided {
    /// A question's probabilities; none: its answer did not read.
    pub fn of(&self, id: &str) -> Option<&Probabilities> {
        self.answers.iter().find(|(name, _)| name == id).map(|(_, probabilities)| probabilities)
    }
}

/// A provider's decision models, asked.
#[async_trait]
pub trait DecisionClient: Send + Sync {
    /// A state and closed questions in, a probability for each answer out.
    async fn decide(&self, request: Decision, cancel: CancellationToken) -> anyhow::Result<Decided>;
}

/// A provider asked in one of the two dialects, with its own key, headers and limits.
pub struct DecisionApi {
    settings: LlmSettings,
    base_url: String,
    dialect: Dialect,
}

impl DecisionApi {
    pub fn new(settings: LlmSettings, dialect: Dialect) -> DecisionApi {
        let base_url = base_of(&settings);
        DecisionApi { settings, base_url, dialect }
    }

    /// Where it is asked.
    pub fn url(&self) -> String {
        format!("{}/{}", self.base_url, self.dialect.path())
    }

    async fn run(&self, request: &Decision, cancel: &CancellationToken) -> anyhow::Result<Decided> {
        let url = self.url();
        let headers = request_headers(&self.settings).await?;
        if let Some(refused) = super::llm_client::egress_refusal(&url) {
            return Err(refused);
        }
        let started = Instant::now();
        let send = client().post(&url).headers(headers).body(body_of(self.dialect, request)).timeout(DECIDE_TIMEOUT);
        let response = tokio::select! {
            _ = cancel.cancelled() => return Err(aborted()),
            response = send.send() => response.map_err(|error| unreached(&url, &error))?,
        };
        if let Some(cell) = &self.settings.limits {
            cell.quota_seen(response.headers());
        }
        let status = response.status().as_u16();
        let refused_headers = response.headers().clone();
        let text = tokio::select! {
            _ = cancel.cancelled() => return Err(aborted()),
            text = response.text() => text.map_err(|error| unreached(&url, &error))?,
        };
        if !(200..300).contains(&status) {
            if let Some(cell) = &self.settings.limits {
                if let Some(refused) = super::llm_client::refusal(cell, status, &refused_headers, &text) {
                    return Err(refused);
                }
            }
            bail!("HTTP {status}: {}", head(&text, 300));
        }
        let answer: Value =
            serde_json::from_str(&text).map_err(|_| anyhow!("the answer is not JSON: {}", head(&text, 200)))?;
        let mut decided = read(request, &answer);
        decided.ms = started.elapsed().as_millis() as u64;
        Ok(decided)
    }
}

#[async_trait]
impl DecisionClient for DecisionApi {
    async fn decide(&self, request: Decision, cancel: CancellationToken) -> anyhow::Result<Decided> {
        let limits = self.settings.limits.as_ref();
        let result = match super::llm_client::claim(limits) {
            Ok(_) => self.run(&request, &cancel).await,
            Err(paused) => Err(paused),
        };
        // An answer ends the provider's limit; a refusal was told its cell already (`refusal`).
        if let Some(cell) = limits {
            match &result {
                Ok(_) => cell.answered(),
                Err(error) if error.downcast_ref::<SpokenFailure>().is_some() => {}
                Err(_) => cell.failed(),
            }
        }
        result
    }
}

fn base_of(settings: &LlmSettings) -> String {
    settings.base_url.as_deref().unwrap_or(OPENAI_BASE_URL).trim_end_matches('/').to_string()
}

fn unreached(url: &str, error: &reqwest::Error) -> anyhow::Error {
    if error.is_timeout() {
        interrupted(format!("timeout: {url} did not answer in {} s", DECIDE_TIMEOUT.as_secs()))
    } else {
        interrupted(format!("cannot reach {url}: {}", describe(error)))
    }
}

/// A string as JSON writes it.
fn quoted(text: &str) -> String {
    Value::String(text.to_string()).to_string()
}

/// The request's body, written by hand so that the state's parts, the questions and each question's options stay in
/// the order given.
///
/// - `systemone`: an option with no description is `null`, read by its name alone (the layout measured on 24.12.2026);
///   a question with no options is a `noul`, a yes or no.
/// - `decisions`: the pages show every option with a description and no yes-or-no type, so an option with none is
///   described by its own name, and a question with no options is a choice of `yes` and `no`.
pub fn body_of(dialect: Dialect, request: &Decision) -> String {
    let state: Vec<String> = request.state.iter().map(|(name, part)| format!("{}:{part}", quoted(name))).collect();
    let questions: Vec<String> = request
        .questions
        .iter()
        .map(|asked| {
            let instructions = quoted(&asked.ask);
            let yes_no = [(YES.to_string(), None), (NO.to_string(), None)];
            let options: &[(String, Option<String>)] = match (dialect, asked.options.is_empty()) {
                (Dialect::Systemone, true) => {
                    return format!("{}:{{\"type\":\"noul\",\"instructions\":{instructions}}}", quoted(&asked.id));
                }
                (Dialect::Decisions, true) => &yes_no,
                (_, false) => &asked.options,
            };
            let criteria: Vec<String> = options
                .iter()
                .map(|(option, means)| {
                    let means = match (means, dialect) {
                        (Some(means), _) => quoted(means),
                        (None, Dialect::Systemone) => "null".to_string(),
                        (None, Dialect::Decisions) => quoted(option),
                    };
                    format!("{}:{means}", quoted(option))
                })
                .collect();
            format!(
                "{}:{{\"type\":\"choice\",\"instructions\":{instructions},\"criteria\":{{{}}}}}",
                quoted(&asked.id),
                criteria.join(",")
            )
        })
        .collect();
    format!(
        "{{\"model\":{},\"state\":{{{}}},\"questions\":{{{}}}}}",
        quoted(&request.model),
        state.join(","),
        questions.join(",")
    )
}

/// The answer read against the request: for each question asked, its options' probabilities in the question's own
/// order. A question whose answer has no probabilities, is a refusal or is not there is left out. A yes or no is read
/// from `noul` (the chance of yes), or from the two probabilities of a choice.
pub fn read(request: &Decision, answer: &Value) -> Decided {
    let clamp = |number: f64| (number as f32).clamp(0.0, 1.0);
    let answers = request
        .questions
        .iter()
        .filter_map(|asked| {
            let given = answer.get("answers")?.get(&asked.id)?;
            let each = given.get("probabilities").and_then(Value::as_object);
            if asked.options.is_empty() {
                let yes = match (given.get("noul").and_then(Value::as_f64), each) {
                    (Some(yes), _) => clamp(yes),
                    (None, Some(each)) => clamp(each.get(YES)?.as_f64()?),
                    (None, None) => return None,
                };
                return Some((asked.id.clone(), vec![(YES.to_string(), yes), (NO.to_string(), 1.0 - yes)]));
            }
            let each = each?;
            let probabilities: Probabilities = asked
                .options
                .iter()
                .map(|(option, _)| (option.clone(), each.get(option).and_then(Value::as_f64).map_or(0.0, clamp)))
                .collect();
            // Numbers for none of the options asked: an answer to another question.
            probabilities.iter().any(|(_, p)| *p > 0.0).then_some((asked.id.clone(), probabilities))
        })
        .collect();
    let usage = answer.get("usage");
    let count = |name: &str| usage.and_then(|usage| usage.get(name)).and_then(Value::as_u64);
    // Ollama tells the tokens it kept from the request before; OpenRouter, the ones its provider cached.
    let cached = count("prompt_eval_cached_count")
        .or_else(|| answer.get("prompt_eval_cached_count").and_then(Value::as_u64))
        .or_else(|| usage?.get("input_tokens_details")?.get("cached_tokens")?.as_u64());
    Decided {
        answers,
        model: answer.get("model").and_then(Value::as_str).unwrap_or(&request.model).to_string(),
        tokens_in: count("input_tokens").unwrap_or(0),
        tokens_out: count("output_tokens").unwrap_or(0),
        cached,
        ms: 0,
    }
}

/// The decision models a provider lists itself, by its `GET {base}/models`: OpenRouter's with its own filter for
/// them, and the whole list of a service that has nothing but decision models (TypeSafe). An address that has no such
/// list gives none.
pub async fn listed(settings: &LlmSettings, dialect: Dialect) -> anyhow::Result<Vec<String>> {
    let base = base_of(settings);
    let url = match dialect {
        Dialect::Systemone => format!("{base}/models"),
        Dialect::Decisions => format!("{base}/models?output_modalities=decisions"),
    };
    let headers = request_headers(settings).await?;
    if let Some(refused) = super::llm_client::egress_refusal(&url) {
        return Err(refused);
    }
    let failed = |error: reqwest::Error| anyhow!("cannot reach {url}: {}", describe(&error));
    let response = client().get(&url).headers(headers).timeout(LIST_TIMEOUT).send().await.map_err(failed)?;
    let status = response.status().as_u16();
    if status == 404 {
        return Ok(Vec::new());
    }
    let text = response.text().await.map_err(failed)?;
    if !(200..300).contains(&status) {
        bail!("HTTP {status}: {}", head(&text, 200));
    }
    let body: Value =
        serde_json::from_str(&text).map_err(|error| anyhow!("the list of models is not JSON: {error}"))?;
    let models = body.get("data").or_else(|| body.get("models")).and_then(Value::as_array);
    let name =
        |model: &Value| model.get("id").or_else(|| model.get("name")).and_then(Value::as_str).map(str::to_string);
    Ok(models.into_iter().flatten().filter_map(name).collect())
}

#[cfg(any(test, feature = "testing"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod tests {
    use super::*;
    use crate::dialog::llm::openai_chat::tests::settings;
    use axum::extract::State;
    use axum::http::HeaderMap as Headers;
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    /// A provider that answers what it is told to, and keeps what it was asked.
    #[derive(Clone, Default)]
    pub struct Stub {
        pub asked: Arc<Mutex<Vec<(String, String, Headers)>>>,
        /// The status and the body of the next answers.
        pub answer: Arc<Mutex<(u16, Value)>>,
        pub listed: Arc<Mutex<Vec<String>>>,
    }

    async fn decide(
        State(stub): State<Stub>,
        uri: axum::http::Uri,
        headers: Headers,
        body: String,
    ) -> axum::response::Response {
        stub.asked.lock().unwrap().push((uri.path().to_string(), body, headers));
        let (status, answer) = stub.answer.lock().unwrap().clone();
        (axum::http::StatusCode::from_u16(status).unwrap(), axum::Json(answer)).into_response()
    }

    async fn models(State(stub): State<Stub>, uri: axum::http::Uri) -> axum::Json<Value> {
        stub.listed.lock().unwrap().push(uri.to_string());
        let decisions = uri.query().is_some_and(|query| query.contains("output_modalities=decisions"));
        axum::Json(match decisions {
            true => json!({"data": [{"id": "typesafe/jev-1.14"}, {"id": "liquid/d1.2"}]}),
            false => json!({"data": [{"id": "jev-latest"}, {"id": "jev-preview"}]}),
        })
    }

    /// A stub provider and its base address.
    pub async fn stub() -> (Stub, String) {
        let stub = Stub::default();
        *stub.answer.lock().unwrap() = (200, json!({}));
        let app = axum::Router::new()
            .route("/v1/systemone", post(decide))
            .route("/v1/decisions", post(decide))
            .route("/v1/models", get(models))
            .with_state(stub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (stub, url)
    }

    fn option(name: &str) -> (String, Option<String>) {
        (name.to_string(), None)
    }

    /// The `screen` question as the bench sent it on 24.12.2026 (results/samples/sample__screen__prose.json).
    fn screen() -> Decision {
        Decision {
            model: "jev-1.16.0".into(),
            state: vec![
                ("phrase".into(), json!("На экране ответь на последнее письмо в Почте.")),
                ("language".into(), json!("Russian")),
            ],
            questions: vec![Asked {
                id: "screen".into(),
                ask: "Decide whether the phrase is a command for this computer's screen.".into(),
                options: vec![option("screen"), option("other")],
            }],
        }
    }

    /// The `act` question of the same run: two questions in one request, the work by its label.
    fn act() -> Decision {
        let acts = ["home", "status", "add", "correct", "pause", "cancel", "not_us", "nod", "new", "empty"];
        Decision {
            model: "jev-1.16.0".into(),
            state: vec![
                ("phrase".into(), json!("stop")),
                ("language".into(), json!("English")),
                ("said".into(), json!("by voice")),
                ("moment".into(), json!("Works:\n- [w3] «Hotels in Lisbon»: going")),
            ],
            questions: vec![
                Asked { id: "act".into(), ask: "What does the phrase do?".into(), options: acts.map(option).to_vec() },
                Asked {
                    id: "to".into(),
                    ask: "Which work does the phrase name?".into(),
                    options: vec![
                        ("w3".into(), Some("«Hotels in Lisbon», going: Comparing prices on three sites".into())),
                        ("none".into(), Some("No work, or it is not said which.".into())),
                    ],
                },
            ],
        }
    }

    /// The answer TypeSafe gave to `act()` (results/samples/sample__act__prose.json).
    fn act_answer() -> Value {
        json!({
            "model": "jev-1.16.0",
            "answers": {
                "act": {
                    "type": "choice", "choice": "pause", "confidence": 1.0,
                    "probabilities": {
                        "home": 0.0, "status": 0.0, "add": 0.0, "correct": 0.0, "pause": 1.0, "cancel": 0.0,
                        "not_us": 0.0, "nod": 0.0, "new": 0.0, "empty": 0.0
                    }
                },
                "to": {
                    "type": "choice", "choice": "w3", "confidence": 0.44,
                    "probabilities": { "w3": 0.72, "none": 0.28 }
                }
            },
            "usage": { "input_tokens": 1147, "output_tokens": 118 }
        })
    }

    #[test]
    fn the_body_keeps_the_order_of_the_state_the_questions_and_the_options() {
        let body = body_of(Dialect::Systemone, &act());
        let at = |part: &str| body.find(part).unwrap_or_else(|| panic!("{part} is not in {body}"));
        // A JSON map here sorts its keys: `language` would come before `phrase`, `add` before `home`.
        assert!(at("\"phrase\"") < at("\"language\"") && at("\"language\"") < at("\"said\""));
        assert!(at("\"home\":null") < at("\"status\":null") && at("\"status\":null") < at("\"add\":null"));
        assert!(at("\"act\":{") < at("\"to\":{"));
        assert!(at("\"w3\":\"«Hotels in Lisbon»") < at("\"none\":\"No work"));
        // And it is the same request the service was sent: read back, it has the three parts.
        let sent: Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(sent["model"], json!("jev-1.16.0"));
        assert_eq!(sent["state"]["moment"], json!("Works:\n- [w3] «Hotels in Lisbon»: going"));
        assert_eq!(sent["questions"]["act"]["type"], json!("choice"));
        assert_eq!(sent["questions"]["act"]["criteria"]["pause"], Value::Null);
        assert_eq!(sent["questions"]["to"]["criteria"]["none"], json!("No work, or it is not said which."));
    }

    #[test]
    fn a_question_with_no_options_is_a_yes_or_no_in_each_dialect() {
        let request = Decision {
            model: "m".into(),
            state: vec![("phrase".into(), json!("привет"))],
            questions: vec![Asked { id: "ours".into(), ask: "Is it said to the home?".into(), options: Vec::new() }],
        };
        let systemone: Value = serde_json::from_str(&body_of(Dialect::Systemone, &request)).unwrap();
        assert_eq!(systemone["questions"]["ours"], json!({"type": "noul", "instructions": "Is it said to the home?"}));
        let decisions: Value = serde_json::from_str(&body_of(Dialect::Decisions, &request)).unwrap();
        assert_eq!(decisions["questions"]["ours"]["type"], json!("choice"));
        assert_eq!(decisions["questions"]["ours"]["criteria"], json!({"yes": "yes", "no": "no"}));
        // The chance of yes, and the rest for no.
        let noul = read(&request, &json!({"answers": {"ours": {"type": "noul", "noul": 0.9}}}));
        assert_eq!(noul.of("ours").unwrap()[0], ("yes".to_string(), 0.9));
        assert!((noul.of("ours").unwrap()[1].1 - 0.1).abs() < 1e-6);
        let choice = read(&request, &json!({"answers": {"ours": {"probabilities": {"yes": 0.2, "no": 0.8}}}}));
        assert_eq!(choice.of("ours").unwrap()[0], ("yes".to_string(), 0.2));
    }

    #[test]
    fn the_decisions_dialect_describes_an_option_by_its_name_where_we_have_no_words() {
        let sent: Value = serde_json::from_str(&body_of(Dialect::Decisions, &act())).unwrap();
        assert_eq!(sent["questions"]["act"]["criteria"]["pause"], json!("pause"));
        assert_eq!(sent["questions"]["to"]["criteria"]["none"], json!("No work, or it is not said which."));
    }

    #[test]
    fn an_answer_is_read_in_the_order_asked_with_every_option() {
        let decided = read(&act(), &act_answer());
        let act = decided.of("act").expect("the act");
        assert_eq!(act.len(), 10);
        assert_eq!((act[0].0.as_str(), act[4].0.as_str(), act[4].1), ("home", "pause", 1.0));
        assert_eq!(decided.of("to").unwrap(), &vec![("w3".to_string(), 0.72), ("none".to_string(), 0.28)]);
        assert_eq!((decided.model.as_str(), decided.tokens_in, decided.tokens_out), ("jev-1.16.0", 1147, 118));
        assert_eq!(decided.cached, None);
    }

    #[test]
    fn an_answer_with_no_probabilities_or_a_refusal_does_not_read() {
        // OpenRouter's pages: a choice may come without `probabilities`, and an answer may be a refusal.
        let answer = json!({
            "id": "gen-1",
            "model": "typesafe/jev-1.14-20261014",
            "provider": "TypeSafe",
            "answers": {
                "act": { "type": "choice", "choice": "pause", "confidence": 0.9 },
                "to": { "type": "refusal" }
            },
            "usage": { "input_tokens": 900, "output_tokens": 20, "cost": 0.00004,
                       "input_tokens_details": { "cached_tokens": 640 } }
        });
        let decided = read(&act(), &answer);
        assert!(decided.answers.is_empty(), "{:?}", decided.answers);
        assert_eq!((decided.model.as_str(), decided.cached), ("typesafe/jev-1.14-20261014", Some(640)));
        // One question read, the other not: the first stands alone.
        let mut half = act_answer();
        half["answers"]["to"] = json!({ "type": "refusal" });
        let decided = read(&act(), &half);
        assert!(decided.of("act").is_some() && decided.of("to").is_none());
    }

    #[test]
    fn numbers_for_other_options_than_the_ones_asked_do_not_read() {
        let answer = json!({"answers": {"screen": {"probabilities": {"yes": 0.9, "no": 0.1}}}});
        assert!(read(&screen(), &answer).of("screen").is_none());
        // Ollama's count of the tokens it kept.
        let kept = json!({"answers": {}, "usage": {"input_tokens": 746, "prompt_eval_cached_count": 665}});
        assert_eq!(read(&screen(), &kept).cached, Some(665));
    }

    #[tokio::test]
    async fn systemone_is_asked_at_its_path_with_the_providers_key() {
        let (server, url) = stub().await;
        *server.answer.lock().unwrap() = (
            200,
            json!({
                "model": "jev-1.16.0",
                "answers": { "screen": { "type": "choice", "choice": "screen", "confidence": 1.0,
                                         "probabilities": { "screen": 1.0, "other": 0.0 } } },
                "usage": { "input_tokens": 643, "output_tokens": 31 }
            }),
        );
        let mut with_key = settings(&url);
        with_key.api_key = Some("k-test".into());
        let api = DecisionApi::new(with_key, Dialect::Systemone);
        let decided = api.decide(screen(), CancellationToken::new()).await.expect("an answer");
        assert_eq!(decided.of("screen").unwrap(), &vec![("screen".to_string(), 1.0), ("other".to_string(), 0.0)]);
        assert_eq!(decided.tokens_in, 643);
        let asked = server.asked.lock().unwrap();
        let (path, body, headers) = &asked[0];
        assert_eq!(path, "/v1/systemone");
        assert_eq!(headers.get("authorization").unwrap(), "Bearer k-test");
        let sent: Value = serde_json::from_str(body).unwrap();
        assert_eq!(sent["questions"]["screen"]["criteria"], json!({"screen": null, "other": null}));
        assert_eq!(sent["state"]["language"], json!("Russian"));
    }

    #[tokio::test]
    async fn decisions_is_asked_at_its_path_and_its_error_is_told_with_its_status() {
        let (server, url) = stub().await;
        *server.answer.lock().unwrap() = (
            400,
            json!({"error": {"code": 400, "message": "question type not accepted",
                             "metadata": {"accepted_question_types": ["choice"]}}}),
        );
        let api = DecisionApi::new(settings(&url), Dialect::Decisions);
        let error = api.decide(screen(), CancellationToken::new()).await.expect_err("a refusal");
        assert!(error.to_string().starts_with("HTTP 400:"), "{error}");
        assert_eq!(server.asked.lock().unwrap()[0].0, "/v1/decisions");
    }

    #[tokio::test]
    async fn an_address_nobody_answers_at_is_an_error_not_a_wait() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        drop(listener);
        let api = DecisionApi::new(settings(&url), Dialect::Systemone);
        let error = api.decide(screen(), CancellationToken::new()).await.expect_err("nobody there");
        assert!(error.to_string().contains("cannot reach"), "{error}");
    }

    #[tokio::test]
    async fn a_cancelled_question_stops_at_once() {
        let (_server, url) = stub().await;
        let cancel = CancellationToken::new();
        cancel.cancel();
        let api = DecisionApi::new(settings(&url), Dialect::Systemone);
        let error = api.decide(screen(), cancel).await.expect_err("cancelled");
        assert_eq!(error.to_string(), "This operation was aborted");
    }

    #[tokio::test]
    async fn each_dialect_lists_its_decision_models_its_own_way() {
        let (server, url) = stub().await;
        let all = listed(&settings(&url), Dialect::Systemone).await.unwrap();
        assert_eq!(all, vec!["jev-latest".to_string(), "jev-preview".to_string()]);
        let filtered = listed(&settings(&url), Dialect::Decisions).await.unwrap();
        assert_eq!(filtered, vec!["typesafe/jev-1.14".to_string(), "liquid/d1.2".to_string()]);
        let asked = server.listed.lock().unwrap();
        assert_eq!(asked[0], "/v1/models");
        assert_eq!(asked[1], "/v1/models?output_modalities=decisions");
    }
}
