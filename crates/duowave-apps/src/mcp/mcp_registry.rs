//! «Найти ещё» (docs/plans/connections.md, §3): the open MCP Registry's read API, searched by words when the person
//! asks, page by page through its cursor. Nothing of the registry is kept here: a find is added the way «Свой сервер»
//! is, with «Агенту можно» off, and only the search words leave the home (the panel says so under the field). A find's
//! icon is not fetched: that would tell another server about the home.
//!
//! `GET <registry>/v0.1/servers?search=<words>&limit=<n>&version=latest&cursor=<c>` answers
//! `{servers: [{server: {name, title?, description, version, websiteUrl?, remotes: [{type, url, headers?}],
//! packages: [{registryType, identifier, version, transport: {type}, environmentVariables?, packageArguments?}]},
//! _meta}], metadata: {nextCursor?}}`.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use super::mcp_cards::Cards;
use super::mcp_presets::AuthKind;
use crate::utils::http::client_builder;

/// The open registry's list of servers.
pub const REGISTRY: &str = "https://registry.modelcontextprotocol.io/v0.1/servers";
/// Finds a page.
const PAGE: usize = 25;
const TIMEOUT: Duration = Duration::from_secs(12);
/// What a page may weigh.
const MAX_BYTES: usize = 4 << 20;
/// The words searched, at most.
pub const MAX_WORDS: usize = 100;
const MAX_CURSOR: usize = 512;
const MAX_TEXT: usize = 600;
const MAX_ENV: usize = 16;

/// A server of the registry as this hub can add it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Find {
    /// The registry's name: `io.github.owner/server`.
    pub name: String,
    pub title: String,
    pub description: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    /// Its servers by address: shown with the address in full (the registry checks the name's owner, not the
    /// address's).
    pub remotes: Vec<Remote>,
    /// Its programs: only on a computer.
    pub programs: Vec<Program>,
    /// A card of this hub with the same address: the find shows as the card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub url: String,
    /// The headers it asks for: a key goes in as a header of its own.
    pub headers: Vec<Variable>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    /// `npx` or `uvx`.
    pub command: String,
    pub args: Vec<String>,
    /// The package with its version, for the panel to say what the first start downloads.
    pub package: String,
    pub env: Vec<Variable>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Variable {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub required: bool,
    pub secret: bool,
}

/// One page of finds and the cursor of the next.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub finds: Vec<Find>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// The registry's page for these words, as this hub can use it: programs only where `programs` (a computer).
pub async fn search(
    registry: &str,
    words: &str,
    cursor: Option<&str>,
    programs: bool,
    cards: &Cards,
) -> Result<Page, String> {
    let words = words.trim();
    if words.is_empty() || words.chars().count() > MAX_WORDS || words.chars().any(char::is_control) {
        return Err(crate::tr!(services::write_what_to));
    }
    let mut url = url::Url::parse(registry).map_err(|error| error.to_string())?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("search", words).append_pair("limit", &PAGE.to_string()).append_pair("version", "latest");
        if let Some(cursor) = cursor.map(str::trim).filter(|cursor| !cursor.is_empty()) {
            if cursor.len() > MAX_CURSOR || cursor.chars().any(char::is_control) {
                return Err(crate::tr!(services::this_page_of));
            }
            query.append_pair("cursor", cursor);
        }
    }
    let unreachable = || crate::tr!(services::mcp_registry_does);
    let client = client_builder().timeout(TIMEOUT).build().map_err(|error| error.to_string())?;
    let answer = client.get(url).header("Accept", "application/json").send().await.map_err(|error| {
        tracing::info!(target: "mcp", "registry: {error}");
        unreachable()
    })?;
    if !answer.status().is_success() {
        tracing::info!(target: "mcp", "registry: HTTP {}", answer.status());
        return Err(unreachable());
    }
    let bytes = answer.bytes().await.map_err(|_| unreachable())?;
    if bytes.len() > MAX_BYTES {
        return Err(unreachable());
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| unreachable())?;
    Ok(page_of(&value, programs, cards))
}

