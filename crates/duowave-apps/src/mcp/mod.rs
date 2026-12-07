//! MCP servers: their connections and tools. The station's sessions take tools from here (`McpService::offer` and
//! `McpOffer::run`); the panel's test chat («Спросить мозг») asks the model with them.

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::Router;

/// An agent's results as cards: its format checked and turned into card parts
/// (docs/plans/own-agent/result-cards.md).
pub mod agent_cards;
/// «Свой агент» by its address and key (docs/plans/own-agent/first-version.md): its tasks and its connections.
pub mod agent_link;
pub mod agent_media;
/// `/agent/v1`: the model door, an agent thinks with «Мышление»'s model and DuoWave's key
/// (docs/plans/own-agent/home-agent.md, stage 1).
pub mod agent_model;
/// An agent's outside MCP servers through DuoWave: the servers allowed with «Агенту можно», on the home line
/// (docs/plans/own-agent/result-cards.md, stage 7).
pub mod agent_servers;
pub mod ask_controller;
pub mod for_systems;
/// `/mcp/home`: DuoWave's MCP server for an agent on this computer (docs/plans/own-agent.md, stage 1).
pub mod home_line;
pub mod mcp_background;
pub mod mcp_connection;
pub mod mcp_controller;
pub mod mcp_import;
mod mcp_legacy_sse;
pub mod mcp_oauth;
pub mod mcp_presets;
pub mod mcp_prompt;
pub mod mcp_service;
pub mod mcp_tools;
/// The windows of the servers' tools (MCP Apps, docs/plans/mcp-apps.md): views, their pages, their content policy.
pub mod mcp_views;
/// The servers' background tools as works of the talk (was talk/tool_work.rs).
pub mod talk_work;
/// Thinking's `show_card`: a one-time look in the chat (docs/plans/widgets-apps.md, stage 3).
pub mod thinking_card;

#[cfg(any(test, feature = "testing"))]
pub mod fixtures;

pub use ask_controller::{AskDialog, AskEvent, AskModel, AskToolbox};
pub use mcp_service::{Cancelled, McpOffer, McpService, OfferOptions, OfferServer, ToolOutcome};

crate::route_needs!(Arc<McpService>, Arc<crate::connectors::ConnectorsService>, Arc<crate::secrets::SecretsService>);

/// The largest body these routes read: Express's default for JSON, as the Node gateway had it. A body is read before
/// the route asks who is calling, so its size is the bound on what anyone who reaches the port can make us parse.
pub const BODY_LIMIT: usize = 100 * 1024;

/// `/api/v1/mcp/…` and the check chat, `/api/v1/brain/ask`.
pub fn routes<S: RouteNeeds>() -> Router<S> {
    mcp_controller::routes().merge(ask_controller::routes()).layer(DefaultBodyLimit::max(BODY_LIMIT))
}
