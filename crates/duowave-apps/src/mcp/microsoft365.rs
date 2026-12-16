//! Microsoft 365 (docs/plans/connections.md, §7, decision 16): Outlook mail, calendar and contacts, To Do, OneDrive,
//! OneNote and Teams chats through Microsoft Graph, a built-in connection of the hub, so it works on every hub.
//!
//! - **An MCP server inside the hub.** The built-in card's row opens no program and no address: the hub serves the
//!   tools itself over a pipe in its own memory (`open`), and the connection is an MCP connection like any other, its
//!   tools on the home line, their switches and «Агенту можно» the same.
//! - **Its own sign-in.** Microsoft's sign-in refuses the `resource` the MCP sign-in sends, so this one is ours:
//!   authorization code with PKCE, a public client, the hub's `http://localhost` return. The person's own Entra app
//!   («Свой ключ»: its client id and directory, no secret) signs in at once; DuoWave's app comes when it is verified.
//!   The tokens are sealed where the MCP sign-in keeps its own, so «Выйти», a key changed and a removal forget them.
//! - **Read tools first.** Sending mail is the one tool that changes something: it is not read-only, so the hub asks
//!   before each send, as for any such tool.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use base64::Engine;
use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use futures::future::BoxFuture;
use futures::StreamExt;
use rmcp::model::{ClientJsonRpcMessage, ServerJsonRpcMessage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::mcp_connection::{ConnectError, ConnectionSpec, Opened, RunningProgram};
use super::mcp_oauth::OwnKeyValue;
use crate::secrets::SecretsService;

/// The built-in card's `builtIn`.
pub const BUILT_IN: &str = "microsoft365";
/// Microsoft Graph.
pub const GRAPH: &str = "https://graph.microsoft.com/v1.0";
/// Microsoft's sign-in.
pub const LOGIN: &str = "https://login.microsoftonline.com";
/// What it may read, and send mail. `offline_access` keeps it signed in.
const SCOPES: &str =
    "offline_access User.Read Mail.Read Mail.Send Calendars.Read Contacts.Read Tasks.Read Files.Read Notes.Read";
/// Teams chats are a work account's.
const WORK_SCOPES: &str = "Chat.Read";
const TIMEOUT: Duration = Duration::from_secs(30);
/// A token refreshed this long before it ends.
const EARLY: i64 = 120;
/// The longest text a tool gives back.
const TEXT_MAX: usize = 20_000;
/// The largest file read from OneDrive.
const FILE_MAX: u64 = 8 * 1024 * 1024;
const INSTRUCTIONS: &str =
    "Microsoft 365 of the person: Outlook mail, calendar and contacts, To Do, OneDrive, OneNote \
and Teams chats. Times are UTC. Search before reading; read before you answer. Sending mail asks the person first.";

/// Where Microsoft is: its own addresses, or a test's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    pub graph: String,
    pub login: String,
}

impl Default for Places {
    fn default() -> Places {
        Places { graph: GRAPH.into(), login: LOGIN.into() }
    }
}

/// The places this hub uses: Microsoft's, or a test's.
#[derive(Debug, Default)]
pub struct Microsoft {
    places: RwLock<Places>,
}

impl Microsoft {
    pub fn places(&self) -> Places {
        self.places.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn set_places(&self, places: Places) {
        *self.places.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = places;
    }
}

/// The directory a key names: a tenant's id or domain, or `organizations`, `consumers`, `common`.
pub fn tenant_ok(tenant: &str) -> bool {
    !tenant.is_empty()
        && tenant.len() <= 100
        && tenant.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
        && !tenant.starts_with(['.', '-'])
}

fn scopes_for(tenant: &str) -> String {
    match tenant {
        "consumers" | "common" => SCOPES.to_string(),
        _ => format!("{SCOPES} {WORK_SCOPES}"),
    }
}

/// The sealed tokens, where the MCP sign-in keeps its own.
#[derive(Clone, Serialize, Deserialize)]
struct Tokens {
    access: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refresh: Option<String>,
    /// Unix seconds.
    expires_at: i64,
    tenant: String,
    client_id: String,
    scope: String,
}

fn tokens_id(server_id: &str) -> String {
    format!("{}tokens", super::mcp_oauth::prefix(server_id))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_secs() as i64).unwrap_or(0)
}

fn client() -> reqwest::Client {
    crate::utils::http::client_builder().timeout(TIMEOUT).build().unwrap_or_default()
}

