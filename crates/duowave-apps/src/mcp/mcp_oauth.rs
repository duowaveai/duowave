//! Signing in to a server in the cloud (Todoist, Notion): the gateway is the OAuth client. The SDK (rmcp) does the
//! protocol — discovery, the client, PKCE, the code exchange, refreshing; this module keeps what it must remember
//! sealed among the secrets (`mcp:<id>:oauth:tokens`: the tokens, the client id and the issuer that minted them) and
//! sends the OAuth requests over the gateway's own TLS. The return comes to localhost: on this computer the browser
//! lands on the gateway by itself; from a phone the owner pastes the address the browser could not open.
//!
//! The client is the first way that works (docs/plans/connections.md, §1 «Sign-in»): the hub registers itself (the
//! one of an earlier sign-in at the same authorization server, a dynamic registration, or — at a server with no
//! registration, ElevenLabs — DuoWave's client document on the site; a service that gives the registered client a
//! secret has it sealed too, `mcp:<id>:oauth:client`, for its refreshes); DuoWave's app registered at the service, by
//! itself where it keeps no secret and through DuoWave's sign-in exchange where it does (decision 18, off until a
//! release carries the exchange's address); or «Свой ключ», the person's own app at the service
//! (`mcp:<id>:oauth:own_key`, sealed like the tokens).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use rmcp::transport::auth::{
    AuthClient, AuthError, AuthorizationManager, AuthorizationMetadata, AuthorizationRequest, AuthorizationSession,
    CredentialStore, OAuthClientConfig, OAuthHttpClient, OAuthHttpClientError, OAuthHttpClientFuture,
    OAuthHttpRedirectPolicy, OAuthHttpRequest, StoredCredentials,
};
use serde::{Deserialize, Serialize};

use crate::secrets::SecretsService;
use crate::utils::http::client_builder;

const CLIENT_NAME: &str = "DuoWave";
/// DuoWave's client document (CIMD, SEP-991): its address is the client id at an authorization server that has no
/// registration but reads such documents. It lists one return, `http://localhost:7780/api/v1/mcp/oauth/callback`
/// (the default port). A Cloudflare Worker of its own serves it (scripts/release/cloudflare/metadata-worker.mjs), on a
/// product host of duowave.app, not the landing site: the address is built into every release.
pub const CLIENT_METADATA_URL: &str = "https://metadata.duowave.app/oauth/client-metadata.json";
/// An OAuth request's longest wait, as the SDK's own client has it.
const OAUTH_TIMEOUT: Duration = Duration::from_secs(30);
/// The largest OAuth answer read (metadata, a registration, tokens).
const BODY_LIMIT: usize = 1024 * 1024;

pub fn prefix(server_id: &str) -> String {
    format!("mcp:{server_id}:oauth:")
}

fn tokens_id(server_id: &str) -> String {
    format!("{}tokens", prefix(server_id))
}

/// Whether a server has tokens of a past sign-in.
pub fn signed_in(secrets: &SecretsService, server_id: &str) -> bool {
    secrets.has(&tokens_id(server_id))
}

/// Forgets a server's tokens: its client changed («Свой ключ» given or taken away), so they are no longer its.
pub fn sign_out(secrets: &SecretsService, server_id: &str) -> Result<(), crate::platform::http::ApiError> {
    secrets.delete(&tokens_id(server_id))
}

/// Forgets a server's tokens and the client it registered: it is another server now (the person's own address changed).
pub fn forget_sign_in(secrets: &SecretsService, server_id: &str) -> Result<(), crate::platform::http::ApiError> {
    secrets.delete(&client_id(server_id))?;
    sign_out(secrets, server_id)
}

fn client_id(server_id: &str) -> String {
    format!("{}client", prefix(server_id))
}

/// A client the hub registered whose service gave it a secret, sealed (docs/plans/connections.md, «Open», 7). The
/// tokens' store keeps the client's id only, and a service that takes no client without its secret (Make, Plane) then
/// refused the refresh: the person signed in again each time the token ended.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Registered {
    client_id: String,
    client_secret: String,
    /// How the service takes the secret: `client_secret_basic` or `client_secret_post`.
    method: String,
    /// The authorization server it was registered at, and the return it was registered with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    issuer: Option<String>,
    callback: String,
    /// When the secret ends, in seconds since 1970; none — never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expires_at: Option<u64>,
}

impl std::fmt::Debug for Registered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registered").field("client_id", &self.client_id).finish_non_exhaustive()
    }
}

impl Registered {
    /// The client a server registered at its last sign-in, if the service gave it a secret.
    fn of(secrets: &SecretsService, server_id: &str) -> Option<Registered> {
        serde_json::from_str(&secrets.get(&client_id(server_id))?).ok()
    }

    fn ended(&self) -> bool {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        self.expires_at.is_some_and(|end| end <= now)
    }
}

fn own_key_id(server_id: &str) -> String {
    format!("{}own_key", prefix(server_id))
}

/// «Свой ключ»: the client id of an app the person made in their own account at the service, and its secret where the
/// service wants one. Sealed among the secrets; never in a view, an event or a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnKeyValue {
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    /// The directory the app is in, where the service has them (Microsoft's tenant: its id or domain, `organizations`,
    /// `consumers`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tenant: Option<String>,
}

impl std::fmt::Debug for OwnKeyValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OwnKeyValue").field("client_id", &self.client_id).finish_non_exhaustive()
    }
}

/// A server's «Свой ключ», if the person gave one.
pub fn own_key(secrets: &SecretsService, server_id: &str) -> Option<OwnKeyValue> {
    serde_json::from_str(&secrets.get(&own_key_id(server_id))?).ok()
}

/// Seals a server's «Свой ключ» (None takes it away). Its tokens were of another client: they are forgotten.
pub fn set_own_key(
    secrets: &SecretsService,
    server_id: &str,
    key: Option<&OwnKeyValue>,
) -> Result<(), crate::platform::http::ApiError> {
    match key {
        Some(key) => {
            let text = serde_json::to_string(key)
                .map_err(|error| crate::platform::http::ApiError::internal(error.to_string()))?;
            secrets.set(&own_key_id(server_id), Some(&text))?;
        }
        None => secrets.delete(&own_key_id(server_id))?,
    }
    sign_out(secrets, server_id)
}

