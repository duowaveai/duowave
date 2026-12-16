//! What every MCP server shares, whatever it was added from: how the gateway reaches it, how it signs in, and the
//! helpers the cards' marks are read with. The ready connections themselves are data now: connection cards
//! (mcp_cards.rs, docs/plans/connections.md): Home Assistant built in, the 7 other presets of before in the main feed.

use serde::{Deserialize, Serialize};

use super::mcp_cards::Card;

/// How the gateway reaches a server: a program on this computer, or an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransportKind {
    Stdio,
    Http,
}

impl TransportKind {
    pub fn parse(value: &str) -> Option<TransportKind> {
        match value {
            "stdio" => Some(TransportKind::Stdio),
            "http" => Some(TransportKind::Http),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TransportKind::Stdio => "stdio",
            TransportKind::Http => "http",
        }
    }
}

/// How a server by address is signed in to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthKind {
    #[default]
    None,
    Token,
    Oauth,
}

impl AuthKind {
    pub fn parse(value: &str) -> Option<AuthKind> {
        match value {
            "none" => Some(AuthKind::None),
            "token" => Some(AuthKind::Token),
            "oauth" => Some(AuthKind::Oauth),
            _ => None,
        }
    }
}

/// Whether a card's list (`long`, `paid`) names this tool: by its name or a `prefix*`, unless a `!name` takes it out.
pub fn names<S: AsRef<str>>(list: &[S], tool: &str) -> bool {
    if list.iter().any(|entry| entry.as_ref().strip_prefix('!') == Some(tool)) {
        return false;
    }
    list.iter().any(|entry| {
        let entry = entry.as_ref();
        match entry.strip_suffix('*') {
            Some(prefix) => !entry.starts_with('!') && tool.starts_with(prefix),
            None => entry == tool,
        }
    })
}

/// Words in a tool's name that say it searches the web, whatever its server (one added by hand).
const SAYS_WEB_SEARCH: &[&str] = &["web_search", "web-search", "websearch", "search_web", "search-web"];

/// Whether a server's tool reaches the web (finding 21 of the hand check of 09.12): a tool a web search card switches
/// on at first sight (`tavily-search`, `web_fetch_exa`; not Apify's store of robots), or one whose name says it
/// searches the web. With none connected «Подключения» suggests one, and an agent with none says it answers from
/// memory.
pub fn searches_the_web(card: Option<&Card>, tool: &str) -> bool {
    let name = tool.to_ascii_lowercase();
    let of_card = card.is_some_and(|card| card.body.web_search && card.body.enable.names.iter().any(|on| on == tool));
    of_card || SAYS_WEB_SEARCH.iter().any(|word| name.contains(word))
}

/// A card's text with the addresses the gateway knows filled in; None while one is unknown.
pub fn filled(text: &str, ha_url: Option<&str>) -> Option<String> {
    if !text.contains("{HA_URL}") {
        return Some(text.to_string());
    }
    let ha = ha_url.filter(|url| !url.is_empty())?;
    Some(text.replace("{HA_URL}", ha.trim_end_matches('/')))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Apify's runs of its Actors: paid and long; its own web search and page reading are neither.
    const APIFY_RUNS: &[&str] = &["call-actor", "apify--*", "!apify--web-search", "!apify--web-fetch"];

    #[test]
    fn a_tool_reaches_the_web_by_its_card_or_its_name() {
        let cards = crate::mcp::mcp_cards::with_feed_for_tests();
        let card = |old: &str| cards.find(Some(old)).map(|card| card.as_ref());
        assert!(
            searches_the_web(card("tavily"), "tavily-search") && searches_the_web(card("tavily"), "tavily-extract")
        );
        assert!(searches_the_web(card("exa"), "web_fetch_exa") && searches_the_web(card("brave"), "brave_news_search"));
        assert!(searches_the_web(card("apify"), "apify--web-search"));
        assert!(!searches_the_web(card("apify"), "search-actors"), "Apify's store of robots is no web search");
        assert!(!searches_the_web(card("todoist"), "find-tasks") && !searches_the_web(None, "search_code"));
        assert!(searches_the_web(None, "Web_Search") && searches_the_web(card("notion"), "search-web"));
        for card in cards.all().iter().filter(|card| card.body.web_search) {
            let reaches = card.body.enable.names.iter().any(|name| searches_the_web(Some(card), name));
            assert!(card.outside() && reaches, "{}", card.id);
        }
    }

    #[test]
    fn names_a_tool_by_its_name_a_prefix_and_takes_one_out() {
        assert!(names(APIFY_RUNS, "call-actor") && names(APIFY_RUNS, "apify--instagram-scraper"));
        assert!(!names(APIFY_RUNS, "apify--web-search") && !names(APIFY_RUNS, "search-actors"));
        let owned: Vec<String> = APIFY_RUNS.iter().map(|name| name.to_string()).collect();
        assert!(names(&owned, "apify--x") && !names(&owned, "apify--web-fetch"));
    }

    #[test]
    fn fills_the_home_assistant_address() {
        assert_eq!(
            filled("{HA_URL}/api/mcp/assist", Some("http://ha.local:8123/")).as_deref(),
            Some("http://ha.local:8123/api/mcp/assist")
        );
        assert_eq!(filled("{HA_URL}/api/mcp/assist", None), None);
        assert_eq!(filled("https://mcp.notion.com/mcp", None).as_deref(), Some("https://mcp.notion.com/mcp"));
    }
}
