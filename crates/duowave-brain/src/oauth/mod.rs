//! Signing in to an outside service instead of pasting its key: the owner's account at the service gives the gateway
//! its access. One engine for every service whose flow is here: it begins a sign-in (a PKCE verifier and an id that
//! is also the OAuth state), sends the owner to the service's page and takes the return — the browser back on this
//! computer (the panel is open here), or, from another device (a phone, a computer looking at a station's gateway),
//! the code the page shows or the address the browser could not open, pasted into the panel. The code is exchanged
//! for what the service gives; who began the sign-in (a model provider of «Мозг») keeps it.
//!
//! Two flows. `KeyExchange` (OpenRouter) brings a key that lives until the owner deletes it, kept as a pasted one.
//! `Tokens` (ChatGPT's plan) brings an access token for about an hour and a refresh token: tokens.rs keeps them on this
//! gateway and renews them before each request that needs it.
//!
//! A service names its flow in its preset (src/dialog/brain/presets.rs): a service whose flow is already here is one
//! more preset, no code. MCP servers sign in their own way (src/mcp/mcp_oauth.rs: discovery and registration by the
//! MCP spec, with their return address registered at the service) and share the return page (page.rs). The plan and
//! the services' terms — docs/plans/provider-sign-in.md.

pub mod controller;
pub mod page;
pub mod tokens;

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use futures::future::BoxFuture;
use futures::StreamExt;
use serde::ser::{SerializeStruct, Serializer};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub use controller::routes;
pub use tokens::{AccountView, Problem, TokenAccess, TokenFlow, TokenRecord};

use crate::core::events::Actor;
use crate::platform::http::ApiError;
use crate::secrets::SecretsService;
use crate::utils::http::client_builder;
use crate::utils::ids::{random_bytes, random_hex, uuid};

/// Where the browser comes back on this computer.
pub const CALLBACK_PATH: &str = "/api/v1/oauth/callback";
/// A sign-in waits this long for its return; the services' codes live less (OpenRouter's ten minutes).
const WAIT: Duration = Duration::from_secs(15 * 60);
/// An exchange's or a renewal's longest wait.
const EXCHANGE_TIMEOUT: Duration = Duration::from_secs(30);
/// The largest answer of an exchange read.
const BODY_LIMIT: usize = 64 * 1024;
/// Our name at a service: the label of a key a sign-in creates, the name at a first registration.
const APP_NAME: &str = "DuoWave";
/// This gateway's stable id for the services that want one (`ext_agent_host_id`): its own, not among the secrets that
/// travel with the settings to another computer.
const HOST_ID: &str = "oauth:host";

/// How a service lets the owner sign in instead of pasting a key: the name, the button's words when the service sets
/// them («Continue with ChatGPT»), and the flow. The panel learns the name, the words, and whether a key is an
/// alternative at all (`keyless`: the access is the account's, as with ChatGPT's plan).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignIn {
    /// The button says «Войти через {with}» unless `label` says otherwise.
    pub with: &'static str,
    pub label: Option<&'static str>,
    pub flow: Flow,
}

impl Serialize for SignIn {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_struct("SignIn", 3)?;
        out.serialize_field("with", self.with)?;
        match self.label {
            Some(label) => out.serialize_field("label", label)?,
            None => out.skip_field("label")?,
        }
        match self.flow {
            Flow::Tokens(_) => out.serialize_field("keyless", &true)?,
            Flow::KeyExchange { .. } | Flow::RelayKey { .. } => out.skip_field("keyless")?,
        }
        out.end()
    }
}

/// The flows the gateway knows. A new service with one of them is data in its preset; a new flow is code here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// A code exchanged for a long-lived key of the owner's, as OpenRouter's PKCE does it
    /// (https://openrouter.ai/docs/use-cases/oauth-pkce): `authorize` takes `callback_url` and `state` — or neither,
    /// and the page shows the code — with `code_challenge`; `exchange` takes the code with the verifier and answers
    /// `{"key": …}`. Nothing to renew: the key lives until the owner deletes it in the account. A service may answer
    /// more than the key (`KeyGrant`: its address, models, the profiles to set, the access): DuoWave's own does.
    /// `extras`: the page also takes `start` (an invitation's code) and `client` (this device's name) — only a service
    /// of ours gets them, never another's.
    KeyExchange { authorize: &'static str, exchange: &'static str, extras: bool },
    /// DuoWave's relay key for «Внешний пульт» (docs/plans/self-host-site-connect-prompt.md): the page and the code of
    /// `KeyExchange`, with `client` (this hub's name) and never an invitation. The exchange answers the relay's
    /// connection key and its address (`RelayGrant`), and the hub pairs with the relay at once.
    RelayKey { authorize: &'static str, exchange: &'static str },
    /// OAuth 2.0 with PKCE and tokens kept and renewed (tokens.rs): ChatGPT's plan.
    Tokens(&'static TokenFlow),
}

/// The DuoWave site's page and exchange for a hub's relay key (docs/plans/self-host-site-connect-prompt.md).
pub const RELAY_SIGN_IN: SignIn = SignIn {
    with: "DuoWave",
    label: None,
    flow: Flow::RelayKey {
        authorize: "https://my.duowave.app/connect/hub",
        exchange: "https://api.duowave.dev/v1/hubs/keys",
    },
};

/// DuoWave's relay: where a key taken on the site by hand pairs, and the address an exchange that names none gives.
pub const RELAY_ADDRESS: &str = "https://relay.duowave.app";

/// The only domain a relay key's exchange may send the hub to: a forged answer pairs with no one else's relay.
const RELAY_DOMAIN: &str = "duowave.app";

/// What a relay key's sign-in hands over: the key, and the relay it pairs with.
pub trait OutsideRelay: Send + Sync {
    /// Pairs with the relay (the helpers, a floor above) and says how it went, for the page and the panel.
    fn connect(&self, grant: RelayGrant, actor: Option<Actor>) -> BoxFuture<'static, Result<Delivered, ApiError>>;
}

/// Where the owner's browser brings the return.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Return {
    /// To this computer by itself: the panel is open on the gateway's own computer.
    Here,
    /// The service's page shows a code, pasted into the panel.
    Code,
    /// The browser lands on an address of its own device that does not open (the service returns only to
    /// 127.0.0.1); that address is pasted into the panel.
    Address,
}

/// Who began a sign-in and gets what it brings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A model provider of «Мозг»: the one created at `created_at`, not a later one that took its id.
    Provider { id: String, created_at: String },
    /// The relay of «Внешний пульт» (`RELAY_SIGN_IN`): the key goes to the helpers, which pair with it.
    Outside,
}

impl Target {
    /// Where its tokens are kept.
    pub fn record_id(&self) -> String {
        match self {
            Target::Provider { id, .. } => record_id(id),
            Target::Outside => "oauth:outside".to_string(),
        }
    }
}

/// A provider's tokens: on this gateway only (`oauth:` does not travel with the settings, src/placement/transfer.rs).
pub fn record_id(provider: &str) -> String {
    format!("oauth:llm:{provider}")
}

/// What a sign-in brought, for whoever began it to keep among its secrets. No Debug: it would print the value.
pub enum Credential {
    /// A key, kept as a pasted one would be, with what else the service gave.
    Key(KeyGrant),
    /// Tokens, kept on this gateway and renewed (tokens.rs).
    Tokens(TokenRecord),
    /// A relay's connection key, for «Внешний пульт» (`Target::Outside`).
    Relay(RelayGrant),
}

/// A relay key's exchange answered: the connection key (26 characters) and the relay, in DuoWave's domain only.
/// No Debug: it holds the key.
#[derive(Clone)]
pub struct RelayGrant {
    pub key: String,
    /// `https://host[:port]`; `RELAY_ADDRESS` when the answer names none.
    pub relay_url: String,
    /// The hub's name the person picked, for the panel's words.
    pub name: Option<String>,
}

impl RelayGrant {
    /// The answer of a relay key's exchange; None without a key, or with a relay outside DuoWave's domain.
    fn of(answer: &Value) -> Option<RelayGrant> {
        let key = answer.get("key").and_then(Value::as_str).map(str::trim).filter(|key| plain_token(key, 64))?;
        let relay_url = match answer.get("relay_url").and_then(Value::as_str) {
            None => RELAY_ADDRESS.to_string(),
            Some(given) => match relay_address(given) {
                Some(address) => address,
                None => {
                    tracing::warn!(target: "oauth", "DuoWave: the exchange named a relay outside its domain");
                    return None;
                }
            },
        };
        Some(RelayGrant { key: key.to_string(), relay_url, name: short(answer.get("name"), 64) })
    }
}