/// How the hub signs in to a server (docs/plans/connections.md, §1 «Sign-in»).
#[derive(Clone, Default, PartialEq, Eq)]
pub enum Way {
    /// The hub registers itself: the client of an earlier sign-in, a dynamic registration, or our client document.
    #[default]
    Itself,
    /// DuoWave's app at the service, which keeps no secret (Google, Microsoft).
    Ours { client_id: String },
    /// DuoWave's app whose secret DuoWave's exchange keeps (decision 18): `provider` is the exchange's folder for this
    /// service, `https://<exchange>/<provider>/`, with its `return`, `token` and `revoke`.
    Exchange { client_id: String, provider: url::Url },
    /// The person's own app at the service.
    OwnKey(OwnKeyValue),
    /// The way it signed in with is gone (a release without the exchange): it signs in again.
    Gone,
}

impl std::fmt::Debug for Way {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl Way {
    /// Its name in the row and the events: `self`, `ours`, `exchange`, `own_key`.
    pub fn name(&self) -> &'static str {
        match self {
            Way::Itself => "self",
            Way::Ours { .. } => "ours",
            Way::Exchange { .. } => "exchange",
            Way::OwnKey(_) => "own_key",
            Way::Gone => "gone",
        }
    }
}

/// The state a sign-in through the exchange carries, `<port>.<nonce>`: the exchange sends the browser on to this
/// hub's port on localhost (sign-in-exchange.md, 0.3).
pub fn exchange_state(port: u16, state: &str) -> String {
    format!("{port}.{state}")
}

/// The hub's own state in a returned `<port>.<nonce>`; None when it has no port in front.
pub fn without_port(state: &str) -> Option<&str> {
    let (port, rest) = state.split_once('.')?;
    let port_ok = !port.is_empty()
        && !port.starts_with('0')
        && port.len() <= 5
        && port.parse::<u32>().is_ok_and(|port| (1..=65535).contains(&port));
    (port_ok && !rest.is_empty()).then_some(rest)
}

/// The server's metadata with the exchange in place of the service's token and revocation endpoints: the hub posts
/// its client id in the body and never a secret (sign-in-exchange.md, 0.5).
fn through_exchange(
    mut metadata: AuthorizationMetadata,
    provider: &url::Url,
) -> Result<AuthorizationMetadata, AuthError> {
    let at = |path: &str| {
        provider.join(path).map_err(|error| AuthError::OAuthError(format!("the exchange's address: {error}")))
    };
    metadata.token_endpoint = at("token")?.to_string();
    metadata.registration_endpoint = None;
    metadata.additional_fields.insert("revocation_endpoint".into(), serde_json::json!(at("revoke")?.to_string()));
    metadata.additional_fields.insert("token_endpoint_auth_methods_supported".into(), serde_json::json!(["none"]));
    Ok(metadata)
}

/// Asks the exchange to revoke a removed server's token (0.6): best effort, the hub forgets the tokens anyway.
pub async fn revoke_through_exchange(secrets: &SecretsService, server_id: &str, client_id: &str, provider: &url::Url) {
    let Some(stored) =
        secrets.get(&tokens_id(server_id)).and_then(|text| serde_json::from_str::<StoredCredentials>(&text).ok())
    else {
        return;
    };
    let Some(tokens) = stored.token_response.and_then(|tokens| serde_json::to_value(tokens).ok()) else { return };
    let token = |key: &str| tokens.get(key).and_then(serde_json::Value::as_str).map(str::to_string);
    let Some((token, hint)) = token("refresh_token")
        .map(|token| (token, "refresh_token"))
        .or_else(|| token("access_token").map(|token| (token, "access_token")))
    else {
        return;
    };
    let Ok(url) = provider.join("revoke") else { return };
    let form = [("token", token.as_str()), ("token_type_hint", hint), ("client_id", client_id)];
    let sent = crate::utils::http::client().post(url).timeout(OAUTH_TIMEOUT).form(&form).send().await;
    if let Err(error) = sent {
        tracing::info!(target: "mcp", "{server_id}: the exchange did not revoke the token: {}", secrets.redact(&error.to_string()));
    }
}

/// Where the authorization server sends the browser back: the gateway on this computer.
pub fn callback_url(port: u16) -> String {
    crate::oauth::return_url(port, "/api/v1/mcp/oauth/callback")
}

/// The tokens of a server, sealed: what rmcp keeps between sign-ins and refreshes.
pub struct SealedCredentials {
    secrets: Arc<SecretsService>,
    server_id: String,
}

impl SealedCredentials {
    pub fn new(secrets: Arc<SecretsService>, server_id: &str) -> SealedCredentials {
        SealedCredentials { secrets, server_id: server_id.to_string() }
    }

    fn read(&self) -> Option<StoredCredentials> {
        serde_json::from_str(&self.secrets.get(&tokens_id(&self.server_id))?).ok()
    }
}

fn store_error(error: impl std::fmt::Display) -> AuthError {
    AuthError::CredentialStoreError(error.to_string())
}

#[async_trait]
impl CredentialStore for SealedCredentials {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        Ok(self.read())
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        let text = serde_json::to_string(&credentials).map_err(store_error)?;
        self.secrets.set(&tokens_id(&self.server_id), Some(&text)).map_err(store_error)
    }

    async fn clear(&self) -> Result<(), AuthError> {
        self.secrets.delete(&tokens_id(&self.server_id)).map_err(store_error)
    }

    /// The service no longer takes the refresh token: the server waits for «Войти» again.
    async fn on_refresh_token_rejected(&self, _credentials: &StoredCredentials) -> Result<(), AuthError> {
        self.clear().await
    }
}

/// The OAuth requests over the gateway's TLS (the same on the station and a PC). A request the SDK asks not to
/// redirect (the code exchange, a refresh) never follows one: the code and the verifier go only where discovery said.
pub struct GatewayOAuthHttp {
    follow: reqwest::Client,
    stop: reqwest::Client,
}

impl GatewayOAuthHttp {
    pub fn new() -> Result<GatewayOAuthHttp, AuthError> {
        let build = |policy| {
            client_builder()
                .timeout(OAUTH_TIMEOUT)
                .redirect(policy)
                .build()
                .map_err(|error| AuthError::InternalError(error.to_string()))
        };
        Ok(GatewayOAuthHttp {
            follow: build(reqwest::redirect::Policy::limited(10))?,
            stop: build(reqwest::redirect::Policy::none())?,
        })
    }