/// Microsoft's token answer, sealed.
fn seal(
    secrets: &SecretsService,
    server_id: &str,
    answer: &Value,
    tenant: &str,
    client_id: &str,
    scope: &str,
    old_refresh: Option<String>,
) -> Result<String, String> {
    let access = answer.get("access_token").and_then(Value::as_str).filter(|token| !token.is_empty());
    let access = access.ok_or("no access token in the answer")?.to_string();
    let expires_in = answer.get("expires_in").and_then(|value| value.as_i64().or_else(|| value.as_str()?.parse().ok()));
    let refresh = answer.get("refresh_token").and_then(Value::as_str).map(str::to_string).or(old_refresh);
    let tokens = Tokens {
        access: access.clone(),
        refresh,
        expires_at: now() + expires_in.unwrap_or(3600),
        tenant: tenant.to_string(),
        client_id: client_id.to_string(),
        scope: scope.to_string(),
    };
    let text = serde_json::to_string(&tokens).map_err(|error| error.to_string())?;
    secrets.set(&tokens_id(server_id), Some(&text)).map_err(|error| error.message)?;
    Ok(access)
}

/// A sign-in begun: the page for the person, and what the return's code is exchanged with.
pub struct GraphLogin {
    pub url: String,
    pub state: String,
    verifier: String,
    tenant: String,
    client_id: String,
    callback: String,
    scope: String,
    places: Places,
}

impl GraphLogin {
    /// The person's own app signs in: its client id and directory, a fresh PKCE pair and state.
    pub fn start(key: &OwnKeyValue, callback: &str, places: &Places) -> Result<GraphLogin, String> {
        let tenant = key.tenant.clone().unwrap_or_else(|| "organizations".into());
        if !tenant_ok(&tenant) {
            return Err("the directory of the key is not one".into());
        }
        let verifier = crate::utils::ids::random_hex(32);
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = crate::utils::ids::random_hex(16);
        let scope = scopes_for(&tenant);
        let mut url = url::Url::parse(&format!("{}/{tenant}/oauth2/v2.0/authorize", places.login))
            .map_err(|error| error.to_string())?;
        url.query_pairs_mut()
            .append_pair("client_id", &key.client_id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", callback)
            .append_pair("response_mode", "query")
            .append_pair("scope", &scope)
            .append_pair("state", &state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("prompt", "select_account");
        Ok(GraphLogin {
            url: url.to_string(),
            state,
            verifier,
            tenant,
            client_id: key.client_id.clone(),
            callback: callback.to_string(),
            scope,
            places: places.clone(),
        })
    }

    /// The return's code exchanged for tokens, which are sealed.
    pub async fn finish(&self, code: &str, server_id: &str, secrets: &SecretsService) -> Result<(), String> {
        let form = [
            ("client_id", self.client_id.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", self.callback.as_str()),
            ("code_verifier", self.verifier.as_str()),
            ("scope", self.scope.as_str()),
        ];
        let address = format!("{}/{}/oauth2/v2.0/token", self.places.login, self.tenant);
        let answer = client().post(address).form(&form).send().await.map_err(|error| error.to_string())?;
        let status = answer.status();
        let body: Value = answer.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let error = body.get("error").and_then(Value::as_str).unwrap_or("refused");
            return Err(format!("Microsoft refused the code: {error}"));
        }
        seal(secrets, server_id, &body, &self.tenant, &self.client_id, &self.scope, None).map(|_| ())
    }
}

/// Why there is no token: the person signs in again, or something else.
#[derive(Debug)]
pub enum TokenProblem {
    SignIn,
    Other(String),
}

/// A connection's way to Graph: its sealed tokens and where Microsoft is.
#[derive(Clone)]
pub struct GraphLink {
    pub server_id: String,
    pub secrets: Arc<SecretsService>,
    pub places: Places,
}

impl GraphLink {
    /// A token that works now: the sealed one while it lasts, else a refreshed one (sealed again).
    pub async fn token(&self) -> Result<String, TokenProblem> {
        let text = self.secrets.get(&tokens_id(&self.server_id)).ok_or(TokenProblem::SignIn)?;
        let tokens: Tokens = serde_json::from_str(&text).map_err(|_| TokenProblem::SignIn)?;
        if tokens.expires_at - EARLY > now() {
            return Ok(tokens.access);
        }
        let refresh = tokens.refresh.clone().ok_or(TokenProblem::SignIn)?;
        let form = [
            ("client_id", tokens.client_id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.as_str()),
            ("scope", tokens.scope.as_str()),
        ];
        let address = format!("{}/{}/oauth2/v2.0/token", self.places.login, tokens.tenant);
        let answer = client().post(address).form(&form).send().await;
        let answer = answer.map_err(|error| TokenProblem::Other(error.to_string()))?;
        let status = answer.status();
        let body: Value = answer.json().await.unwrap_or(Value::Null);
        if status.as_u16() == 400 || status.as_u16() == 401 {
            return Err(TokenProblem::SignIn);
        }
        if !status.is_success() {
            return Err(TokenProblem::Other(format!("Microsoft answered {status}")));
        }
        seal(&self.secrets, &self.server_id, &body, &tokens.tenant, &tokens.client_id, &tokens.scope, Some(refresh))
            .map_err(TokenProblem::Other)
    }
}

/// The server inside the hub, as its connection's program: it stops with the connection.
struct InHub {
    task: tokio::task::AbortHandle,
}

impl RunningProgram for InHub {
    fn stop(self: Box<Self>) -> BoxFuture<'static, ()> {
        self.task.abort();
        Box::pin(async {})
    }
}

/// Opens the connection: the tools served inside the hub, the messages passed in memory. Without tokens that work,
/// it waits for «Войти».
pub async fn open(spec: &ConnectionSpec, link: GraphLink) -> Opened {
    match link.token().await {
        Ok(_) => {}
        Err(TokenProblem::SignIn) => return Err(ConnectError::NeedsLogin),
        Err(TokenProblem::Other(why)) => return Err(ConnectError::Other(why)),
    }
    let (to_server, from_client) = unbounded::<ClientJsonRpcMessage>();
    let (to_client, from_server) = unbounded::<ServerJsonRpcMessage>();
    let task = tokio::spawn(serve(from_client, to_client, link));
    let program = Box::new(InHub { task: task.abort_handle() });
    let asking = super::mcp_connection::Asking::of(spec);
    super::mcp_connection::over((to_server, from_server), rmcp::ClientLifecycleMode::Initialize, program, asking).await
}

/// The server's side: each request answered on its own; notifications need no answer.
async fn serve(
    mut from_client: UnboundedReceiver<ClientJsonRpcMessage>,
    to_client: UnboundedSender<ServerJsonRpcMessage>,
    link: GraphLink,
) {
    let graph = Arc::new(Graph { link, client: client() });
    while let Some(message) = from_client.next().await {
        let Ok(message) = serde_json::to_value(&message) else { continue };
        let (Some(id), Some(method)) = (message.get("id").cloned(), message.get("method").and_then(Value::as_str))
        else {
            continue;
        };
        let method = method.to_string();
        let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        let (graph, to_client) = (graph.clone(), to_client.clone());
        tokio::spawn(async move {
            let answer = graph.answer(&method, &params).await;
            let answer = match answer {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err(message) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": message } }),
            };
            match serde_json::from_value::<ServerJsonRpcMessage>(answer) {
                Ok(answer) => {
                    let _ = to_client.unbounded_send(answer);
                }
                Err(error) => tracing::warn!(target: "mcp", "microsoft365: an answer did not fit MCP: {error}"),
            }
        });
    }
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str], reads: bool) -> Value {
    let annotations = if reads {
        json!({ "readOnlyHint": true, "openWorldHint": true })
    } else {
        json!({ "readOnlyHint": false, "destructiveHint": false, "openWorldHint": true })
    };
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
        "annotations": annotations,
    })
}

