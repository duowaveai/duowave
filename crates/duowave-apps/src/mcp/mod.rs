//! MCP servers: their connections and tools. The station's sessions take tools from here (`McpService::offer` and
//! `McpOffer::run`); the panel's test chat («Спросить мозг») asks the model with them.

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::Router;

/// An agent's results as cards: its format checked and turned into card parts
/// (docs/plans/own-agent/result-cards.md).
pub mod agent_cards;
/// `files_take`: files of the person's own folders for the agent of the home's own machine, as copies
/// (docs/plans/file-marks.md, section 10).
pub mod agent_files;
pub mod agent_hears;
/// «Свой агент» by its address and key (docs/plans/own-agent/first-version.md): its tasks and its connections.
pub mod agent_link;
pub mod agent_marks;
pub mod agent_media;
/// `/agent/v1`: the model door, an agent thinks with «Мышление»'s model and DuoWave's key
/// (docs/plans/own-agent/home-agent.md, stage 1).
pub mod agent_model;
/// `page_save` and `page_open`: a page of an agent with no computer (docs/plans/task-threads.md, section 18).
pub mod agent_pages;
/// An agent's outside MCP servers through DuoWave: the servers allowed with «Агенту можно», on the home line
/// (docs/plans/own-agent/result-cards.md, stage 7).
pub mod agent_servers;
pub mod ask_controller;
pub mod for_systems;
/// A question the home has about an agent's call, seen through to its answer (docs/plans/home-questions.md).
mod home_asks;
/// `/mcp/home`: DuoWave's MCP server for an agent on this computer (docs/plans/own-agent.md, stage 1).
pub mod home_line;
/// The picture an item's page names for itself, for an agent's card (docs/plans/own-agent/result-cards.md).
pub mod link_pictures;
/// A file a connection's program on this computer made and named (docs/plans/show-in-chat.md).
mod local_file;
/// The model's `look_at`: a thing of the talk seen or read again (docs/plans/chat-attach.md, section 9).
pub mod look_at;
pub mod mcp_address;
pub mod mcp_background;
pub mod mcp_cards;
pub mod mcp_connection;
pub mod mcp_controller;
pub mod mcp_import;
mod mcp_legacy_sse;
pub mod mcp_oauth;
pub mod mcp_presets;
pub mod mcp_prompt;
pub mod mcp_registry;
pub mod mcp_service;
pub mod mcp_tools;
/// The windows of the servers' tools (MCP Apps, docs/plans/mcp-apps.md): views, their pages, their content policy.
pub mod mcp_views;
pub mod microsoft365;
/// The pictures, sounds and files of a server's answer, held to be shown (docs/plans/show-in-chat.md).
pub mod pieces;
pub mod sheet;
/// The model's `show_in_chat` (docs/plans/show-in-chat.md).
pub mod show_in_chat;
/// Thinking's `show_card`: a one-time look in the chat (docs/plans/widgets-apps.md, stage 3).
pub mod talk_skill;
/// The servers' background tools as works of the talk (was talk/tool_work.rs).
pub mod talk_work;
pub mod thinking_card;

#[cfg(any(test, feature = "testing"))]
pub mod fixtures;

pub use ask_controller::{AskDialog, AskEvent, AskModel, AskToolbox};
pub use mcp_service::{Cancelled, McpOffer, McpService, OfferOptions, OfferServer, ToolOutcome};

crate::route_needs!(Arc<McpService>, Arc<crate::connectors::ConnectorsService>, Arc<crate::secrets::SecretsService>);

/// The MCP protocol versions our own servers (/mcp/home, /mcp/workshop, /mcp/plugins) implement, the newest first.
pub const PROTOCOLS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// The version an `initialize` is answered with (docs/plans/agent-first.md, §7): the one asked when we implement it,
/// else our newest, so a client never reads that we speak a version we do not.
pub fn protocol_answer(asked: Option<&str>) -> &'static str {
    asked.and_then(|asked| PROTOCOLS.iter().find(|known| **known == asked)).copied().unwrap_or(PROTOCOLS[0])
}

/// The largest body these routes read: Express's default for JSON, as the Node gateway had it. A body is read before
/// the route asks who is calling, so its size is the bound on what anyone who reaches the port can make us parse.
pub const BODY_LIMIT: usize = 100 * 1024;

/// `/api/v1/mcp/…` and the check chat, `/api/v1/brain/ask`.
pub fn routes<S: RouteNeeds>() -> Router<S> {
    mcp_controller::routes().merge(ask_controller::routes()).layer(DefaultBodyLimit::max(BODY_LIMIT))
}

#[cfg(test)]
mod protocol_tests {
    use super::*;

    #[test]
    fn a_version_we_do_not_speak_is_answered_with_our_newest() {
        assert_eq!(protocol_answer(Some("2025-03-26")), "2025-03-26");
        assert_eq!(protocol_answer(Some("2099-01-01")), "2025-06-18");
        assert_eq!(protocol_answer(None), "2025-06-18");
    }
}