    async fn send(
        &self,
        client: &reqwest::Client,
        request: axum::http::Request<Vec<u8>>,
    ) -> Result<axum::http::Response<Vec<u8>>, OAuthHttpClientError> {
        let request = reqwest::Request::try_from(request).map_err(|e| Box::new(e) as OAuthHttpClientError)?;
        let response = client.execute(request).await.map_err(|e| Box::new(e) as OAuthHttpClientError)?;
        let mut builder = axum::http::Response::builder().status(response.status()).version(response.version());
        for (name, value) in response.headers() {
            builder = builder.header(name, value);
        }
        let mut body = Vec::new();
        let mut chunks = response.bytes_stream();
        while let Some(chunk) = chunks.next().await {
            let chunk = chunk.map_err(|e| Box::new(e) as OAuthHttpClientError)?;
            if body.len() + chunk.len() > BODY_LIMIT {
                return Err("the OAuth answer is too large".into());
            }
            body.extend_from_slice(&chunk);
        }
        builder.body(body).map_err(|e| Box::new(e) as OAuthHttpClientError)
    }
}

impl OAuthHttpClient for GatewayOAuthHttp {
    fn execute(&self, request: OAuthHttpRequest) -> OAuthHttpClientFuture<'_> {
        Box::pin(async move {
            let OAuthHttpRequest { request, redirect_policy, .. } = request;
            let client = match redirect_policy {
                OAuthHttpRedirectPolicy::Stop => &self.stop,
                _ => &self.follow,
            };
            self.send(client, request).await
        })
    }
}

/// An authorization manager for a server: our HTTP, our sealed tokens.
async fn manager(url: &str, server_id: &str, secrets: &Arc<SecretsService>) -> Result<AuthorizationManager, AuthError> {
    let mut manager = AuthorizationManager::new_with_oauth_http_client(url, Arc::new(GatewayOAuthHttp::new()?)).await?;
    manager.set_credential_store(SealedCredentials::new(secrets.clone(), server_id));
    Ok(manager)
}

/// What a connection needs to sign its requests with a server's sealed tokens (refreshed when they run out).
#[derive(Clone)]
pub struct OAuthLink {
    pub server_id: String,
    secrets: Arc<SecretsService>,
    way: Way,
}

impl OAuthLink {
    pub fn new(server_id: &str, secrets: Arc<SecretsService>) -> OAuthLink {
        OAuthLink { server_id: server_id.to_string(), secrets, way: Way::Itself }
    }

    /// The way it signed in: refreshes go where its sign-in went, with its client.
    pub fn with_way(mut self, way: Way) -> OAuthLink {
        self.way = way;
        self
    }

    /// The HTTP client of the MCP requests with the tokens; AuthorizationRequired without a past sign-in.
    pub async fn client(&self, url: &str) -> Result<AuthClient<reqwest::Client>, AuthError> {
        let mut manager = manager(url, &self.server_id, &self.secrets).await?;
        match &self.way {
            Way::Gone => return Err(AuthError::AuthorizationRequired),
            Way::Exchange { provider, .. } => {
                let resolution = manager.resolve_metadata().await?;
                manager.set_metadata(through_exchange(resolution.metadata, provider)?);
            }
            Way::Itself | Way::Ours { .. } | Way::OwnKey(_) => {}
        }
        // The store keeps the client id, never a secret: the secret of the client the tokens were given to, the person's
        // app or the one the hub registered, goes with each refresh.
        let signed = SealedCredentials::new(self.secrets.clone(), &self.server_id).read().map(|kept| kept.client_id);
        let secret = match &self.way {
            Way::OwnKey(OwnKeyValue { client_id, client_secret: Some(secret), .. }) => {
                Some((client_id.clone(), secret.clone()))
            }
            Way::Itself => match Registered::of(&self.secrets, &self.server_id) {
                Some(kept) if signed.as_deref() == Some(kept.client_id.as_str()) => {
                    // Its secret has ended: no refresh would pass, the hub registers again at the next sign-in.
                    if kept.ended() {
                        return Err(AuthError::AuthorizationRequired);
                    }
                    let resolution = manager.resolve_metadata().await?;
                    manager.set_metadata(taking_the_secret(resolution.metadata, &kept.method));
                    Some((kept.client_id, kept.client_secret))
                }
                _ => None,
            },
            _ => None,
        };
        if !manager.initialize_from_store().await? {
            return Err(AuthError::AuthorizationRequired);
        }
        if let Some((client_id, secret)) = secret {
            manager.configure_client(OAuthClientConfig::new(client_id, url).with_client_secret(secret))?;
        }
        Ok(AuthClient::new(crate::utils::http::client(), manager))
    }

    /// A fresh access token, for the old SSE transport that sends it as a header.
    pub async fn access_token(&self, url: &str) -> Result<String, AuthError> {
        self.client(url).await?.get_access_token().await
    }
}

/// A sign-in begun: the code from the return finishes it with what discovery found.
pub struct PendingLogin {
    session: AuthorizationSession,
    /// The page to send the owner to.
    pub url: String,
    /// This sign-in's state: the return finds the sign-in by it (through the exchange, after the hub's port).
    pub state: String,
    /// How it signs in.
    pub way: Way,
    /// The client registered for this sign-in, to be sealed when it is finished: with its secret, or one without (the
    /// secret kept before is no longer its). None — nothing was registered.
    registered: Option<Option<Registered>>,
    secrets: Arc<SecretsService>,
    server_id: String,
}

impl PendingLogin {
    /// The code exchanged for tokens (the SDK checks the issuer the return names); the tokens are sealed. The client's
    /// secret first: tokens whose client lost its secret could not be refreshed.
    pub async fn finish(&self, code: &str, state: &str, issuer: Option<&str>) -> Result<(), AuthError> {
        match &self.registered {
            Some(Some(client)) => {
                let text = serde_json::to_string(client).map_err(store_error)?;
                self.secrets.set(&client_id(&self.server_id), Some(&text)).map_err(store_error)?;
            }
            Some(None) => self.secrets.delete(&client_id(&self.server_id)).map_err(store_error)?,
            None => {}
        }
        self.session.handle_callback_with_issuer(code, state, issuer).await.map(|_| ())
    }
}

/// How a token endpoint takes its clients.
const METHODS: &str = "token_endpoint_auth_methods_supported";
const PUBLIC: &str = "none";
const BASIC: &str = "client_secret_basic";
const POST: &str = "client_secret_post";

/// The way to send a secret to this service: as the SDK picks it, Basic unless only the body is listed.
fn secret_method(metadata: &AuthorizationMetadata) -> &'static str {
    let listed = metadata.additional_fields.get(METHODS).and_then(serde_json::Value::as_array);
    let lists = |method: &str| listed.is_some_and(|all| all.iter().any(|one| one.as_str() == Some(method)));
    if lists(POST) && !lists(BASIC) {
        POST
    } else {
        BASIC
    }
}