/// The tools: reading first; sending mail asks.
pub fn tools() -> Vec<Value> {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let count = json!({ "type": "integer", "minimum": 1, "maximum": 25, "description": "How many, 10 by default." });
    vec![
        tool(
            "mail_search",
            "Find Outlook mail: by words (subject, sender, text), or the newest in a folder. Gives ids to read.",
            json!({ "query": text("Words to look for; empty for the newest."), "folder": text("inbox (default), sentitems, drafts, archive."),
                    "unread_only": { "type": "boolean" }, "count": count }),
            &[],
            true,
        ),
        tool(
            "mail_read",
            "Read one Outlook message by its id: who, to whom, when, the text.",
            json!({ "id": text("The message id from mail_search.") }),
            &["id"],
            true,
        ),
        tool(
            "mail_send",
            "Send an Outlook message from the person's account. The person is asked before it goes.",
            json!({ "to": { "type": "array", "items": { "type": "string" }, "description": "Addresses." },
                    "cc": { "type": "array", "items": { "type": "string" } },
                    "subject": text("The subject."), "body": text("The text, plain.") }),
            &["to", "subject", "body"],
            false,
        ),
        tool(
            "calendar_events",
            "The person's calendar events between two times (UTC, ISO 8601); from now to a week ahead by default.",
            json!({ "start": text("From, e.g. 2026-12-16T00:00:00Z."), "end": text("To."), "count": count }),
            &[],
            true,
        ),
        tool(
            "contacts_find",
            "Find the person's Outlook contacts by the start of a name.",
            json!({ "name": text("The start of a name.") }),
            &["name"],
            true,
        ),
        tool("todo_lists", "The person's Microsoft To Do lists.", json!({}), &[], true),
        tool(
            "todo_tasks",
            "Tasks of a To Do list (the default list when none is named); open ones unless asked for done ones too.",
            json!({ "list_id": text("A list id from todo_lists."), "include_done": { "type": "boolean" }, "count": count }),
            &[],
            true,
        ),
        tool(
            "files_search",
            "Find files in the person's OneDrive by words.",
            json!({ "query": text("Words of the name or text."), "count": count }),
            &["query"],
            true,
        ),
        tool(
            "file_read",
            "Read a OneDrive file's text by its id: txt, md, csv, json, docx, xlsx, pdf.",
            json!({ "id": text("The file id from files_search.") }),
            &["id"],
            true,
        ),
        tool(
            "notes_pages",
            "The person's OneNote pages, newest first; words filter the titles.",
            json!({ "query": text("Words of the title."), "count": count }),
            &[],
            true,
        ),
        tool(
            "note_read",
            "Read a OneNote page's text by its id.",
            json!({ "id": text("The page id from notes_pages.") }),
            &["id"],
            true,
        ),
        tool(
            "teams_chats",
            "The person's Teams chats, newest first, with their last message. Work accounts only.",
            json!({ "count": count }),
            &[],
            true,
        ),
        tool(
            "teams_messages",
            "Messages of one Teams chat, newest first.",
            json!({ "chat_id": text("A chat id from teams_chats."), "count": count }),
            &["chat_id"],
            true,
        ),
    ]
}