/// A relay's address as an exchange may give it: `https`, a host in `RELAY_DOMAIN`, no login, path, query or fragment.
fn relay_address(given: &str) -> Option<String> {
    let url = url::Url::parse(given.trim()).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let ours = host == RELAY_DOMAIN || host.ends_with(&format!(".{RELAY_DOMAIN}"));
    let bare = url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && matches!(url.path(), "" | "/");
    (url.scheme() == "https" && ours && bare).then(|| match url.port() {
        Some(port) => format!("https://{host}:{port}"),
        None => format!("https://{host}"),
    })
}

/// A key's exchange answered: the key, and — from a service that gives them (DuoWave's) — its address, the models of
/// the plan, the models for the profiles and the access. Absent or null fields are None: «leave what is chosen».
/// No Debug: it holds the key.
#[derive(Clone, Default)]
pub struct KeyGrant {
    pub key: String,
    /// Replaces the preset's address: only `https`, and only in the exchange's own domain (`trusted_base`).
    pub base_url: Option<String>,
    /// The plan's models by their ids; empty — none given (or no access now).
    pub models: Vec<String>,
    pub fast: Option<String>,
    pub smart: Option<String>,
    pub access: Option<GrantAccess>,
    /// The plan's models the service says see pictures (`capabilities.vision`, dialog/llm/sight.rs); None — it says
    /// nothing of them.
    pub seeing: Option<Vec<String>>,
}

/// The access a service says the key has: active or not, its kind, the plan's name, until when.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GrantAccess {
    pub active: bool,
    /// The access's kind as the service names it (DuoWave's `tier`: `trial`, …): the panel words it by the kind, not
    /// by the plan's name in the service's language.
    pub tier: Option<String>,
    pub plan: Option<String>,
    /// ISO 8601, as the service wrote it.
    pub ends_at: Option<String>,
}

/// What a sign-in's page takes beyond the flow's own: an invitation's code and this device's name. Sent only to a
/// service whose flow says it takes them (`extras`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extra {
    pub invite: Option<String>,
    pub client: Option<String>,
}

/// The longest device name the page takes.
pub const CLIENT_MAX: usize = 40;

/// An invitation's code as the page takes it: the setting that keeps one checks it the same way (src/settings).
pub use crate::settings::definitions::invite_code;

/// A device's name for the page: no control characters, the spaces trimmed, at most `CLIENT_MAX` characters.
pub fn client_name(text: &str) -> Option<String> {
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    let name: String = clean.trim().chars().take(CLIENT_MAX).collect();
    Some(name.trim().to_string()).filter(|name| !name.is_empty())
}

/// An address a key's service gives for its models: `https` only, in the exchange's own domain (the exchange at
/// `api.duowave.dev` → `*.duowave.dev`), without a login or a fragment. A forged answer does not send the key to
/// another host.
fn trusted_base(exchange: &str, given: &str) -> Option<String> {
    let exchange = url::Url::parse(exchange).ok()?;
    let given = url::Url::parse(given.trim()).ok()?;
    if given.scheme() != "https"
        || !given.username().is_empty()
        || given.password().is_some()
        || given.fragment().is_some()
    {
        return None;
    }
    let host = exchange.host_str()?.to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let domain = if labels.len() > 2 { labels[1..].join(".") } else { host.clone() };
    let theirs = given.host_str()?.to_ascii_lowercase();
    (theirs == domain || theirs.ends_with(&format!(".{domain}")))
        .then(|| given.as_str().trim_end_matches('/').to_string())
}

/// A text field of an answer: trimmed, not empty, at most `max` characters.
fn short(value: Option<&Value>, max: usize) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(max).collect())
}

/// A model's id from an answer: what may go to the service as it is.
fn model_id(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::trim).filter(|id| plain_token(id, 200)).map(str::to_string)
}

impl KeyGrant {
    /// The answer of a key's exchange; None without a key fit to send.
    fn of(answer: &Value, exchange: &str, with: &str) -> Option<KeyGrant> {
        let key = answer.get("key").and_then(Value::as_str).map(str::trim).filter(|key| plain_token(key, 512))?;
        let base_url = match answer.get("base_url").and_then(Value::as_str) {
            Some(given) => {
                let trusted = trusted_base(exchange, given);
                if trusted.is_none() {
                    tracing::warn!(target: "oauth", "{with}: the exchange gave an address outside its domain; the preset's stays");
                }
                trusted
            }
            None => None,
        };
        let models = answer
            .get("models")
            .and_then(Value::as_array)
            .map(|models| {
                let mut ids: Vec<String> = Vec::new();
                for model in models.iter().take(200) {
                    if let Some(id) = model_id(model.get("name")).filter(|id| !ids.contains(id)) {
                        ids.push(id);
                    }
                }
                ids
            })
            .unwrap_or_default();
        let defaults = answer.get("defaults");
        let access = answer.get("access").filter(|access| access.is_object()).map(|access| GrantAccess {
            active: access.get("active").and_then(Value::as_bool).unwrap_or(false),
            tier: short(access.get("tier"), 40),
            plan: short(access.get("plan_title"), 80),
            ends_at: short(access.get("ends_at"), 40).filter(|at| chrono::DateTime::parse_from_rfc3339(at).is_ok()),
        });
        Some(KeyGrant {
            key: key.to_string(),
            base_url,
            models,
            fast: model_id(defaults.and_then(|defaults| defaults.get("fast_model"))),
            smart: model_id(defaults.and_then(|defaults| defaults.get("smart_model"))),
            access,
            seeing: answer.get("models").and_then(Value::as_array).map(|_| {
                crate::dialog::llm::sight::seeing_of(answer).into_iter().filter(|id| plain_token(id, 200)).collect()
            }),
        })
    }
}

/// A key's exchange the service refused, in our words: its code expired or used (`INVALID_CODE`), too many keys
/// (`KEY_LIMIT`), the service busy for a moment (`SERVICE_BUSY`, 503: it keeps the code two more minutes, a new
/// press in a minute goes through); anything else — it did not confirm. «Нажмите ещё раз» names no button: the panel
/// has several («Подключить DuoWave», «Получить подарок», «войти заново»).
fn exchange_refused(with: &str, error: &CallError) -> ApiError {
    match error.code.as_deref() {
        Some("INVALID_CODE") => ApiError::bad_request(crate::tr!("Ссылка устарела. Нажмите ещё раз.")),
        Some("SERVICE_BUSY") => ApiError::new(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            crate::tr!("Сервис {with} сейчас занят. Нажмите ещё раз через минуту.", with = with),
        ),
        Some("KEY_LIMIT") => ApiError::conflict(crate::tr!(
            "У вас слишком много ключей. Удалите лишний в кабинете {with} и подключите снова.",
            with = with
        )),
        _ => refused(with),
    }
}

/// A relay key's exchange the site refused, in our words: the site's own codes for hubs, else as any key's exchange.
/// A relay that did not answer (`HUBS_UNAVAILABLE`, the site keeps the code two minutes more) and no answer at all are
/// one thing for the person: the site cannot connect the hub now.
fn relay_refused(with: &str, error: &CallError) -> ApiError {
    let unavailable = || {
        ApiError::new(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            crate::tr!("Сайт DuoWave сейчас не может подключить хаб. Попробуйте через пару минут."),
        )
    };
    match error.code.as_deref() {
        Some("HUB_LIMIT") => ApiError::conflict(crate::tr!(
            "У вашего аккаунта DuoWave уже есть хаб. Удалите его на сайте в разделе «Внешний пульт» и подключите снова."
        )),
        Some("HUB_NAME_REFUSED") => ApiError::conflict(match error.reason.as_deref() {
            Some("taken") => {
                crate::tr!("Это имя хаба только что заняли. Нажмите «Войти и вернуться» ещё раз и выберите другое.")
            }
            Some("too_soon") => crate::tr!(
                "Имя хаба можно менять раз в 30 дней. Подключите хаб под прежним именем или попробуйте позже."
            ),
            _ => crate::tr!("Такое имя хаба взять нельзя. Нажмите «Войти и вернуться» ещё раз и выберите другое."),
        }),
        Some("HUB_KEYS_RATE") => ApiError::new(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            crate::tr!("Ключей за час взято слишком много. Попробуйте через час."),
        ),
        Some("HUBS_UNAVAILABLE") | Some("SERVICE_BUSY") => unavailable(),
        Some("HUBS_OFF") => ApiError::new(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            crate::tr!("Внешний пульт на сайте DuoWave пока выключен. Попробуйте позже."),
        ),
        None if again(error) => unavailable(),
        _ => exchange_refused(with, error),
    }
}