/// Whether the service takes a client with no secret: it says so, or says nothing.
fn takes_public(metadata: &AuthorizationMetadata) -> bool {
    let listed = metadata.additional_fields.get(METHODS).and_then(serde_json::Value::as_array);
    listed.is_none_or(|all| all.iter().any(|one| one.as_str() == Some(PUBLIC)))
}

/// The metadata with the one way this client sends its secret, so the SDK sends it so.
fn taking_the_secret(mut metadata: AuthorizationMetadata, method: &str) -> AuthorizationMetadata {
    metadata.additional_fields.insert(METHODS.into(), serde_json::json!([method]));
    metadata
}

/// The scopes a sign-in asks, as the SDK picks them: the card's, else the ones the server names; with the lasting access
/// where the service has it. A client is registered for the same ones.
fn scopes_asked(manager: &AuthorizationManager, metadata: &AuthorizationMetadata, card: &[String]) -> Vec<String> {
    const LASTING: &str = "offline_access";
    if card.is_empty() {
        return manager.select_scopes(None, &[]);
    }
    let mut scopes = card.to_vec();
    let has = |list: &[String]| list.iter().any(|scope| scope == LASTING);
    if !has(&scopes) && metadata.scopes_supported.as_deref().is_some_and(has) {
        scopes.push(LASTING.to_string());
    }
    scopes
}

/// What a registration gave: the client, and its secret where the service gave one.
struct Client {
    id: String,
    /// The secret, how the service takes it, and when it ends.
    secret: Option<(String, String, Option<u64>)>,
}

/// Registers the hub at an authorization server (RFC 7591) as a public client; where it lists only clients with a
/// secret, as one with a secret, and as a public one if it refuses that (it may give a secret all the same). The SDK
/// asks for a public client only and hands no secret over, so this request is the hub's own.
async fn register(
    metadata: &AuthorizationMetadata,
    endpoint: &str,
    callback: &str,
    scopes: &[String],
) -> Result<Client, AuthError> {
    let http = GatewayOAuthHttp::new()?;
    let with_secret = secret_method(metadata);
    if takes_public(metadata) {
        return register_as(&http, endpoint, callback, scopes, PUBLIC, with_secret).await;
    }
    match register_as(&http, endpoint, callback, scopes, with_secret, with_secret).await {
        Ok(client) => Ok(client),
        Err(_) => register_as(&http, endpoint, callback, scopes, PUBLIC, with_secret).await,
    }
}

async fn register_as(
    http: &GatewayOAuthHttp,
    endpoint: &str,
    callback: &str,
    scopes: &[String],
    method: &str,
    with_secret: &str,
) -> Result<Client, AuthError> {
    let failed = |error: String| AuthError::RegistrationFailed(error);
    let mut body = serde_json::json!({
        "client_name": CLIENT_NAME,
        "redirect_uris": [callback],
        "grant_types": ["authorization_code", "refresh_token"],
        "token_endpoint_auth_method": method,
        "response_types": ["code"],
        "application_type": "native",
    });
    if !scopes.is_empty() {
        body["scope"] = serde_json::json!(scopes.join(" "));
    }
    let request = axum::http::Request::builder()
        .method("POST")
        .uri(endpoint)
        .header(axum::http::header::CONTENT_TYPE, "application/json")
        .header(axum::http::header::ACCEPT, "application/json")
        .body(body.to_string().into_bytes())
        .map_err(|error| failed(error.to_string()))?;
    let answer = http.send(&http.follow, request).await.map_err(|error| failed(error.to_string()))?;
    if !answer.status().is_success() {
        let said: String = String::from_utf8_lossy(answer.body()).chars().take(300).collect();
        return Err(failed(format!("HTTP {}: {said}", answer.status())));
    }
    let given: serde_json::Value =
        serde_json::from_slice(answer.body()).map_err(|error| failed(format!("the answer: {error}")))?;
    let text = |key: &str| given.get(key).and_then(serde_json::Value::as_str).filter(|text| !text.is_empty());
    let id = text("client_id").ok_or_else(|| failed("no client_id".into()))?.to_string();
    let secret = text("client_secret").map(|secret| {
        // As the service says it takes this client's secret, else as asked, else as it takes any.
        let said = text("token_endpoint_auth_method").unwrap_or(method);
        let how = if [BASIC, POST].contains(&said) { said } else { with_secret };
        // 0 — the secret never ends.
        let ends = given.get("client_secret_expires_at").and_then(serde_json::Value::as_u64).filter(|end| *end > 0);
        (secret.to_string(), how.to_string(), ends)
    });
    Ok(Client { id, secret })
}

/// Starts signing in to a server by address: discovery (seeded by the server's 401 challenge when there is one),
/// the client of `way`, and the page for the owner. Through the exchange the return is the exchange's and the state
/// carries this hub's `port` in front.
/// What a sign-in asks the service for: the server's challenge, and the card's scopes when it names them.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked<'a> {
    pub challenge: Option<&'a str>,
    pub scopes: &'a [String],
}