struct Graph {
    link: GraphLink,
    client: reqwest::Client,
}

/// A tool's answer: its text, or why there is none.
fn answer(result: Result<Value, String>) -> Value {
    match result {
        Ok(value) => {
            let text = match value {
                Value::String(text) => text,
                other => serde_json::to_string_pretty(&other).unwrap_or_default(),
            };
            json!({ "content": [{ "type": "text", "text": cut(&text, TEXT_MAX) }] })
        }
        Err(why) => json!({ "content": [{ "type": "text", "text": why }], "isError": true }),
    }
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(max).collect();
    cut.push_str("\n[…cut]");
    cut
}

fn count_of(arguments: &Map<String, Value>) -> u64 {
    arguments.get("count").and_then(Value::as_u64).unwrap_or(10).clamp(1, 25)
}

fn string<'a>(arguments: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

/// A Graph id in a path: what Graph gives (letters, digits, `-_=!.`), nothing that changes the path.
fn id_of(arguments: &Map<String, Value>, key: &str) -> Result<String, String> {
    let id = string(arguments, key).ok_or_else(|| format!("{key} is needed"))?;
    if id.len() > 512 || !id.chars().all(|c| c.is_ascii_alphanumeric() || "-_=!.:".contains(c)) {
        return Err(format!("{key} is not an id Microsoft gives"));
    }
    Ok(id.to_string())
}