/// An exchange worth another try with the same code: no answer at all, or a site that could not do it now (a 503
/// keeps the code two minutes more; a 502 or 504 is the way to it). The others spend the code.
fn again(error: &CallError) -> bool {
    matches!(error.status, None | Some(502..=504))
}

/// The pauses before a relay key's exchange is tried again: three tries in all, well within the code's two minutes.
fn relay_pauses() -> [Duration; 2] {
    if cfg!(test) {
        [Duration::from_millis(5); 2]
    } else {
        [Duration::from_secs(5), Duration::from_secs(15)]
    }
}

/// What a return brought: the code, and the client a service names when it registered one on the fly.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given {
    pub code: String,
    pub client_id: Option<String>,
}

/// A sign-in begun, for the panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SignInStart {
    /// The panel asks the sign-in's state by it and sends it with a pasted code.
    pub id: String,
    /// The service's page for the owner.
    pub url: String,
    pub mode: Return,
}

/// Where a sign-in is, for the panel that waits for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum SignInStatus {
    /// The owner has not come back yet.
    Waiting,
    /// The code is being exchanged.
    Working,
    /// Signed in: the title of who began it («OpenRouter»), and a line when something is left to do.
    Done {
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// It did not work: why, in words.
    Failed { message: String },
}

/// How a sign-in ended for who began it: its title, and a line when something is left to do («доступа пока нет»).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Delivered {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

struct Entry {
    target: Target,
    with: &'static str,
    flow: Flow,
    verifier: String,
    nonce: String,
    redirect: String,
    client: String,
    at: Instant,
    status: SignInStatus,
}

/// A sign-in taken for its exchange: no other return of it is taken meanwhile.
pub struct Taken {
    pub id: String,
    pub target: Target,
    pub with: &'static str,
    flow: Flow,
    verifier: String,
    nonce: String,
    redirect: String,
    client: String,
}

pub struct OAuthService {
    port: u16,
    callback: String,
    secrets: Arc<SecretsService>,
    /// The sign-ins begun, by id; one older than `WAIT` is dropped.
    entries: Mutex<HashMap<String, Entry>>,
    /// Who pairs with a relay a sign-in brought (`Target::Outside`): the helpers, set by the gateway at its start.
    outside: std::sync::OnceLock<Arc<dyn OutsideRelay>>,
}

/// An address on this computer for a service's return: `localhost`, with the port unless it is 80.
pub fn return_url(port: u16, path: &str) -> String {
    let host = if port == 0 || port == 80 { "localhost".to_string() } else { format!("localhost:{port}") };
    format!("http://{host}{path}")
}

/// The same at 127.0.0.1, for a service that takes no other name (ChatGPT).
pub fn loopback_url(port: u16, path: &str) -> String {
    let host = if port == 0 || port == 80 { "127.0.0.1".to_string() } else { format!("127.0.0.1:{port}") };
    format!("http://{host}{path}")
}

/// A PKCE verifier: 32 random bytes, base64url (RFC 7636, 43 characters).
fn verifier() -> String {
    URL_SAFE_NO_PAD.encode(random_bytes(32))
}

/// The S256 challenge of a verifier.
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// What a service may hand over as a key, a token or a code: printable ASCII without spaces (it goes into a header or a
/// form as it is), not empty, not huge.
pub fn plain_token(text: &str, max: usize) -> bool {
    !text.is_empty() && text.len() <= max && text.bytes().all(|byte| byte.is_ascii_graphic())
}

pub fn stale() -> ApiError {
    ApiError::bad_request(crate::tr!("Этот вход устарел или начат не здесь: нажмите «Войти» ещё раз."))
}

/// The return of a sign-in the service did not confirm (its own words are never shown).
fn refused(with: &str) -> ApiError {
    ApiError::bad_request(crate::tr!(
        "Войти не получилось: сервис {with} не подтвердил вход. Нажмите «Войти» ещё раз.",
        with = with
    ))
}

/// A request to a service's exchange that did not go through: the status and the OAuth error code when it answered.
#[derive(Debug)]
pub struct CallError {
    pub status: Option<u16>,
    pub code: Option<String>,
    /// Why, where the service says it beside the code (`{"error": {"code": …, "reason": "taken"}}`).
    pub reason: Option<String>,
    detail: String,
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.status, &self.code) {
            (Some(status), Some(code)) => write!(f, "HTTP {status}: {code}"),
            (Some(status), None) if self.detail.is_empty() => write!(f, "HTTP {status}"),
            (Some(status), None) => write!(f, "HTTP {status}: {}", self.detail),
            (None, _) => write!(f, "cannot reach the service: {}", self.detail),
        }
    }
}

/// The client of the exchanges and renewals: never redirected (the code, the verifier and the tokens go only where the
/// flow says), a short wait.
pub(crate) fn http_client() -> Result<reqwest::Client, CallError> {
    client_builder()
        .timeout(EXCHANGE_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| CallError { status: None, code: None, reason: None, detail: error.to_string() })
}

/// A request whose answer is JSON: the answer, or the status with the OAuth error code (`{"error": "invalid_grant"}`,
/// or `{"error": {"code": …}}`). The service's own text is not kept.
pub(crate) async fn call(request: reqwest::RequestBuilder) -> Result<Value, CallError> {
    let response = request.send().await.map_err(|error| CallError {
        status: None,
        code: None,
        reason: None,
        detail: crate::dialog::llm::describe_http_error(&error),
    })?;
    let status = response.status();
    let mut bytes = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|error| CallError {
            status: Some(status.as_u16()),
            code: None,
            reason: None,
            detail: error.to_string(),
        })?;
        if bytes.len() + chunk.len() > BODY_LIMIT {
            return Err(CallError {
                status: Some(status.as_u16()),
                code: None,
                reason: None,
                detail: "the answer is too large".into(),
            });
        }
        bytes.extend_from_slice(&chunk);
    }
    if !status.is_success() {
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        let code = match body.get("error") {
            Some(Value::String(code)) => Some(code.clone()),
            Some(Value::Object(error)) => {
                error.get("code").or_else(|| error.get("type")).and_then(Value::as_str).map(str::to_string)
            }
            _ => None,
        };
        let reason = short(body.get("error").and_then(|error| error.get("reason")), 32);
        return Err(CallError { status: Some(status.as_u16()), code, reason, detail: String::new() });
    }
    serde_json::from_slice(&bytes).map_err(|error| CallError {
        status: Some(status.as_u16()),
        code: None,
        reason: None,
        detail: format!("the answer is not JSON: {error}"),
    })
}

impl OAuthService {
    /// The engine; `port` is where a browser on this computer reaches the gateway.
    pub fn new(port: u16, secrets: Arc<SecretsService>) -> OAuthService {
        OAuthService {
            port,
            callback: return_url(port, CALLBACK_PATH),
            secrets,
            entries: Mutex::new(HashMap::new()),
            outside: std::sync::OnceLock::new(),
        }
    }

    pub fn callback_url(&self) -> &str {
        &self.callback
    }

    /// Who pairs with the relay a sign-in brings; set once, at the gateway's start.
    pub fn set_outside(&self, relay: Arc<dyn OutsideRelay>) {
        let _ = self.outside.set(relay);
    }

    pub fn outside(&self) -> Option<Arc<dyn OutsideRelay>> {
        self.outside.get().cloned()
    }