pub async fn start_login(
    url: &str,
    server_id: &str,
    secrets: &Arc<SecretsService>,
    callback: &str,
    asked: Asked<'_>,
    way: Way,
    port: u16,
) -> Result<PendingLogin, AuthError> {
    let challenge = asked.challenge;
    let mut manager = manager(url, server_id, secrets).await?;
    let resolution = manager.resolve_metadata_from_challenge(challenge).await?;
    let issuer = resolution.metadata.issuer.clone();
    let (metadata, callback) = match &way {
        Way::Exchange { provider, .. } => {
            let back = provider
                .join("return")
                .map_err(|error| AuthError::OAuthError(format!("the exchange's address: {error}")))?;
            (through_exchange(resolution.metadata, provider)?, back.to_string())
        }
        Way::Gone => return Err(AuthError::AuthorizationFailed("the way it signed in with is gone".into())),
        Way::Itself | Way::Ours { .. } | Way::OwnKey(_) => (resolution.metadata, callback.to_string()),
    };
    let endpoint = metadata.registration_endpoint.clone();
    manager.set_metadata(metadata.clone());
    let mut request =
        AuthorizationRequest::new(&callback).with_client_name(CLIENT_NAME).with_application_type("native");
    let mut registered = None;
    if let Some(challenge) = challenge {
        request = request.with_challenge(challenge);
    }
    if !asked.scopes.is_empty() {
        request = request.with_scopes(asked.scopes.to_vec());
    }
    match &way {
        Way::Itself => {
            let same = |at: &Option<String>| at.is_some() && *at == issuer;
            let kept = Registered::of(secrets, server_id)
                .filter(|kept| same(&kept.issuer) && kept.callback == callback && !kept.ended());
            // The client of an earlier sign-in, unless this service takes only clients with a secret and none is kept
            // (a sign-in of a hub that did not keep it).
            let earlier = SealedCredentials::new(secrets.clone(), server_id)
                .read()
                .filter(|earlier| same(&earlier.issuer) && takes_public(&metadata));
            match (kept, earlier, endpoint) {
                (Some(kept), _, _) => {
                    manager.set_metadata(taking_the_secret(metadata, &kept.method));
                    request = request.with_preregistered_client(kept.client_id).with_client_secret(kept.client_secret);
                }
                (None, Some(earlier), _) => request = request.with_preregistered_client(earlier.client_id),
                (None, None, Some(endpoint)) => {
                    let scopes = scopes_asked(&manager, &metadata, asked.scopes);
                    let client = register(&metadata, &endpoint, &callback, &scopes).await?;
                    request = request.with_scopes(scopes).with_preregistered_client(client.id.clone());
                    let sealed = client.secret.map(|(secret, method, expires_at)| Registered {
                        client_id: client.id,
                        client_secret: secret,
                        method,
                        issuer: issuer.clone(),
                        callback: callback.clone(),
                        expires_at,
                    });
                    if let Some(sealed) = &sealed {
                        manager.set_metadata(taking_the_secret(metadata, &sealed.method));
                        request = request.with_client_secret(sealed.client_secret.clone());
                    }
                    registered = Some(sealed);
                }
                // The document only where there is no registration: a gateway on another port (whose return the
                // document does not list) still signs in at a server with both.
                (None, None, None) => request = request.with_client_metadata_url(CLIENT_METADATA_URL),
            }
        }
        Way::Ours { client_id } | Way::Exchange { client_id, .. } => {
            request = request.with_preregistered_client(client_id.clone());
        }
        Way::OwnKey(key) => {
            request = request.with_preregistered_client(key.client_id.clone());
            if let Some(secret) = &key.client_secret {
                request = request.with_client_secret(secret.clone());
            }
        }
        Way::Gone => {}
    }
    let session = AuthorizationSession::new(manager, request).await.map_err(|(_, error)| error)?;
    let page = session.get_authorization_url().to_string();
    let mut parsed =
        url::Url::parse(&page).map_err(|_| AuthError::AuthorizationFailed("the authorization page".into()))?;
    let state = parsed
        .query_pairs()
        .find(|(key, _)| key == "state")
        .map(|(_, value)| value.into_owned())
        .ok_or_else(|| AuthError::AuthorizationFailed("the authorization page has no state".into()))?;
    let page = if matches!(way, Way::Exchange { .. }) {
        let carried = exchange_state(port, &state);
        let pairs: Vec<(String, String)> = parsed
            .query_pairs()
            .map(|(key, value)| {
                let value = if key == "state" { carried.clone() } else { value.into_owned() };
                (key.into_owned(), value)
            })
            .collect();
        parsed.query_pairs_mut().clear().extend_pairs(pairs);
        parsed.to_string()
    } else {
        page
    };
    Ok(PendingLogin {
        session,
        url: page,
        state,
        way,
        registered,
        secrets: secrets.clone(),
        server_id: server_id.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::mcp::fixtures;
    use crate::mcp::mcp_service::tests::{input, ready, setup, state, until};
    use crate::mcp::mcp_service::ServerState;

    #[test]
    fn sends_the_browser_back_to_this_computer() {
        assert_eq!(callback_url(9930), "http://localhost:9930/api/v1/mcp/oauth/callback");
        assert_eq!(callback_url(80), "http://localhost/api/v1/mcp/oauth/callback");
    }

    #[tokio::test]
    async fn waits_for_sign_in_sends_the_owner_to_the_service_takes_the_code_back_to_localhost_and_connects_with_sealed_tokens(
    ) {
        let cloud = fixtures::cloud().await;
        let s = setup();
        let server = s
            .mcp
            .add(&input(json!({ "transport": "http", "title": "Cloud", "url": format!("{}/mcp", cloud.base), "auth": "oauth" })), None)
            .unwrap();
        until("«Войти»", || state(&s.mcp, &server.id).state == ServerState::Login, Duration::from_secs(5)).await;

        let started = s.mcp.login(&server.id).await.unwrap();
        let url = started.url.expect("the service's page");
        let page = url::Url::parse(&url).unwrap();
        assert_eq!(
            format!("{}{}", page.origin().ascii_serialization(), page.path()),
            format!("{}/authorize", cloud.base)
        );
        let param = |name: &str| page.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned());
        assert_eq!(param("redirect_uri").as_deref(), Some("http://localhost:9930/api/v1/mcp/oauth/callback"));
        assert_eq!(param("code_challenge_method").as_deref(), Some("S256"));

        // The browser signs in and is sent back; the callback hands us the address it was sent to.
        let browser = client_builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
        let back = browser.get(&url).send().await.unwrap();
        let returned = url::Url::parse(back.headers()[reqwest::header::LOCATION].to_str().unwrap()).unwrap();
        let query: Vec<(String, String)> =
            returned.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
        let forged: Vec<(String, String)> = query
            .iter()
            .map(|(key, value)| (key.clone(), if key == "state" { "forged".into() } else { value.clone() }))
            .collect();
        let refused = s.mcp.complete_login(&forged, None).await.unwrap_err();
        assert!(refused.message.contains("устарел или начат не здесь"), "{}", refused.message);
        let done = s.mcp.complete_login(&query, None).await.unwrap();
        assert_eq!((done.id.as_str(), done.title.as_str()), (server.id.as_str(), "Cloud"));
        ready(&s.mcp, &server.id).await;
        let tools: Vec<String> = state(&s.mcp, &server.id).tools.into_iter().map(|tool| tool.name).collect();
        assert_eq!(tools, ["tasks"]);
        assert_eq!(cloud.issued.lock().unwrap().as_slice(), ["token-1"]);
        assert!(s.secrets.ids(&prefix(&server.id)).contains(&format!("mcp:{}:oauth:tokens", server.id)));
        assert!(!serde_json::to_string(&s.mcp.view()).unwrap().contains("token-1"));
        // The same return cannot be used twice.
        let again = s.mcp.complete_login(&query, None).await.unwrap_err();
        assert!(again.message.contains("устарел"), "{}", again.message);
        // Signed in already: «Войти» has no page to open, the server just reconnects.
        let started = s.mcp.login(&server.id).await.unwrap();
        assert_eq!((started.url, started.done), (None, Some(true)));
        s.mcp.shutdown().await;
    }

    #[tokio::test]
    async fn asks_only_the_scopes_a_card_names() {
        let cloud = fixtures::cloud().await;
        let s = setup();
        let scopes = vec!["mail.read".to_string(), "mail.draft".to_string()];
        let asked = Asked { challenge: None, scopes: &scopes };
        let url = format!("{}/mcp", cloud.base);
        let pending =
            start_login(&url, "gmail", &s.secrets, &callback_url(9930), asked, Way::Itself, 9930).await.unwrap();
        let page = url::Url::parse(&pending.url).unwrap();
        let scope = page.query_pairs().find(|(key, _)| key == "scope").map(|(_, value)| value.into_owned());
        assert_eq!(scope.as_deref(), Some("mail.read mail.draft"));
        s.mcp.shutdown().await;
    }

    #[tokio::test]
    async fn signs_in_with_the_client_document_where_the_server_has_no_registration() {
        let cloud = fixtures::cloud_reading_client_documents().await;
        let s = setup();
        let given =
            json!({ "transport": "http", "title": "Voices", "url": format!("{}/mcp", cloud.base), "auth": "oauth" });
        let server = s.mcp.add(&input(given), None).unwrap();
        until("«Войти»", || state(&s.mcp, &server.id).state == ServerState::Login, Duration::from_secs(5)).await;
        let url = s.mcp.login(&server.id).await.unwrap().url.expect("the service's page");
        let page = url::Url::parse(&url).unwrap();
        let client = page.query_pairs().find(|(key, _)| key == "client_id").map(|(_, value)| value.into_owned());
        assert_eq!(client.as_deref(), Some(CLIENT_METADATA_URL));
        let browser = client_builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
        let back = browser.get(&url).send().await.unwrap();
        let returned = url::Url::parse(back.headers()[reqwest::header::LOCATION].to_str().unwrap()).unwrap();
        let query: Vec<(String, String)> =
            returned.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
        s.mcp.complete_login(&query, None).await.unwrap();
        ready(&s.mcp, &server.id).await;
        assert_eq!(cloud.issued.lock().unwrap().as_slice(), ["token-1"]);
        assert_eq!(cloud.clients.lock().unwrap().as_slice(), [CLIENT_METADATA_URL, CLIENT_METADATA_URL]);
        s.mcp.shutdown().await;
    }

    /// A card signed by DuoWave for a service that lets in only apps made there: `client` as given.
    fn apps_card(cloud: &fixtures::Cloud, client: serde_json::Value) -> crate::mcp::mcp_cards::Card {
        let mut connection = json!({
            "transport": "http", "url": format!("{}/mcp", cloud.base), "auth": "oauth", "register": false,
            "ownKey": { "url": "https://apps.example/new", "secret": true }, "category": "tasks"
        });
        if !client.is_null() {
            connection["client"] = client;
        }
        let entry = json!({ "id": "p-0a1b2c3d4e5f", "version": "1.0.0", "title": "Apps", "description": "Задачи",
            "languages": ["ru", "en"], "connection": connection });
        crate::mcp::mcp_cards::Card::read(&entry, crate::mcp::mcp_cards::Source::Main { signed: true }).unwrap()
    }

    /// The browser at the service's page: signs in and follows where it is sent until the hub's own address; the
    /// query of that return, and the addresses it passed.
    async fn browse_back(url: &str) -> (Vec<(String, String)>, Vec<String>) {
        let browser = client_builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
        let mut at = url.to_string();
        let mut passed = Vec::new();
        loop {
            let back = browser.get(&at).send().await.unwrap();
            let next = url::Url::parse(back.headers()[reqwest::header::LOCATION].to_str().unwrap()).unwrap();
            passed.push(format!("{}{}", next.origin().ascii_serialization(), next.path()));
            if next.host_str() == Some("localhost") {
                let query = next.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
                return (query, passed);
            }
            at = next.to_string();
        }
    }

    #[tokio::test]
    async fn signs_in_with_the_persons_own_key_and_gives_its_secret_only_to_the_service() {
        let cloud = fixtures::cloud_of_apps(3600).await;
        let s = setup();
        let card = apps_card(&cloud, serde_json::Value::Null);
        s.mcp.set_catalog_cards(Arc::new(move || vec![card.clone()]));
        let given =
            json!({ "preset": "p-0a1b2c3d4e5f", "ownKey": { "clientId": "own-client", "clientSecret": "own-secret" } });
        let server = s.mcp.add(&input(given), None).unwrap();
        assert_eq!(server.sign_in, Some("own_key"));
        until("«Войти»", || state(&s.mcp, &server.id).state == ServerState::Login, Duration::from_secs(5)).await;
        let url = s.mcp.login(&server.id).await.unwrap().url.expect("the service's page");
        let page = url::Url::parse(&url).unwrap();
        let param = |name: &str| page.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned());
        assert_eq!(param("client_id").as_deref(), Some("own-client"));
        assert_eq!(param("redirect_uri").as_deref(), Some("http://localhost:9930/api/v1/mcp/oauth/callback"));
        assert!(!url.contains("own-secret"), "the secret never goes to the browser");
        let (query, _) = browse_back(&url).await;
        s.mcp.complete_login(&query, None).await.unwrap();
        ready(&s.mcp, &server.id).await;
        assert_eq!(cloud.grants.lock().unwrap().as_slice(), ["authorization_code own-client basic"]);
        assert_eq!(state(&s.mcp, &server.id).sign_in, Some("own_key"));
        // Another key: the tokens of the app before go, the server asks to sign in again.
        let other =
            serde_json::from_value(json!({ "clientId": "other-client", "clientSecret": "other-secret" })).unwrap();
        s.mcp.own_key(&server.id, Some(&other), None).unwrap();
        assert!(!signed_in(&s.secrets, &server.id));
        s.mcp.shutdown().await;
    }

    /// The owner's check 17.12: Gmail by «Свой ключ» stopped an hour after the sign-in, Google answering the refresh
    /// «client_secret is missing». A refresh sends the person's app's secret as the sign-in did.
    #[tokio::test]
    async fn refreshes_with_the_persons_own_key_and_its_secret() {
        let cloud = fixtures::cloud_of_apps(1).await;
        let s = setup();
        let card = apps_card(&cloud, serde_json::Value::Null);
        s.mcp.set_catalog_cards(Arc::new(move || vec![card.clone()]));
        let given =
            json!({ "preset": "p-0a1b2c3d4e5f", "ownKey": { "clientId": "own-client", "clientSecret": "own-secret" } });
        let server = s.mcp.add(&input(given), None).unwrap();
        until("«Войти»", || state(&s.mcp, &server.id).state == ServerState::Login, Duration::from_secs(5)).await;
        let url = s.mcp.login(&server.id).await.unwrap().url.expect("the service's page");
        let (query, _) = browse_back(&url).await;
        s.mcp.complete_login(&query, None).await.unwrap();
        // The token lives a second: the connection refreshes it at once.
        until(
            "a refresh",
            || cloud.grants.lock().unwrap().iter().any(|grant| grant.starts_with("refresh_token")),
            Duration::from_secs(10),
        )
        .await;
        let grants = cloud.grants.lock().unwrap().clone();
        assert!(
            grants
                .iter()
                .filter(|grant| grant.starts_with("refresh_token"))
                .all(|grant| grant == "refresh_token own-client basic"),
            "{grants:?}"
        );
        s.mcp.shutdown().await;
    }

    /// Adds a cloud by its address and signs in as the person does: the server's id.
    async fn signed_in_to(s: &crate::mcp::mcp_service::tests::Setup, cloud: &fixtures::Cloud) -> String {
        let given =
            json!({ "transport": "http", "title": "Cloud", "url": format!("{}/mcp", cloud.base), "auth": "oauth" });
        let server = s.mcp.add(&input(given), None).unwrap();
        until("«Войти»", || state(&s.mcp, &server.id).state == ServerState::Login, Duration::from_secs(5)).await;
        sign_in(s, &server.id).await;
        server.id
    }

    async fn sign_in(s: &crate::mcp::mcp_service::tests::Setup, id: &str) {
        let url = s.mcp.login_as(id, true).await.unwrap().url.expect("the service's page");
        assert!(!url.contains("secret-"), "the secret never goes to the browser");
        let (query, _) = browse_back(&url).await;
        s.mcp.complete_login(&query, None).await.unwrap();
        ready(&s.mcp, id).await;
    }

    /// docs/plans/connections.md, «Open», 7: Make and Plane register the hub, give it a secret and take no request
    /// without it. The hub kept the client's id alone, so the first refresh was refused and the person signed in again.
    #[tokio::test]
    async fn keeps_the_secret_a_registration_gives_and_refreshes_with_it() {
        // The service lists that it takes only clients with a secret, or says nothing and gives one all the same.
        for (listed, asked) in [(true, "client_secret_post"), (false, "none")] {
            let cloud = fixtures::cloud_giving_secrets(listed, 0, 1).await;
            let s = setup();
            let id = signed_in_to(&s, &cloud).await;
            assert_eq!(cloud.registered.lock().unwrap().as_slice(), [asked]);
            // The token lives a second: the connection refreshes it, also after a restart of the hub (a new link).
            s.mcp.reconnect(&id).await.unwrap();
            ready(&s.mcp, &id).await;
            let grants = cloud.grants.lock().unwrap().clone();
            assert_eq!(grants[0], "authorization_code client-1 body");
            assert!(grants.len() > 1 && grants[1..].iter().all(|grant| grant == "refresh_token client-1 body"));
            // Kept sealed: in no view, and gone with the server.
            assert!(!serde_json::to_string(&s.mcp.view()).unwrap().contains("secret-1"));
            // «Войти заново» uses the client it has.
            sign_in(&s, &id).await;
            assert_eq!(cloud.registered.lock().unwrap().len(), 1);
            s.mcp.remove(&id, None).await.unwrap();
            assert!(s.secrets.ids(&prefix(&id)).is_empty());
            s.mcp.shutdown().await;
        }
    }

    #[tokio::test]
    async fn a_client_whose_secret_was_not_kept_or_has_ended_is_registered_again() {
        let cloud = fixtures::cloud_giving_secrets(true, 0, 3600).await;
        let s = setup();
        let id = signed_in_to(&s, &cloud).await;
        // As a hub of before left it: the tokens and the client's id, no secret.
        s.secrets.delete(&client_id(&id)).unwrap();
        sign_in(&s, &id).await;
        assert_eq!(cloud.grants.lock().unwrap().last().unwrap(), "authorization_code client-2 body");
        // Its secret ends: the server waits for «Войти» and does not try a refresh it cannot pass.
        let mut kept = Registered::of(&s.secrets, &id).unwrap();
        assert_eq!((kept.client_id.as_str(), kept.method.as_str(), kept.expires_at), ("client-2", POST, None));
        kept.expires_at = Some(1);
        s.secrets.set(&client_id(&id), Some(&serde_json::to_string(&kept).unwrap())).unwrap();
        s.mcp.reconnect(&id).await.unwrap();
        assert_eq!(state(&s.mcp, &id).state, ServerState::Login);
        sign_in(&s, &id).await;
        assert_eq!(cloud.grants.lock().unwrap().last().unwrap(), "authorization_code client-3 body");
        s.mcp.shutdown().await;
    }

    #[tokio::test]
    async fn a_public_client_stays_one_and_keeps_no_secret() {
        let cloud = fixtures::cloud().await;
        let s = setup();
        let id = signed_in_to(&s, &cloud).await;
        sign_in(&s, &id).await;
        assert_eq!(cloud.registered.lock().unwrap().as_slice(), ["none"], "the client of the first sign-in");
        assert!(Registered::of(&s.secrets, &id).is_none());
        let grants = cloud.grants.lock().unwrap().clone();
        assert!(grants.iter().all(|grant| grant == "authorization_code client-1 none"), "{grants:?}");
        s.mcp.shutdown().await;
    }

    #[test]
    fn sends_a_secret_the_way_the_service_takes_it() {
        let read = |methods: serde_json::Value| -> AuthorizationMetadata {
            let mut metadata = json!({
                "issuer": "https://a.example", "authorization_endpoint": "https://a.example/authorize",
                "token_endpoint": "https://a.example/token"
            });
            if !methods.is_null() {
                metadata[METHODS] = methods;
            }
            serde_json::from_value(metadata).unwrap()
        };
        for (methods, public, how) in [
            (json!(null), true, BASIC),
            (json!(["none"]), true, BASIC),
            (json!(["client_secret_post"]), false, POST),
            (json!(["client_secret_post", "none"]), true, POST),
            (json!(["client_secret_basic", "client_secret_post"]), false, BASIC),
            (json!(["private_key_jwt"]), false, BASIC),
        ] {
            let metadata = read(methods.clone());
            assert_eq!((takes_public(&metadata), secret_method(&metadata)), (public, how), "{methods}");
        }
    }

    #[tokio::test]
    async fn signs_in_through_the_exchange_that_keeps_the_secret_refreshes_through_it_and_is_told_at_removal() {
        let cloud = fixtures::cloud_of_apps(10).await;
        let exchange = fixtures::exchange(&cloud.base).await;
        let s = setup();
        let card = apps_card(&cloud, json!({ "id": "duowave-asana", "exchange": true, "provider": "asana" }));
        let kept = card.clone();
        s.mcp.set_catalog_cards(Arc::new(move || vec![kept.clone()]));
        // A release without the exchange: only «Свой ключ».
        let server = s.mcp.add(&input(json!({ "preset": "p-0a1b2c3d4e5f" })), None).unwrap();
        assert_eq!(server.sign_in, Some("needs_own_key"));
        s.mcp.set_exchange(Some(url::Url::parse(&format!("{}/", exchange.base)).unwrap()));
        assert_eq!(state(&s.mcp, &server.id).sign_in, Some("exchange"));
        until("«Войти»", || state(&s.mcp, &server.id).state == ServerState::Login, Duration::from_secs(5)).await;

        let url = s.mcp.login(&server.id).await.unwrap().url.expect("the service's page");
        let page = url::Url::parse(&url).unwrap();
        let param = |name: &str| page.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned());
        assert_eq!(param("client_id").as_deref(), Some("duowave-asana"));
        assert_eq!(param("redirect_uri"), Some(format!("{}/asana/return", exchange.base)));
        let state_sent = param("state").unwrap();
        assert!(state_sent.starts_with("9930."), "{state_sent}");
        let (query, passed) = browse_back(&url).await;
        assert_eq!(
            passed,
            [format!("{}/asana/return", exchange.base), "http://localhost:9930/api/v1/mcp/oauth/callback".into()]
        );
        s.mcp.complete_login(&query, None).await.unwrap();
        ready(&s.mcp, &server.id).await;

        let seen = exchange.seen.lock().unwrap().clone();
        assert!(seen.contains(&"token authorization_code client=duowave-asana secret=false authorization=false".into()));
        assert!(
            seen.contains(&"token refresh_token client=duowave-asana secret=false authorization=false".into()),
            "a short token is refreshed through the exchange: {seen:?}"
        );
        assert!(seen
            .iter()
            .filter(|line| line.starts_with("token"))
            .all(|line| line.ends_with("secret=false authorization=false")));
        let grants = cloud.grants.lock().unwrap().clone();
        assert!(
            grants.iter().all(|grant| grant.ends_with("duowave-asana body")),
            "the exchange adds the secret: {grants:?}"
        );
        assert_eq!(state(&s.mcp, &server.id).sign_in, Some("exchange"));

        s.mcp.remove(&server.id, None).await.unwrap();
        let seen = exchange.seen.lock().unwrap().clone();
        assert_eq!(seen.last().map(String::as_str), Some("revoke refresh_token client=duowave-asana"));
        assert!(!signed_in(&s.secrets, &server.id));
        s.mcp.shutdown().await;
    }

    #[tokio::test]
    async fn a_hub_whose_release_lost_the_exchange_asks_to_sign_in_again_and_offers_the_own_key() {
        let cloud = fixtures::cloud_of_apps(3600).await;
        let exchange = fixtures::exchange(&cloud.base).await;
        let s = setup();
        let card = apps_card(&cloud, json!({ "id": "duowave-asana", "exchange": true, "provider": "asana" }));
        s.mcp.set_catalog_cards(Arc::new(move || vec![card.clone()]));
        s.mcp.set_exchange(Some(url::Url::parse(&format!("{}/", exchange.base)).unwrap()));
        let server = s.mcp.add(&input(json!({ "preset": "p-0a1b2c3d4e5f" })), None).unwrap();
        until("«Войти»", || state(&s.mcp, &server.id).state == ServerState::Login, Duration::from_secs(5)).await;
        let url = s.mcp.login(&server.id).await.unwrap().url.unwrap();
        let (query, _) = browse_back(&url).await;
        s.mcp.complete_login(&query, None).await.unwrap();
        ready(&s.mcp, &server.id).await;
        s.mcp.set_exchange(None);
        s.mcp.reconnect(&server.id).await.unwrap();
        let view = state(&s.mcp, &server.id);
        assert_eq!((view.state, view.sign_in), (ServerState::Login, Some("needs_own_key")));
        let refused = s.mcp.login(&server.id).await.unwrap_err();
        assert!(refused.message.contains("своим ключом"), "{}", refused.message);
        s.mcp.shutdown().await;
    }

    #[tokio::test]
    async fn keeps_a_sign_in_whose_page_was_closed_while_the_code_was_exchanged() {
        let cloud = fixtures::cloud_exchanging_after(Duration::from_millis(300)).await;
        let s = setup();
        let given =
            json!({ "transport": "http", "title": "Cloud", "url": format!("{}/mcp", cloud.base), "auth": "oauth" });
        let server = s.mcp.add(&input(given), None).unwrap();
        until("«Войти»", || state(&s.mcp, &server.id).state == ServerState::Login, Duration::from_secs(5)).await;
        let url = s.mcp.login(&server.id).await.unwrap().url.expect("the service's page");
        let browser = client_builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
        let back = browser.get(&url).send().await.unwrap();
        let returned = url::Url::parse(back.headers()[reqwest::header::LOCATION].to_str().unwrap()).unwrap();
        let query: Vec<(String, String)> =
            returned.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
        // The return's page is closed during the exchange: the request, and what it awaits, is dropped.
        let left = tokio::time::timeout(Duration::from_millis(50), s.mcp.complete_login(&query, None)).await;
        assert!(left.is_err(), "the exchange outlasted the page");
        // The sign-in is not lost: the tokens are kept and the server connects.
        ready(&s.mcp, &server.id).await;
        assert_eq!(cloud.issued.lock().unwrap().as_slice(), ["token-1"]);
        assert!(s.secrets.ids(&prefix(&server.id)).contains(&format!("mcp:{}:oauth:tokens", server.id)));
        s.mcp.shutdown().await;
    }
}