impl Graph {
    async fn answer(&self, method: &str, params: &Value) -> Result<Value, String> {
        match method {
            "initialize" => Ok(json!({
                "protocolVersion": super::protocol_answer(params.get("protocolVersion").and_then(Value::as_str)),
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "duowave-microsoft365", "version": crate::VERSION },
                "instructions": INSTRUCTIONS,
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools() })),
            "tools/call" => Ok(self.call(params).await),
            other => Err(format!("method {other} is not here")),
        }
    }

    async fn call(&self, params: &Value) -> Value {
        let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
        let empty = Map::new();
        let arguments = params.get("arguments").and_then(Value::as_object).unwrap_or(&empty);
        let result = match name {
            "mail_search" => self.mail_search(arguments).await,
            "mail_read" => self.mail_read(arguments).await,
            "mail_send" => self.mail_send(arguments).await,
            "calendar_events" => self.calendar_events(arguments).await,
            "contacts_find" => self.contacts_find(arguments).await,
            "todo_lists" => self.todo_lists().await,
            "todo_tasks" => self.todo_tasks(arguments).await,
            "files_search" => self.files_search(arguments).await,
            "file_read" => self.file_read(arguments).await,
            "notes_pages" => self.notes_pages(arguments).await,
            "note_read" => self.note_read(arguments).await,
            "teams_chats" => self.teams_chats(arguments).await,
            "teams_messages" => self.teams_messages(arguments).await,
            other => Err(format!("no tool {other}")),
        };
        answer(result)
    }

    async fn token(&self) -> Result<String, String> {
        self.link.token().await.map_err(|problem| match problem {
            TokenProblem::SignIn => "Microsoft 365 needs the person to sign in again in DuoWave.".to_string(),
            TokenProblem::Other(why) => format!("Microsoft did not answer: {why}"),
        })
    }

    /// A Graph request: its JSON, or why not in words an agent can pass on.
    async fn ask(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response, String> {
        let token = self.token().await?;
        let answer = request.bearer_auth(token).send().await.map_err(|_| "Microsoft did not answer.".to_string())?;
        let status = answer.status();
        if status.is_success() {
            return Ok(answer);
        }
        let body: Value = answer.json().await.unwrap_or(Value::Null);
        let said =
            body.pointer("/error/message").and_then(Value::as_str).map(|text| cut(text, 300)).unwrap_or_default();
        Err(match status.as_u16() {
            401 => "Microsoft 365 needs the person to sign in again in DuoWave.".to_string(),
            403 => format!("Microsoft refused: this account or its app may not do that. {said}"),
            404 => "Microsoft found no such item.".to_string(),
            429 => "Microsoft asks to wait a little: too many requests.".to_string(),
            _ => format!("Microsoft answered {status}. {said}"),
        })
    }

    async fn get(&self, path: &str, query: &[(&str, String)], prefer: Option<&str>) -> Result<Value, String> {
        let mut request = self.client.get(format!("{}{path}", self.link.places.graph)).query(query);
        if let Some(prefer) = prefer {
            request = request.header("Prefer", prefer);
        }
        let answer = self.ask(request).await?;
        answer.json().await.map_err(|_| "Microsoft's answer did not read.".to_string())
    }

    async fn mail_search(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let top = count_of(arguments).to_string();
        let select = "id,subject,from,receivedDateTime,isRead,bodyPreview,webLink".to_string();
        let found = match string(arguments, "query") {
            Some(query) => {
                let words = query.replace(['"', '\\'], " ");
                let query = [("$search", format!("\"{words}\"")), ("$top", top), ("$select", select)];
                self.get("/me/messages", &query, None).await?
            }
            None => {
                let folder = string(arguments, "folder").unwrap_or("inbox");
                if !folder.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return Err("folder: inbox, sentitems, drafts or archive".into());
                }
                let mut query =
                    vec![("$top", top), ("$select", select), ("$orderby", "receivedDateTime desc".to_string())];
                if arguments.get("unread_only").and_then(Value::as_bool) == Some(true) {
                    query.push(("$filter", "isRead eq false".to_string()));
                }
                self.get(&format!("/me/mailFolders/{folder}/messages"), &query, None).await?
            }
        };
        Ok(Value::Array(items(&found).iter().map(message_brief).collect()))
    }

    async fn mail_read(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let id = id_of(arguments, "id")?;
        let select =
            "id,subject,from,toRecipients,ccRecipients,receivedDateTime,body,hasAttachments,webLink".to_string();
        let message = self
            .get(&format!("/me/messages/{id}"), &[("$select", select)], Some("outlook.body-content-type=\"text\""))
            .await?;
        let mut view = message_brief(&message);
        view["to"] = json!(addresses(message.get("toRecipients")));
        view["cc"] = json!(addresses(message.get("ccRecipients")));
        view["attachments"] = json!(message.get("hasAttachments").and_then(Value::as_bool).unwrap_or(false));
        view["text"] =
            json!(cut(message.pointer("/body/content").and_then(Value::as_str).unwrap_or_default(), TEXT_MAX));
        if let Some(object) = view.as_object_mut() {
            object.remove("preview");
        }
        Ok(view)
    }

    async fn mail_send(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let list = |key: &str| -> Result<Vec<Value>, String> {
            let given = arguments.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
            given
                .iter()
                .map(|address| {
                    let address = address.as_str().map(str::trim).unwrap_or_default();
                    let plain =
                        address.contains('@') && address.len() <= 254 && !address.contains([' ', '<', '>', ',']);
                    if plain {
                        Ok(json!({ "emailAddress": { "address": address } }))
                    } else {
                        Err(format!("{key}: «{address}» is no address"))
                    }
                })
                .collect()
        };
        let to = list("to")?;
        if to.is_empty() || to.len() > 50 {
            return Err("to: one address or more".into());
        }
        let cc = list("cc")?;
        let subject = string(arguments, "subject").ok_or("subject is needed")?;
        let body = arguments.get("body").and_then(Value::as_str).ok_or("body is needed")?;
        let message = json!({
            "message": {
                "subject": subject,
                "body": { "contentType": "Text", "content": body },
                "toRecipients": to,
                "ccRecipients": cc,
            },
            "saveToSentItems": true,
        });
        let request = self.client.post(format!("{}/me/sendMail", self.link.places.graph)).json(&message);
        self.ask(request).await?;
        Ok(json!("Sent."))
    }

    async fn calendar_events(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let parse = |key: &str| -> Result<Option<chrono::DateTime<chrono::Utc>>, String> {
            match string(arguments, key) {
                None => Ok(None),
                Some(text) => chrono::DateTime::parse_from_rfc3339(text)
                    .map(|time| Some(time.with_timezone(&chrono::Utc)))
                    .or_else(|_| {
                        chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")
                            .map(|day| Some(day.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc()))
                    })
                    .map_err(|_| format!("{key}: a time as 2026-12-16T09:00:00Z")),
            }
        };
        let start = parse("start")?.unwrap_or_else(chrono::Utc::now);
        let end = parse("end")?.unwrap_or(start + chrono::Duration::days(7));
        if end <= start || end - start > chrono::Duration::days(93) {
            return Err("end comes after start, at most three months on".into());
        }
        let query = [
            ("startDateTime", start.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
            ("endDateTime", end.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
            ("$top", count_of(arguments).max(10).to_string()),
            ("$orderby", "start/dateTime".to_string()),
            (
                "$select",
                "id,subject,start,end,location,organizer,attendees,isAllDay,isOnlineMeeting,onlineMeeting,webLink"
                    .to_string(),
            ),
        ];
        let found = self.get("/me/calendarView", &query, Some("outlook.timezone=\"UTC\"")).await?;
        Ok(Value::Array(
            items(&found)
                .iter()
                .map(|event| {
                    json!({
                        "id": event.get("id"),
                        "subject": event.get("subject"),
                        "start": event.pointer("/start/dateTime"),
                        "end": event.pointer("/end/dateTime"),
                        "allDay": event.get("isAllDay"),
                        "where": event.pointer("/location/displayName"),
                        "organizer": event.pointer("/organizer/emailAddress/name"),
                        "attendees": event.get("attendees").and_then(Value::as_array).map(|list| list.iter().filter_map(|one| one.pointer("/emailAddress/name").cloned()).collect::<Vec<_>>()),
                        "online": event.pointer("/onlineMeeting/joinUrl"),
                        "link": event.get("webLink"),
                    })
                })
                .collect(),
        ))
    }

    async fn contacts_find(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let name = string(arguments, "name").ok_or("name is needed")?.replace('\'', "''");
        let filter = format!(
            "startswith(displayName,'{name}') or startswith(givenName,'{name}') or startswith(surname,'{name}')"
        );
        let query = [
            ("$filter", filter),
            ("$top", "15".to_string()),
            ("$select", "displayName,emailAddresses,mobilePhone,businessPhones,companyName,jobTitle".to_string()),
        ];
        let found = self.get("/me/contacts", &query, None).await?;
        Ok(Value::Array(
            items(&found)
                .iter()
                .map(|contact| {
                    json!({
                        "name": contact.get("displayName"),
                        "mail": contact.get("emailAddresses").and_then(Value::as_array).map(|list| list.iter().filter_map(|one| one.get("address").cloned()).collect::<Vec<_>>()),
                        "mobile": contact.get("mobilePhone"),
                        "work": contact.get("businessPhones"),
                        "company": contact.get("companyName"),
                        "title": contact.get("jobTitle"),
                    })
                })
                .collect(),
        ))
    }

    async fn todo_lists(&self) -> Result<Value, String> {
        let found =
            self.get("/me/todo/lists", &[("$select", "id,displayName,wellknownListName".to_string())], None).await?;
        Ok(Value::Array(
            items(&found)
                .iter()
                .map(|list| json!({ "id": list.get("id"), "name": list.get("displayName"), "default": list.get("wellknownListName") == Some(&json!("defaultList")) }))
                .collect(),
        ))
    }

    async fn todo_tasks(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let list = match string(arguments, "list_id") {
            Some(_) => id_of(arguments, "list_id")?,
            None => {
                let lists =
                    self.get("/me/todo/lists", &[("$select", "id,wellknownListName".to_string())], None).await?;
                let default =
                    items(&lists).into_iter().find(|list| list.get("wellknownListName") == Some(&json!("defaultList")));
                default
                    .and_then(|list| list.get("id").and_then(Value::as_str).map(str::to_string))
                    .ok_or("no default To Do list")?
            }
        };
        let mut query = vec![
            ("$top", count_of(arguments).max(10).to_string()),
            ("$select", "id,title,status,importance,dueDateTime,body,createdDateTime".to_string()),
        ];
        if arguments.get("include_done").and_then(Value::as_bool) != Some(true) {
            query.push(("$filter", "status ne 'completed'".to_string()));
        }
        let found = self.get(&format!("/me/todo/lists/{list}/tasks"), &query, None).await?;
        Ok(Value::Array(
            items(&found)
                .iter()
                .map(|task| {
                    json!({
                        "id": task.get("id"),
                        "title": task.get("title"),
                        "status": task.get("status"),
                        "important": task.get("importance") == Some(&json!("high")),
                        "due": task.pointer("/dueDateTime/dateTime"),
                        "note": task.pointer("/body/content").and_then(Value::as_str).map(|text| cut(text.trim(), 500)),
                    })
                })
                .collect(),
        ))
    }

    async fn files_search(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let words = string(arguments, "query").ok_or("query is needed")?.replace('\'', "''");
        let path = format!("/me/drive/root/search(q='{}')", urlencoding_path(&words));
        let query = [
            ("$top", count_of(arguments).to_string()),
            ("$select", "id,name,size,webUrl,lastModifiedDateTime,file,folder".to_string()),
        ];
        let found = self.get(&path, &query, None).await?;
        Ok(Value::Array(
            items(&found)
                .iter()
                .map(|file| {
                    json!({
                        "id": file.get("id"),
                        "name": file.get("name"),
                        "folder": file.get("folder").is_some(),
                        "size": file.get("size"),
                        "changed": file.get("lastModifiedDateTime"),
                        "link": file.get("webUrl"),
                    })
                })
                .collect(),
        ))
    }

    async fn file_read(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let id = id_of(arguments, "id")?;
        let item =
            self.get(&format!("/me/drive/items/{id}"), &[("$select", "id,name,size,file".to_string())], None).await?;
        let name = item.get("name").and_then(Value::as_str).unwrap_or("file").to_string();
        if item.get("file").is_none() {
            return Err("this is a folder, not a file".into());
        }
        if item.get("size").and_then(Value::as_u64).unwrap_or(0) > FILE_MAX {
            return Err(format!("the file is bigger than {} MB", FILE_MAX / 1024 / 1024));
        }
        if !crate::bus::providers::files::text::readable(&name) {
            return Err("its text is read for txt, md, csv, json, rtf, docx, xlsx and pdf".into());
        }
        let request = self.client.get(format!("{}/me/drive/items/{id}/content", self.link.places.graph));
        let answer = self.ask(request).await?;
        let bytes = answer.bytes().await.map_err(|_| "the file did not come".to_string())?;
        if bytes.len() as u64 > FILE_MAX {
            return Err(format!("the file is bigger than {} MB", FILE_MAX / 1024 / 1024));
        }
        // The readers take a file: it lies in the system's temporary folder while it is read, then goes.
        let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
        let text = tokio::task::spawn_blocking(move || -> Result<String, String> {
            let random = crate::utils::ids::random_hex(8);
            let path = std::env::temp_dir().join(format!("duowave-m365-{random}.{extension}"));
            std::fs::write(&path, &bytes).map_err(|error| error.to_string())?;
            let text = crate::bus::providers::files::text::text_of(&path);
            let _ = std::fs::remove_file(&path);
            text
        })
        .await
        .map_err(|error| error.to_string())??;
        Ok(json!({ "name": name, "text": cut(&text, TEXT_MAX) }))
    }

    async fn notes_pages(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let words = string(arguments, "query").map(str::to_lowercase);
        let top = if words.is_some() { 100 } else { count_of(arguments) };
        let query = [
            ("$top", top.to_string()),
            ("$select", "id,title,lastModifiedDateTime,links,parentSection".to_string()),
            ("$orderby", "lastModifiedDateTime desc".to_string()),
        ];
        let found = self.get("/me/onenote/pages", &query, None).await?;
        let pages = items(&found)
            .into_iter()
            .filter(|page| {
                let title = page.get("title").and_then(Value::as_str).unwrap_or_default().to_lowercase();
                words.as_ref().is_none_or(|words| words.split_whitespace().all(|word| title.contains(word)))
            })
            .take(count_of(arguments) as usize)
            .map(|page| {
                json!({
                    "id": page.get("id"),
                    "title": page.get("title"),
                    "changed": page.get("lastModifiedDateTime"),
                    "section": page.pointer("/parentSection/displayName"),
                    "link": page.pointer("/links/oneNoteWebUrl/href"),
                })
            })
            .collect();
        Ok(Value::Array(pages))
    }

    async fn note_read(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let id = id_of(arguments, "id")?;
        let request = self.client.get(format!("{}/me/onenote/pages/{id}/content", self.link.places.graph));
        let answer = self.ask(request).await?;
        let html = answer.text().await.map_err(|_| "the page did not come".to_string())?;
        Ok(json!(cut(&text_of_html(&html), TEXT_MAX)))
    }

    async fn teams_chats(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let query = [
            ("$top", count_of(arguments).to_string()),
            ("$expand", "lastMessagePreview".to_string()),
            ("$orderby", "lastMessagePreview/createdDateTime desc".to_string()),
        ];
        let found = self.get("/me/chats", &query, None).await?;
        Ok(Value::Array(
            items(&found)
                .iter()
                .map(|chat| {
                    json!({
                        "id": chat.get("id"),
                        "topic": chat.get("topic"),
                        "kind": chat.get("chatType"),
                        "last": chat.pointer("/lastMessagePreview/body/content").and_then(Value::as_str).map(|html| cut(&text_of_html(html), 300)),
                        "from": chat.pointer("/lastMessagePreview/from/user/displayName"),
                        "when": chat.pointer("/lastMessagePreview/createdDateTime"),
                    })
                })
                .collect(),
        ))
    }

    async fn teams_messages(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let chat = id_of(arguments, "chat_id")?;
        let found =
            self.get(&format!("/me/chats/{chat}/messages"), &[("$top", count_of(arguments).to_string())], None).await?;
        Ok(Value::Array(
            items(&found)
                .iter()
                .filter(|message| message.get("messageType") == Some(&json!("message")))
                .map(|message| {
                    json!({
                        "from": message.pointer("/from/user/displayName"),
                        "when": message.get("createdDateTime"),
                        "text": message.pointer("/body/content").and_then(Value::as_str).map(|html| cut(&text_of_html(html), 2000)),
                    })
                })
                .collect(),
        ))
    }
}

fn items(found: &Value) -> Vec<Value> {
    found.get("value").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn message_brief(message: &Value) -> Value {
    json!({
        "id": message.get("id"),
        "subject": message.get("subject"),
        "from": message.pointer("/from/emailAddress/name"),
        "fromAddress": message.pointer("/from/emailAddress/address"),
        "received": message.get("receivedDateTime"),
        "read": message.get("isRead"),
        "preview": message.get("bodyPreview"),
        "link": message.get("webLink"),
    })
}

fn addresses(list: Option<&Value>) -> Vec<Value> {
    list.and_then(Value::as_array)
        .map(|list| list.iter().filter_map(|one| one.pointer("/emailAddress/address").cloned()).collect())
        .unwrap_or_default()
}

/// Words inside `search(q='…')`, which is a path: what a path may not hold is escaped.
fn urlencoding_path(words: &str) -> String {
    url::form_urlencoded::byte_serialize(words.as_bytes()).collect::<String>().replace('+', "%20")
}

/// A page's or a message's text: the tags taken away, line breaks where blocks end, the common entities read.
pub fn text_of_html(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        text.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[open + 1..open + close].trim_start_matches('/').to_ascii_lowercase();
        let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if matches!(name.as_str(), "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
            text.push('\n');
        }
        let after = &rest[open + close + 1..];
        rest = if matches!(name.as_str(), "script" | "style") && !rest[open + 1..].starts_with('/') {
            after.find(&format!("</{name}")).map(|end| &after[end..]).unwrap_or("")
        } else {
            after
        };
    }
    text.push_str(rest);
    let text = text
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_reads_as_text() {
        let html = "<html><head><style>p{}</style></head><body><h1>Plan</h1><p>One &amp; two</p><div>Three<br>Four</div></body></html>";
        assert_eq!(text_of_html(html), "Plan\nOne & two\nThree\nFour");
    }

    #[test]
    fn a_directory_is_an_id_a_domain_or_a_kind_of_account() {
        for good in ["organizations", "contoso.onmicrosoft.com", "0f0e0d0c-0b0a-0908-0706-050403020100"] {
            assert!(tenant_ok(good), "{good}");
        }
        for bad in ["", "../x", "a/b", "a?b", ".x"] {
            assert!(!tenant_ok(bad), "{bad}");
        }
        assert!(scopes_for("consumers").split(' ').all(|scope| scope != "Chat.Read"));
        assert!(scopes_for("contoso.com").contains("Chat.Read"));
    }

    #[test]
    fn every_tool_reads_but_sending_mail() {
        let tools = tools();
        assert_eq!(tools.len(), 13);
        for tool in &tools {
            let reads = tool["annotations"]["readOnlyHint"] == json!(true);
            assert_eq!(reads, tool["name"] != json!("mail_send"), "{}", tool["name"]);
        }
    }
}