/// A page read from the registry's answer: a server it cannot add here is left out.
pub fn page_of(value: &Value, programs: bool, cards: &Cards) -> Page {
    let finds = value
        .get("servers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| find_of(item.get("server")?, programs, cards))
        .collect();
    let next = value
        .pointer("/metadata/nextCursor")
        .and_then(Value::as_str)
        .filter(|cursor| !cursor.is_empty() && cursor.len() <= MAX_CURSOR && !cursor.chars().any(char::is_control))
        .map(str::to_string);
    Page { finds, next }
}

fn find_of(server: &Value, programs: bool, cards: &Cards) -> Option<Find> {
    let text = |key: &str| server.get(key).and_then(Value::as_str).map(clean).filter(|text| !text.is_empty());
    let name = text("name").filter(|name| name.len() <= 200)?;
    let remotes: Vec<Remote> =
        server.get("remotes").and_then(Value::as_array).into_iter().flatten().filter_map(remote_of).collect();
    let programs: Vec<Program> = if programs {
        server.get("packages").and_then(Value::as_array).into_iter().flatten().filter_map(program_of).collect()
    } else {
        Vec::new()
    };
    if remotes.is_empty() && programs.is_empty() {
        return None;
    }
    let card = remotes.iter().find_map(|remote| {
        let address = same_address(&remote.url)?;
        cards
            .all()
            .iter()
            .find(|card| card.body.url.as_deref().and_then(same_address).as_deref() == Some(address.as_str()))
            .map(|card| card.id.clone())
    });
    let short = name.rsplit('/').next().unwrap_or(&name).to_string();
    Some(Find {
        title: text("title").unwrap_or(short),
        description: text("description").unwrap_or_default(),
        version: text("version").filter(|version| version.len() <= 64).unwrap_or_default(),
        website: text("websiteUrl").filter(|url| https(url)),
        name,
        remotes,
        programs,
        card,
    })
}

/// A server by address: streamable HTTP or SSE, at an https address with nothing to fill in.
fn remote_of(remote: &Value) -> Option<Remote> {
    let kind = remote.get("type").and_then(Value::as_str)?;
    if !matches!(kind, "streamable-http" | "sse") {
        return None;
    }
    let url = remote.get("url").and_then(Value::as_str)?.trim();
    if !https(url) || url.contains('{') || url.len() > 2000 {
        return None;
    }
    let headers = variables(remote.get("headers"), |name| {
        !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    Some(Remote { url: url.to_string(), headers })
}

/// A program the hub can run: an npm package by `npx`, a PyPI one by `uvx`, over stdio, with no argument to fill in.
fn program_of(package: &Value) -> Option<Program> {
    let text = |key: &str| package.get(key).and_then(Value::as_str).map(str::trim);
    if package.pointer("/transport/type").and_then(Value::as_str) != Some("stdio") {
        return None;
    }
    let identifier = text("identifier")?;
    let version = text("version").filter(|version| exact_version(version))?;
    let needs_more = package
        .get("packageArguments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|argument| argument.get("isRequired").and_then(Value::as_bool) == Some(true));
    if needs_more {
        return None;
    }
    let (command, spec) = match text("registryType")? {
        "npm" if npm_name(identifier) => ("npx", format!("{identifier}@{version}")),
        "pypi" if pypi_name(identifier) => ("uvx", format!("{identifier}=={version}")),
        _ => return None,
    };
    let args = if command == "npx" { vec!["-y".to_string(), spec.clone()] } else { vec![spec.clone()] };
    let env = variables(package.get("environmentVariables"), |name| {
        !name.is_empty()
            && name.len() <= 64
            && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    });
    Some(Program { command: command.to_string(), args, package: spec, env })
}

fn variables(list: Option<&Value>, fits: impl Fn(&str) -> bool) -> Vec<Variable> {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|variable| {
            let name = variable.get("name").and_then(Value::as_str)?.trim();
            fits(name).then(|| Variable {
                name: name.to_string(),
                description: variable.get("description").and_then(Value::as_str).map(clean).unwrap_or_default(),
                required: variable.get("isRequired").and_then(Value::as_bool).unwrap_or(false),
                secret: variable.get("isSecret").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .take(MAX_ENV)
        .collect()
}

/// A text of the registry as the panel may show it: one line of plain characters, cut to size.
fn clean(text: &str) -> String {
    let line: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

fn https(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some())
}

/// An address as two servers compare: host in lower case, no trailing slash, no query.
fn same_address(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let port = url.port().map(|port| format!(":{port}")).unwrap_or_default();
    Some(format!("{}://{host}{port}{}", url.scheme(), url.path().trim_end_matches('/')))
}

/// A version pinned whole: `1.2.3`, `2026.11.4`, `0.4.0-beta.1` — never a range.
fn exact_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version.chars().next().is_some_and(|c| c.is_ascii_digit())
        && version.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
}

fn npm_name(name: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._~".contains(c))
    };
    name.len() <= 214
        && match name.strip_prefix('@') {
            Some(scoped) => scoped.split_once('/').is_some_and(|(scope, part)| plain(scope) && plain(part)),
            None => plain(name),
        }
}

fn pypi_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
}

/// How a server by address lets clients in, asked before it is added: an `initialize` without a key. A refusal that
/// names its protected-resource metadata, or a server that has one, wants a sign-in; another refusal, a key; an
/// answer, nothing. A server that does not answer is taken as needing nothing: its card then says why.
pub async fn probe(url: &str) -> Result<AuthKind, String> {
    let parsed = url::Url::parse(url).ok().filter(|url| matches!(url.scheme(), "http" | "https"));
    let parsed = parsed.ok_or_else(|| crate::tr!(services::enter_server_address))?;
    let client = client_builder()
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::limited(3))
        .build()
        .map_err(|error| error.to_string())?;
    let hello = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "DuoWave", "version": crate::VERSION } }
    });
    let answer =
        client.post(parsed.clone()).header("Accept", "application/json, text/event-stream").json(&hello).send().await;
    let Ok(answer) = answer else { return Ok(AuthKind::None) };
    let status = answer.status().as_u16();
    if status != 401 && status != 403 {
        return Ok(AuthKind::None);
    }
    let challenge = answer
        .headers()
        .get(reqwest::header::WWW_AUTHENTICATE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if challenge.contains("resource_metadata") {
        return Ok(AuthKind::Oauth);
    }
    let mut metadata = parsed.clone();
    metadata.set_query(None);
    let path = parsed.path().trim_end_matches('/').to_string();
    metadata.set_path(&format!("/.well-known/oauth-protected-resource{path}"));
    let found = client.get(metadata).send().await.is_ok_and(|answer| answer.status().is_success());
    Ok(if found { AuthKind::Oauth } else { AuthKind::Token })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::mcp::mcp_cards;

    fn cards() -> Cards {
        Cards::of(mcp_cards::built_in(), Vec::new())
    }

    #[test]
    fn reads_a_page_keeps_what_this_hub_can_add_and_shows_a_known_address_as_its_card() {
        let page = json!({
            "servers": [
                { "server": { "name": "com.notion/mcp", "title": "Notion", "description": "Pages\nand\tdatabases",
                    "version": "1.0.0", "remotes": [{ "type": "streamable-http", "url": "https://mcp.notion.com/mcp/" }] } },
                { "server": { "name": "io.github.someone/weather", "description": "Weather", "version": "0.3.1",
                    "websiteUrl": "javascript:alert(1)",
                    "packages": [
                        { "registryType": "npm", "identifier": "@someone/weather-mcp", "version": "0.3.1",
                          "transport": { "type": "stdio" },
                          "environmentVariables": [{ "name": "WEATHER_KEY", "isRequired": true, "isSecret": true }, { "name": "bad name" }] },
                        { "registryType": "npm", "identifier": "ranged", "version": "^1.0.0", "transport": { "type": "stdio" } },
                        { "registryType": "oci", "identifier": "docker.io/x/y", "version": "1", "transport": { "type": "stdio" } },
                        { "registryType": "pypi", "identifier": "needs-args", "version": "1.0.0", "transport": { "type": "stdio" },
                          "packageArguments": [{ "type": "positional", "isRequired": true }] }
                    ] } },
                { "server": { "name": "io.github.x/templated", "remotes": [{ "type": "sse", "url": "https://{tenant}.x.example/sse" }] } },
                { "server": { "name": "io.github.x/plain", "remotes": [{ "type": "streamable-http", "url": "http://insecure.example/mcp" }] } }
            ],
            "metadata": { "nextCursor": "io.github.x/plain:1.0.0", "count": 4 }
        });
        let found = page_of(&page, true, &cards());
        assert_eq!(found.next.as_deref(), Some("io.github.x/plain:1.0.0"));
        let names: Vec<&str> = found.finds.iter().map(|find| find.name.as_str()).collect();
        assert_eq!(names, ["com.notion/mcp", "io.github.someone/weather"], "nothing to add, nothing shown");
        let notion = &found.finds[0];
        assert_eq!(notion.card.as_deref(), Some("p-1619444c0c30"), "the built-in card of the same address");
        assert_eq!(notion.description, "Pages and databases");
        let weather = &found.finds[1];
        assert_eq!((weather.title.as_str(), weather.website.as_deref()), ("weather", None));
        assert_eq!(weather.programs.len(), 1, "a range, an image and a program wanting arguments are left out");
        let program = &weather.programs[0];
        assert_eq!(
            (program.command.as_str(), program.args.clone()),
            ("npx", vec!["-y".to_string(), "@someone/weather-mcp@0.3.1".into()])
        );
        assert_eq!(program.env.iter().map(|env| env.name.as_str()).collect::<Vec<_>>(), ["WEATHER_KEY"]);
        assert!(program.env[0].secret && program.env[0].required);
        // A station's hub runs no programs: such a find is not shown there.
        let station = page_of(&page, false, &cards());
        assert_eq!(station.finds.len(), 1);
    }

    #[test]
    fn checks_names_and_versions_before_a_program_is_run() {
        assert!(npm_name("@scope/name-1.2") && npm_name("plain") && !npm_name("@scope") && !npm_name("Upper"));
        assert!(!npm_name("../x") && !npm_name("a b") && !npm_name(".hidden"));
        assert!(pypi_name("mcp-server-fetch") && !pypi_name("-x") && !pypi_name("a;rm"));
        assert!(
            exact_version("2026.11.4")
                && exact_version("0.4.0-beta.1")
                && !exact_version("^1")
                && !exact_version("latest")
        );
        assert_eq!(same_address("https://MCP.Notion.com/mcp/?x=1").as_deref(), Some("https://mcp.notion.com/mcp"));
    }

    #[tokio::test]
    async fn searches_by_words_only_and_tells_a_silent_registry_apart() {
        let refused = search("http://127.0.0.1:9/v0.1/servers", "  ", None, true, &cards()).await.unwrap_err();
        assert!(refused.contains("что искать"), "{refused}");
        let silent = search("http://127.0.0.1:9/v0.1/servers", "notion", None, true, &cards()).await.unwrap_err();
        assert!(silent.contains("не отвечает"), "{silent}");
    }

    #[tokio::test]
    async fn tells_how_a_server_lets_clients_in() {
        let cloud = crate::mcp::fixtures::cloud().await;
        assert_eq!(probe(&format!("{}/mcp", cloud.base)).await.unwrap(), AuthKind::Oauth);
        let open = crate::mcp::fixtures::spawn(crate::mcp::fixtures::modern_http()).await;
        assert_eq!(probe(&format!("{open}/mcp")).await.unwrap(), AuthKind::None);
        assert!(probe("ftp://x").await.is_err());
    }
}