    /// A sign-in for «Внешний пульт» brought this: a relay key goes to the helpers, anything else is refused.
    pub async fn to_outside(&self, credential: Credential, actor: Option<Actor>) -> Result<Delivered, ApiError> {
        match (credential, self.outside()) {
            (Credential::Relay(grant), Some(relay)) => relay.connect(grant, actor).await,
            _ => Err(stale()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.entries.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// This gateway's stable id for the services that want one: made at the first such sign-in and kept.
    fn host_id(&self) -> Result<String, ApiError> {
        let _one = self.lock();
        if let Some(id) = self.secrets.get(HOST_ID) {
            return Ok(id);
        }
        let id = format!("urn:uuid:{}", uuid());
        self.secrets.set(HOST_ID, Some(&id))?;
        Ok(id)
    }

    /// Begins a sign-in: the service's page for the owner, and the id the return finds it by. `here`: the panel is
    /// open on this computer, so the browser's return reaches the gateway.
    pub fn start(&self, sign_in: &SignIn, target: Target, here: bool, extra: &Extra) -> Result<SignInStart, ApiError> {
        let id = random_hex(16);
        let verifier = verifier();
        let nonce = random_hex(16);
        // A key's page: the return and the challenge, then what the page takes beyond them. A relay key's page takes
        // the hub's name and never an invitation.
        let key_page = |authorize: &str, invite: bool, client: bool| {
            let mut url = url::Url::parse(authorize).expect("a flow's address is a URL");
            {
                let mut query = url.query_pairs_mut();
                if here {
                    query.append_pair("callback_url", &self.callback);
                    query.append_pair("state", &id);
                }
                query.append_pair("code_challenge", &challenge(&verifier));
                query.append_pair("code_challenge_method", "S256");
                query.append_pair("key_label", APP_NAME);
                if invite {
                    if let Some(invite) = extra.invite.as_deref().filter(|code| invite_code(code)) {
                        query.append_pair("start", invite);
                    }
                }
                if client {
                    if let Some(client) = extra.client.as_deref().and_then(client_name) {
                        query.append_pair("client", &client);
                    }
                }
            }
            (url.to_string(), if here { Return::Here } else { Return::Code }, String::new(), String::new())
        };
        let (url, mode, redirect, client) = match sign_in.flow {
            Flow::KeyExchange { authorize, extras, .. } => key_page(authorize, extras, extras),
            Flow::RelayKey { authorize, .. } => key_page(authorize, false, true),
            Flow::Tokens(flow) => {
                // A later sign-in goes with the client registered at the first one, and says whose it was.
                let earlier = self
                    .secrets
                    .get(&target.record_id())
                    .and_then(|text| serde_json::from_str::<TokenRecord>(&text).ok());
                let client = earlier
                    .as_ref()
                    .map(|record| record.client_id.clone())
                    .filter(|client| !client.is_empty())
                    .unwrap_or_else(|| flow.client.to_string());
                let first = flow.registers && client == flow.client;
                let redirect = match flow.loopback {
                    Some(path) => loopback_url(self.port, path),
                    None => self.callback.clone(),
                };
                let host = if flow.host_id { Some(self.host_id()?) } else { None };
                let mut url = url::Url::parse(flow.authorize).expect("a flow's address is a URL");
                {
                    let mut query = url.query_pairs_mut();
                    query.append_pair("client_id", &client);
                    if let Some(host) = &host {
                        if first {
                            query.append_pair("agent_name_hint", APP_NAME);
                        }
                        query.append_pair("ext_agent_host_id", host);
                    }
                    if let Some(earlier) = earlier.as_ref().filter(|_| !first) {
                        if !earlier.id_token.is_empty() {
                            query.append_pair("id_token_hint", &earlier.id_token);
                        }
                        if let Some(email) = &earlier.email {
                            query.append_pair("login_hint", email);
                        }
                    }
                    query.append_pair("response_type", "code");
                    query.append_pair("redirect_uri", &redirect);
                    query.append_pair("scope", flow.scope);
                    if let Some(resource) = flow.resource {
                        query.append_pair("resource", resource);
                    }
                    query.append_pair("state", &id);
                    query.append_pair("nonce", &nonce);
                    query.append_pair("code_challenge", &challenge(&verifier));
                    query.append_pair("code_challenge_method", "S256");
                }
                (url.to_string(), if here { Return::Here } else { Return::Address }, redirect, client)
            }
        };
        let mut entries = self.lock();
        entries.retain(|_, entry| entry.at.elapsed() <= WAIT);
        entries.insert(
            id.clone(),
            Entry {
                target,
                with: sign_in.with,
                flow: sign_in.flow,
                verifier,
                nonce,
                redirect,
                client,
                at: Instant::now(),
                status: SignInStatus::Waiting,
            },
        );
        Ok(SignInStart { id, url, mode })
    }

    /// Where a sign-in is; None for one unknown or old.
    pub fn status(&self, id: &str) -> Option<SignInStatus> {
        self.lock().get(id).filter(|entry| entry.at.elapsed() <= WAIT).map(|entry| entry.status.clone())
    }

    /// Takes a waiting sign-in for its exchange, once: a second return of it (a reload of the page, the same address
    /// pasted) is refused.
    pub fn take(&self, id: &str) -> Result<Taken, ApiError> {
        let mut entries = self.lock();
        let entry = entries.get_mut(id).filter(|entry| entry.at.elapsed() <= WAIT).ok_or_else(stale)?;
        match entry.status {
            SignInStatus::Waiting => {}
            SignInStatus::Working => return Err(ApiError::conflict(crate::tr!("Вход уже завершается — подождите."))),
            SignInStatus::Done { .. } => return Err(ApiError::bad_request(crate::tr!("Вход уже выполнен."))),
            SignInStatus::Failed { .. } => return Err(stale()),
        }
        entry.status = SignInStatus::Working;
        Ok(Taken {
            id: id.to_string(),
            target: entry.target.clone(),
            with: entry.with,
            flow: entry.flow,
            verifier: entry.verifier.clone(),
            nonce: entry.nonce.clone(),
            redirect: entry.redirect.clone(),
            client: entry.client.clone(),
        })
    }

    /// How a taken sign-in ended: the title of who got it, or why not.
    pub fn settle(&self, id: &str, outcome: &Result<Delivered, ApiError>) {
        if let Some(entry) = self.lock().get_mut(id) {
            entry.status = match outcome {
                Ok(done) => SignInStatus::Done { title: done.title.clone(), note: done.note.clone() },
                Err(error) => SignInStatus::Failed { message: error.message.clone() },
            };
        }
    }

    /// The code of the return exchanged for what the service gives. The service's own words never reach the owner;
    /// the log gets the status and the error code.
    pub async fn exchange(&self, taken: &Taken, given: &Given) -> Result<Credential, ApiError> {
        match taken.flow {
            Flow::KeyExchange { exchange, .. } => {
                let body =
                    json!({ "code": given.code, "code_verifier": taken.verifier, "code_challenge_method": "S256" });
                let client = http_client().map_err(|_| refused(taken.with))?;
                let answer = call(client.post(exchange).json(&body)).await.map_err(|error| {
                    tracing::warn!(target: "oauth", "{}: the exchange did not go through: {error}", taken.with);
                    exchange_refused(taken.with, &error)
                })?;
                match KeyGrant::of(&answer, exchange, taken.with) {
                    Some(grant) => Ok(Credential::Key(grant)),
                    None => {
                        tracing::warn!(target: "oauth", "{}: the exchange gave no key", taken.with);
                        Err(refused(taken.with))
                    }
                }
            }
            Flow::RelayKey { exchange, .. } => {
                let body =
                    json!({ "code": given.code, "code_verifier": taken.verifier, "code_challenge_method": "S256" });
                let client = http_client().map_err(|_| refused(taken.with))?;
                let mut pauses = relay_pauses().into_iter();
                let answer = loop {
                    let error = match call(client.post(exchange).json(&body)).await {
                        Ok(answer) => break answer,
                        Err(error) => error,
                    };
                    match pauses.next().filter(|_| again(&error)) {
                        Some(pause) => {
                            tracing::info!(target: "oauth", "{}: the relay key's exchange, again in {pause:?}: {error}", taken.with);
                            tokio::time::sleep(pause).await;
                        }
                        None => {
                            tracing::warn!(target: "oauth", "{}: the relay key's exchange did not go through: {error}", taken.with);
                            return Err(relay_refused(taken.with, &error));
                        }
                    }
                };
                match RelayGrant::of(&answer) {
                    Some(grant) => Ok(Credential::Relay(grant)),
                    None => {
                        tracing::warn!(target: "oauth", "{}: the exchange gave no relay key", taken.with);
                        Err(refused(taken.with))
                    }
                }
            }
            Flow::Tokens(flow) => {
                let registering = flow.registers && taken.client == flow.client;
                // A registration names the client it issued; a later sign-in names none, or the same one.
                let issued = match given.client_id.as_deref().map(str::trim).filter(|client| !client.is_empty()) {
                    Some(client) if registering || client == taken.client => client.to_string(),
                    Some(_) => {
                        tracing::warn!(target: "oauth", "{}: the return names another client", taken.with);
                        return Err(refused(taken.with));
                    }
                    None if registering => {
                        tracing::warn!(target: "oauth", "{}: the registration named no client", taken.with);
                        return Err(refused(taken.with));
                    }
                    None => taken.client.clone(),
                };
                if !plain_token(&issued, 256) {
                    return Err(refused(taken.with));
                }
                let mut form = vec![
                    ("grant_type", "authorization_code"),
                    ("client_id", issued.as_str()),
                    ("code", given.code.as_str()),
                    ("code_verifier", taken.verifier.as_str()),
                    ("redirect_uri", taken.redirect.as_str()),
                ];
                if let Some(resource) = flow.resource {
                    form.push(("resource", resource));
                }
                let client = http_client().map_err(|_| refused(taken.with))?;
                let answer = call(client.post(flow.token).form(&form)).await.map_err(|error| {
                    tracing::warn!(target: "oauth", "{}: the exchange did not go through: {error}", taken.with);
                    refused(taken.with)
                })?;
                TokenRecord::issued(&answer, &issued, &taken.nonce, flow, taken.with)
                    .map(Credential::Tokens)
                    .map_err(|why| ApiError::bad_request(crate::tr!("{why} Нажмите «Войти» ещё раз.", why = why)))
            }
        }
    }
}

/// The tests, and the stand-ins the tests of the crates above take too (feature `testing`): without `test`
/// only the stand-ins are built.
#[cfg(any(test, feature = "testing"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod tests {
    use std::sync::{Arc, Mutex};

    use axum::extract::State;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::Json;

    use super::*;
    use crate::storage::Db;

    /// A service with OpenRouter's exchange: `good-code` with the verifier of the challenge it was told gives a key.
    #[derive(Clone, Default)]
    pub struct Service {
        pub challenge: Arc<Mutex<Option<String>>>,
        pub exchanges: Arc<Mutex<Vec<Value>>>,
        /// The answer to a good code in place of OpenRouter's (DuoWave's, with more than the key).
        pub answer: Arc<Mutex<Option<Value>>>,
    }

    pub const SERVICE_KEY: &str = "sk-or-v1-signed-in-key-5678";

    async fn exchange(State(service): State<Service>, Json(body): Json<Value>) -> axum::response::Response {
        service.exchanges.lock().unwrap().push(body.clone());
        let verifier = body["code_verifier"].as_str().unwrap_or_default();
        let expected = service.challenge.lock().unwrap().clone();
        if body["code"] == json!("old-code") {
            return (StatusCode::BAD_REQUEST, r#"{"error":{"code":"INVALID_CODE","message":"expired"}}"#)
                .into_response();
        }
        if body["code"] == json!("busy-code") {
            return (StatusCode::SERVICE_UNAVAILABLE, r#"{"error":{"code":"SERVICE_BUSY","message":"busy"}}"#)
                .into_response();
        }
        if body["code"] == json!("many-keys") {
            return (StatusCode::CONFLICT, r#"{"error":{"code":"KEY_LIMIT","message":"five keys"}}"#).into_response();
        }
        if body["code"] == json!("hub-limit") {
            return (StatusCode::CONFLICT, r#"{"error":{"code":"HUB_LIMIT","message":"one home"}}"#).into_response();
        }
        if body["code"] == json!("relay-down") {
            return (StatusCode::SERVICE_UNAVAILABLE, r#"{"error":{"code":"HUBS_UNAVAILABLE","message":"relay"}}"#)
                .into_response();
        }
        for (code, reason) in [("name-taken", "taken"), ("name-soon", "too_soon"), ("name-form", "form")] {
            if body["code"] == json!(code) {
                let refused = json!({ "error": { "code": "HUB_NAME_REFUSED", "message": "no", "reason": reason } });
                return (StatusCode::CONFLICT, Json(refused)).into_response();
            }
        }
        // The relay did not answer the first time only: the same code goes through on the next try.
        let once = body["code"] == json!("relay-once");
        if once
            && service.exchanges.lock().unwrap().iter().filter(|sent| sent["code"] == json!("relay-once")).count() == 1
        {
            return (StatusCode::SERVICE_UNAVAILABLE, r#"{"error":{"code":"HUBS_UNAVAILABLE","message":"relay"}}"#)
                .into_response();
        }
        if (body["code"] != json!("good-code") && !once) || Some(challenge(verifier)) != expected {
            return (StatusCode::FORBIDDEN, r#"{"error":{"message":"Invalid code or code_verifier"}}"#).into_response();
        }
        let answer = service.answer.lock().unwrap().clone();
        Json(answer.unwrap_or_else(|| json!({ "key": SERVICE_KEY, "user_id": "user_1" }))).into_response()
    }

    /// The service on a free port, and its sign-in as a preset would name it.
    pub async fn service() -> (Service, SignIn) {
        let service = Service::default();
        let app =
            axum::Router::new().route("/api/v1/auth/keys", axum::routing::post(exchange)).with_state(service.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let flow = Flow::KeyExchange {
            authorize: Box::leak(format!("{base}/auth").into_boxed_str()),
            exchange: Box::leak(format!("{base}/api/v1/auth/keys").into_boxed_str()),
            extras: true,
        };
        (service, SignIn { with: "Fake", label: None, flow })
    }

    /// The service learns the challenge of a page, as its own sign-in page would.
    pub fn shown(service: &Service, url: &str) {
        *service.challenge.lock().unwrap() = param(url, "code_challenge");
    }

    pub fn param(url: &str, name: &str) -> Option<String> {
        url::Url::parse(url).unwrap().query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned())
    }

    fn provider() -> Target {
        Target::Provider { id: "openrouter".into(), created_at: "2026-11-12T10:00:00.000Z".into() }
    }

    /// The fake service as the DuoWave site's page and exchange for a hub's relay key.
    async fn relay_site() -> (Service, SignIn) {
        let (service, sign_in) = service().await;
        let Flow::KeyExchange { authorize, exchange, .. } = sign_in.flow else { unreachable!("a key's flow") };
        (service, SignIn { with: "DuoWave", label: None, flow: Flow::RelayKey { authorize, exchange } })
    }

    const RELAY_KEY: &str = "00041061050R3GG28A1C60T3GF";

    /// The helpers as the gateway sets them: what they were given, and their answer.
    #[derive(Default)]
    struct Relays(Mutex<Vec<(String, String)>>);

    impl OutsideRelay for Relays {
        fn connect(&self, grant: RelayGrant, _: Option<Actor>) -> BoxFuture<'static, Result<Delivered, ApiError>> {
            self.0.lock().unwrap().push((grant.key, grant.relay_url));
            Box::pin(async { Ok(Delivered { title: "DuoWave".into(), note: Some("connected".into()) }) })
        }
    }

    #[tokio::test]
    async fn a_relay_key_goes_to_the_helpers_and_nothing_else_does() {
        let grant = || RelayGrant { key: RELAY_KEY.into(), relay_url: RELAY_ADDRESS.into(), name: None };
        let (engine, _) = engine();
        // Before the gateway set the helpers: nobody to pair with.
        assert!(engine.to_outside(Credential::Relay(grant()), None).await.is_err());
        let relays = Arc::new(Relays::default());
        engine.set_outside(relays.clone());
        let delivered = engine.to_outside(Credential::Relay(grant()), None).await.unwrap();
        assert_eq!(delivered.note.as_deref(), Some("connected"));
        assert_eq!(*relays.0.lock().unwrap(), vec![(RELAY_KEY.to_string(), RELAY_ADDRESS.to_string())]);
        let key = KeyGrant::of(&json!({ "key": "sk-or-v1-abc" }), "https://openrouter.ai/api/v1/auth/keys", "Fake");
        assert!(
            engine.to_outside(Credential::Key(key.unwrap()), None).await.is_err(),
            "a provider's key is no relay's"
        );
        assert_eq!(relays.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_relay_comes_only_from_duowaves_domain_over_https() {
        assert_eq!(relay_address("https://relay.duowave.app").as_deref(), Some("https://relay.duowave.app"));
        assert_eq!(relay_address(" https://relay.duowave.app/ ").as_deref(), Some("https://relay.duowave.app"));
        assert_eq!(relay_address("https://eu.duowave.app:8443").as_deref(), Some("https://eu.duowave.app:8443"));
        for forged in [
            "http://relay.duowave.app",
            "https://relay.duowave.app.evil.example",
            "https://evilduowave.app",
            "https://relay.duowave.me",
            "https://user@relay.duowave.app",
            "https://relay.duowave.app/home",
            "https://relay.duowave.app/?x=1",
            "https://relay.duowave.app/#x",
            "relay.duowave.app",
        ] {
            assert_eq!(relay_address(forged), None, "{forged}");
        }
    }

    #[test]
    fn a_relay_grant_holds_its_key_and_duowaves_relay_only() {
        let answer = json!({ "key": RELAY_KEY, "relay_url": "https://relay.duowave.app/", "name": "masha" });
        let grant = RelayGrant::of(&answer).unwrap();
        assert_eq!(grant.key, RELAY_KEY);
        assert_eq!(grant.relay_url, "https://relay.duowave.app");
        assert_eq!(grant.name.as_deref(), Some("masha"));
        // An answer that names no relay: DuoWave's own.
        assert_eq!(RelayGrant::of(&json!({ "key": RELAY_KEY })).unwrap().relay_url, RELAY_ADDRESS);
        // A relay elsewhere, no key, a key that is no token: nothing to pair with.
        assert!(RelayGrant::of(&json!({ "key": RELAY_KEY, "relay_url": "https://relay.evil.example" })).is_none());
        assert!(RelayGrant::of(&json!({ "relay_url": RELAY_ADDRESS })).is_none());
        assert!(RelayGrant::of(&json!({ "key": "two words" })).is_none());
    }

    #[test]
    fn the_relay_page_takes_the_hubs_name_and_never_an_invitation() {
        let (engine, _) = engine();
        let extra = Extra { invite: Some("s_OfxFjzLq".into()), client: Some("MacBook".into()) };
        let here = engine.start(&RELAY_SIGN_IN, Target::Outside, true, &extra).unwrap();
        assert!(here.url.starts_with("https://my.duowave.app/connect/hub?"), "{}", here.url);
        assert_eq!(param(&here.url, "callback_url").as_deref(), Some("http://localhost:7780/api/v1/oauth/callback"));
        assert_eq!(param(&here.url, "state").as_deref(), Some(here.id.as_str()));
        assert_eq!(param(&here.url, "code_challenge").map(|c| c.len()), Some(43));
        assert_eq!(param(&here.url, "code_challenge_method").as_deref(), Some("S256"));
        assert_eq!(param(&here.url, "client").as_deref(), Some("MacBook"));
        assert_eq!(param(&here.url, "start"), None);
        assert_eq!(here.mode, Return::Here);
        // The panel on another device: no return, the site shows the key for the panel's field.
        let away = engine.start(&RELAY_SIGN_IN, Target::Outside, false, &extra).unwrap();
        assert_eq!((param(&away.url, "callback_url"), param(&away.url, "state")), (None, None));
        assert_eq!(away.mode, Return::Code);
    }

    #[tokio::test]
    async fn the_relay_keys_exchange_gives_the_key_and_the_sites_refusals_in_our_words() {
        let (service, sign_in) = relay_site().await;
        let (engine, _) = engine();
        *service.answer.lock().unwrap() = Some(json!({
            "key": RELAY_KEY, "relay_url": "https://relay.duowave.app", "name": "masha",
            "url": "https://masha.duowave.me/panel/", "expires_at": "2026-12-15T12:00:00.000Z"
        }));
        let started = engine.start(&sign_in, Target::Outside, true, &Extra::default()).unwrap();
        shown(&service, &started.url);
        let taken = engine.take(&started.id).unwrap();
        let given = Given { code: "good-code".into(), client_id: None };
        let Ok(Credential::Relay(grant)) = engine.exchange(&taken, &given).await else { panic!("a relay key") };
        assert_eq!((grant.key.as_str(), grant.relay_url.as_str()), (RELAY_KEY, RELAY_ADDRESS));
        assert_eq!(service.exchanges.lock().unwrap()[0]["code_challenge_method"], json!("S256"));

        // A code the site spent is not tried again; a site that could not do it now is, twice, within the code's life.
        for (code, status, words, tries) in [
            ("hub-limit", 409, "уже есть хаб", 1),
            ("name-taken", 409, "только что заняли", 1),
            ("name-soon", 409, "раз в 30 дней", 1),
            ("name-form", 409, "Такое имя хаба взять нельзя", 1),
            ("old-code", 400, "устарела", 1),
            ("relay-down", 503, "не может подключить хаб", 3),
        ] {
            let before = service.exchanges.lock().unwrap().len();
            let started = engine.start(&sign_in, Target::Outside, true, &Extra::default()).unwrap();
            shown(&service, &started.url);
            let taken = engine.take(&started.id).unwrap();
            let Err(refused) = engine.exchange(&taken, &Given { code: code.into(), client_id: None }).await else {
                panic!("{code} is refused")
            };
            assert_eq!(refused.status.as_u16(), status, "{code}");
            assert!(refused.message.contains(words), "{code}: {}", refused.message);
            assert_eq!(service.exchanges.lock().unwrap().len() - before, tries, "{code}: tries");
        }

        let started = engine.start(&sign_in, Target::Outside, true, &Extra::default()).unwrap();
        shown(&service, &started.url);
        let taken = engine.take(&started.id).unwrap();
        let given = Given { code: "relay-once".into(), client_id: None };
        let Ok(Credential::Relay(grant)) = engine.exchange(&taken, &given).await else { panic!("the second try") };
        assert_eq!(grant.key, RELAY_KEY);
    }

    #[tokio::test]
    async fn no_answer_at_all_is_tried_again_and_said_as_a_site_that_cannot_connect_now() {
        // A port nobody listens on: the exchange is not reached.
        let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = free.local_addr().unwrap();
        drop(free);
        let exchange: &'static str = Box::leak(format!("http://{address}/v1/hubs/keys").into_boxed_str());
        let sign_in = SignIn { with: "DuoWave", label: None, flow: Flow::RelayKey { authorize: exchange, exchange } };
        let (engine, _) = engine();
        let started = engine.start(&sign_in, Target::Outside, true, &Extra::default()).unwrap();
        let taken = engine.take(&started.id).unwrap();
        let Err(refused) = engine.exchange(&taken, &Given { code: "good-code".into(), client_id: None }).await else {
            panic!("nobody answered")
        };
        assert_eq!(refused.status.as_u16(), 503);
        assert!(refused.message.contains("не может подключить хаб"), "{}", refused.message);
    }

    pub fn engine() -> (OAuthService, Arc<SecretsService>) {
        let secrets = Arc::new(SecretsService::new(Arc::new(Db::memory()), None).unwrap());
        (OAuthService::new(7780, secrets.clone()), secrets)
    }

    #[test]
    fn makes_the_challenge_as_rfc_7636_does() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let made = verifier();
        assert_eq!(made.len(), 43);
        assert_ne!(made, verifier());
    }

    #[test]
    fn returns_to_this_computer() {
        assert_eq!(return_url(7780, CALLBACK_PATH), "http://localhost:7780/api/v1/oauth/callback");
        assert_eq!(return_url(80, "/x"), "http://localhost/x");
        assert_eq!(loopback_url(7780, "/auth/callback"), "http://127.0.0.1:7780/auth/callback");
        assert_eq!(loopback_url(80, "/auth/callback"), "http://127.0.0.1/auth/callback");
    }

    #[test]
    fn sends_the_owner_back_here_or_asks_the_page_for_a_code() {
        let (engine, _) = engine();
        let sign_in = SignIn {
            with: "OpenRouter",
            label: None,
            flow: Flow::KeyExchange {
                authorize: "https://openrouter.ai/auth",
                exchange: "https://openrouter.ai/api/v1/auth/keys",
                extras: false,
            },
        };
        let here = engine.start(&sign_in, provider(), true, &Extra::default()).unwrap();
        assert!(here.url.starts_with("https://openrouter.ai/auth?"), "{}", here.url);
        assert_eq!(param(&here.url, "callback_url").as_deref(), Some("http://localhost:7780/api/v1/oauth/callback"));
        assert_eq!(param(&here.url, "state"), Some(here.id.clone()));
        assert_eq!(param(&here.url, "code_challenge_method").as_deref(), Some("S256"));
        assert_eq!(param(&here.url, "code_challenge").map(|c| c.len()), Some(43));
        assert_eq!(param(&here.url, "key_label").as_deref(), Some("DuoWave"));
        assert_eq!((here.id.len(), here.mode), (32, Return::Here));

        let code = engine.start(&sign_in, provider(), false, &Extra::default()).unwrap();
        assert_eq!((param(&code.url, "callback_url"), param(&code.url, "state")), (None, None));
        assert!(param(&code.url, "code_challenge").is_some());
        assert_ne!(code.id, here.id);
        assert_eq!(engine.status(&code.id), Some(SignInStatus::Waiting));
        assert_eq!(serde_json::to_value(&code).unwrap()["mode"], json!("code"));
        assert_eq!(serde_json::to_value(sign_in).unwrap(), json!({"with": "OpenRouter"}));
    }

    #[tokio::test]
    async fn exchanges_the_code_once_with_the_verifier_of_its_challenge() {
        let (service, sign_in) = service().await;
        let (engine, _) = engine();
        let started = engine.start(&sign_in, provider(), false, &Extra::default()).unwrap();
        shown(&service, &started.url);

        let taken = engine.take(&started.id).unwrap();
        assert_eq!(engine.status(&started.id), Some(SignInStatus::Working));
        assert_eq!(engine.take(&started.id).err().unwrap().message, "Вход уже завершается — подождите.");
        let given = Given { code: "good-code".into(), client_id: None };
        let Ok(Credential::Key(grant)) = engine.exchange(&taken, &given).await else { panic!("a key") };
        assert_eq!(grant.key, SERVICE_KEY);
        // OpenRouter answers the key only: nothing else to apply.
        assert!(grant.base_url.is_none() && grant.models.is_empty() && grant.fast.is_none() && grant.access.is_none());
        let sent = service.exchanges.lock().unwrap()[0].clone();
        assert_eq!(sent["code_challenge_method"], json!("S256"));
        engine.settle(&started.id, &Ok(Delivered { title: "OpenRouter".into(), note: None }));
        assert_eq!(engine.status(&started.id), Some(SignInStatus::Done { title: "OpenRouter".into(), note: None }));
        assert_eq!(engine.take(&started.id).err().unwrap().message, "Вход уже выполнен.");
        assert!(engine.take("forged").err().unwrap().message.contains("устарел"));
    }

    #[tokio::test]
    async fn a_code_the_service_refuses_brings_nothing_and_the_owner_reads_why_in_our_words() {
        let (service, sign_in) = service().await;
        let (engine, _) = engine();
        let started = engine.start(&sign_in, provider(), true, &Extra::default()).unwrap();
        shown(&service, &started.url);
        let taken = engine.take(&started.id).unwrap();
        let given = Given { code: "stolen-code".into(), client_id: None };
        let Err(refused) = engine.exchange(&taken, &given).await else { panic!("refused") };
        assert_eq!(refused.message, "Войти не получилось: сервис Fake не подтвердил вход. Нажмите «Войти» ещё раз.");
        assert!(!refused.message.contains("Invalid"));
        engine.settle(&started.id, &Err(refused));
        assert!(matches!(engine.status(&started.id), Some(SignInStatus::Failed { .. })));
        assert!(engine.take(&started.id).err().unwrap().message.contains("устарел"));
    }

    #[test]
    fn takes_only_plain_tokens() {
        assert!(plain_token("sk-or-v1-abc", 512));
        assert!(!plain_token("", 512));
        assert!(!plain_token("two words", 512));
        assert!(!plain_token("line\nbreak", 512));
        assert!(!plain_token("ключ", 512));
        assert!(!plain_token(&"x".repeat(513), 512));
    }

    /// DuoWave's answer to a good code (app-connect.md).
    pub fn duowave_answer() -> Value {
        json!({
            "key": "dw-test-key-1234",
            "key_id": "6b1c",
            "base_url": "https://api.duowave.dev/v1",
            "anthropic_base_url": "https://api.duowave.dev",
            "models": [
                { "name": "duowave-smart", "title": "DuoWave Smart", "context_window": 200000,
                  "capabilities": { "tools": true, "vision": false, "reasoning": true } },
                { "name": "duowave-fast", "title": "DuoWave Fast" },
                { "name": "two words" },
                { "title": "no name" }
            ],
            "defaults": { "fast_model": "duowave-fast", "smart_model": "duowave-smart" },
            "access": { "active": true, "tier": "trial", "plan_title": "Пробная неделя", "ends_at": "2026-11-27T01:15:00.000Z" }
        })
    }

    #[test]
    fn the_invitation_and_the_device_go_only_to_a_service_that_takes_them() {
        let (engine, _) = engine();
        let ours = SignIn {
            with: "DuoWave",
            label: None,
            flow: Flow::KeyExchange {
                authorize: "https://my.duowave.app/connect",
                exchange: "https://api.duowave.dev/v1/auth/keys",
                extras: true,
            },
        };
        let extra = Extra { invite: Some("s_OfxFjzLq".into()), client: Some("  Mac\u{7}Book Pro  ".into()) };
        let started = engine.start(&ours, provider(), true, &extra).unwrap();
        assert_eq!(param(&started.url, "start").as_deref(), Some("s_OfxFjzLq"));
        assert_eq!(param(&started.url, "client").as_deref(), Some("MacBook Pro"));
        assert!(param(&started.url, "callback_url").is_some());

        // A code that is not one, a name too long: the code stays out, the name is cut.
        let odd = Extra { invite: Some("s_<script>".into()), client: Some("x".repeat(60)) };
        let started = engine.start(&ours, provider(), false, &odd).unwrap();
        assert_eq!(param(&started.url, "start"), None);
        assert_eq!(param(&started.url, "client").map(|name| name.len()), Some(CLIENT_MAX));

        // Another's service never learns the invitation.
        let theirs = SignIn {
            with: "OpenRouter",
            label: None,
            flow: Flow::KeyExchange {
                authorize: "https://openrouter.ai/auth",
                exchange: "https://openrouter.ai/api/v1/auth/keys",
                extras: false,
            },
        };
        let started = engine.start(&theirs, provider(), true, &extra).unwrap();
        assert_eq!((param(&started.url, "start"), param(&started.url, "client")), (None, None));
    }

    #[test]
    fn takes_an_address_only_in_the_exchanges_domain_and_over_https() {
        let exchange = "https://api.duowave.dev/v1/auth/keys";
        assert_eq!(
            trusted_base(exchange, "https://api.duowave.dev/v1/").as_deref(),
            Some("https://api.duowave.dev/v1")
        );
        assert_eq!(
            trusted_base(exchange, "https://eu.api.duowave.dev/v1").as_deref(),
            Some("https://eu.api.duowave.dev/v1")
        );
        assert_eq!(trusted_base(exchange, "https://duowave.dev/v1").as_deref(), Some("https://duowave.dev/v1"));
        assert_eq!(trusted_base(exchange, "http://api.duowave.dev/v1"), None);
        assert_eq!(trusted_base(exchange, "https://evil.example/v1"), None);
        assert_eq!(trusted_base(exchange, "https://duowave.dev.evil.example/v1"), None);
        assert_eq!(trusted_base(exchange, "https://user:pw@api.duowave.dev/v1"), None);
        assert_eq!(trusted_base(exchange, "not an address"), None);
        assert!(invite_code("s_OfxFjzLq") && invite_code("a-b_9") && !invite_code("") && !invite_code("s x"));
        assert!(!invite_code(&"a".repeat(65)));
    }

    #[test]
    fn reads_duowaves_answer_and_leaves_what_it_does_not_name() {
        let exchange = "https://api.duowave.dev/v1/auth/keys";
        let grant = KeyGrant::of(&duowave_answer(), exchange, "DuoWave").unwrap();
        assert_eq!(grant.key, "dw-test-key-1234");
        assert_eq!(grant.base_url.as_deref(), Some("https://api.duowave.dev/v1"));
        assert_eq!(grant.models, ["duowave-smart", "duowave-fast"]);
        assert_eq!(grant.seeing.as_deref(), Some(&[][..]), "duowave-smart says it does not see");
        assert_eq!((grant.fast.as_deref(), grant.smart.as_deref()), (Some("duowave-fast"), Some("duowave-smart")));
        assert_eq!(
            grant.access,
            Some(GrantAccess {
                active: true,
                tier: Some("trial".into()),
                plan: Some("Пробная неделя".into()),
                ends_at: Some("2026-11-27T01:15:00.000Z".into())
            })
        );

        let mut answer = duowave_answer();
        answer["defaults"] = json!({ "fast_model": null });
        answer["models"] = json!([]);
        answer["access"] = json!({ "active": false, "ends_at": "soon" });
        answer["base_url"] = json!("https://elsewhere.example/v1");
        let grant = KeyGrant::of(&answer, exchange, "DuoWave").unwrap();
        assert_eq!((grant.fast, grant.smart), (None, None));
        assert!(grant.models.is_empty() && grant.base_url.is_none());
        assert_eq!(grant.access, Some(GrantAccess { active: false, tier: None, plan: None, ends_at: None }));
        assert!(KeyGrant::of(&json!({ "key": "two words" }), exchange, "DuoWave").is_none());
    }

    #[tokio::test]
    async fn an_old_code_or_too_many_keys_is_said_in_our_words() {
        let (service, sign_in) = service().await;
        let (engine, _) = engine();
        for (code, words) in [
            ("old-code", "Ссылка устарела. Нажмите ещё раз."),
            ("busy-code", "Сервис Fake сейчас занят. Нажмите ещё раз через минуту."),
            ("many-keys", "У вас слишком много ключей. Удалите лишний в кабинете Fake и подключите снова."),
        ] {
            let started = engine.start(&sign_in, provider(), false, &Extra::default()).unwrap();
            shown(&service, &started.url);
            let taken = engine.take(&started.id).unwrap();
            let refused = engine.exchange(&taken, &Given { code: code.into(), client_id: None }).await.err().unwrap();
            assert_eq!(refused.message, words);
        }
    }

    /// ChatGPT's way, against a service of our own: tokens.rs's issuer answers the code too.
    fn token_sign_in(base: &str) -> SignIn {
        SignIn { with: "ChatGPT", label: Some("Continue with ChatGPT"), flow: Flow::Tokens(tokens::tests::flow(base)) }
    }

    fn chatgpt() -> Target {
        Target::Provider { id: "chatgpt".into(), created_at: "2026-11-12T10:00:00.000Z".into() }
    }

    #[test]
    fn registers_at_the_first_sign_in_and_signs_in_again_with_the_issued_client() {
        let (engine, secrets) = engine();
        let sign_in = token_sign_in("https://auth.example");
        let first = engine.start(&sign_in, chatgpt(), true, &Extra::default()).unwrap();
        let get = |name: &str| param(&first.url, name);
        assert!(first.url.starts_with("https://auth.example/authorize?"), "{}", first.url);
        assert_eq!(get("client_id").as_deref(), Some("dynamic_agent_client"));
        assert_eq!(get("agent_name_hint").as_deref(), Some("DuoWave"));
        assert_eq!(get("redirect_uri").as_deref(), Some("http://127.0.0.1:7780/auth/callback"));
        assert_eq!(get("response_type").as_deref(), Some("code"));
        assert_eq!(get("scope").as_deref(), Some("openid email offline_access plan.use"));
        assert_eq!(get("resource").as_deref(), Some("https://api.example/v1"));
        assert_eq!(get("state"), Some(first.id.clone()));
        assert_eq!(get("nonce").map(|nonce| nonce.len()), Some(32));
        assert_eq!(get("code_challenge_method").as_deref(), Some("S256"));
        let host = get("ext_agent_host_id").unwrap();
        assert!(host.starts_with("urn:uuid:"), "{host}");
        assert_eq!(first.mode, Return::Here);
        assert_eq!(engine.start(&sign_in, chatgpt(), false, &Extra::default()).unwrap().mode, Return::Address);
        assert_eq!(
            serde_json::to_value(sign_in).unwrap(),
            json!({"with": "ChatGPT", "label": "Continue with ChatGPT", "keyless": true})
        );

        // Signed in once: the next sign-in goes with the issued client and says whose it was; the host stays the same.
        let earlier = TokenRecord {
            client_id: "oaiapp_1".into(),
            id_token: "earlier.id.token".into(),
            email: Some("owner@example.com".into()),
            ..TokenRecord::default()
        };
        secrets.set("oauth:llm:chatgpt", Some(&serde_json::to_string(&earlier).unwrap())).unwrap();
        let again = engine.start(&sign_in, chatgpt(), true, &Extra::default()).unwrap();
        let get = |name: &str| param(&again.url, name);
        assert_eq!(get("client_id").as_deref(), Some("oaiapp_1"));
        assert_eq!(get("agent_name_hint"), None);
        assert_eq!(get("id_token_hint").as_deref(), Some("earlier.id.token"));
        assert_eq!(get("login_hint").as_deref(), Some("owner@example.com"));
        assert_eq!(get("ext_agent_host_id"), Some(host));
        assert!(!secrets.ids("oauth:host").is_empty() && !secrets.ids("llm:").iter().any(|id| id.contains("oauth")));
    }

    #[tokio::test]
    async fn the_registration_brings_tokens_for_the_client_it_names_and_only_with_the_plan() {
        let (issuer, base) = tokens::tests::issuer().await;
        let (engine, _) = engine();
        let sign_in = token_sign_in(&base);
        let started = engine.start(&sign_in, chatgpt(), true, &Extra::default()).unwrap();
        *issuer.nonce.lock().unwrap() = param(&started.url, "nonce");

        // A registration that names no client is not one.
        let taken = engine.take(&started.id).unwrap();
        let nameless = engine.exchange(&taken, &Given { code: "good-code".into(), client_id: None }).await;
        assert!(nameless.err().unwrap().message.contains("не подтвердил вход"));

        let started = engine.start(&sign_in, chatgpt(), true, &Extra::default()).unwrap();
        *issuer.nonce.lock().unwrap() = param(&started.url, "nonce");
        let taken = engine.take(&started.id).unwrap();
        let given = Given { code: "good-code".into(), client_id: Some("oaiapp_9".into()) };
        let Ok(Credential::Tokens(record)) = engine.exchange(&taken, &given).await else { panic!("tokens") };
        assert_eq!((record.client_id.as_str(), record.access_token.as_str()), ("oaiapp_9", "access-code"));
        assert_eq!(
            (record.refresh_token.as_str(), record.email.as_deref()),
            ("refresh-code", Some("owner@example.com"))
        );
        let form = issuer.forms.lock().unwrap().last().unwrap().clone();
        let field = |name: &str| form.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone());
        assert_eq!(field("grant_type").as_deref(), Some("authorization_code"));
        assert_eq!(field("client_id").as_deref(), Some("oaiapp_9"));
        assert_eq!(field("redirect_uri").as_deref(), Some("http://127.0.0.1:7780/auth/callback"));
        assert_eq!(field("resource").as_deref(), Some("https://api.example/v1"));
        assert_eq!(field("code_verifier").map(|verifier| challenge(&verifier)), param(&started.url, "code_challenge"));

        // The plan not granted: no tokens, and the owner reads what to do.
        *issuer.scope.lock().unwrap() = Some("openid email offline_access".into());
        let started = engine.start(&sign_in, chatgpt(), true, &Extra::default()).unwrap();
        *issuer.nonce.lock().unwrap() = param(&started.url, "nonce");
        let taken = engine.take(&started.id).unwrap();
        let given = Given { code: "good-code".into(), client_id: Some("oaiapp_9".into()) };
        let refused = engine.exchange(&taken, &given).await.err().unwrap();
        assert!(refused.message.contains("без разрешения отвечать из подписки"), "{}", refused.message);
    }
}
