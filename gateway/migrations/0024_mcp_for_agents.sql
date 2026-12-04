-- «Агенту можно» (docs/plans/own-agent/result-cards.md, «MCP servers through DuoWave»): agents may use this server's
-- tools over the home line, and DuoWave calls the server for them with its own keys. Off for every server at first.
ALTER TABLE mcp_servers ADD COLUMN agents INTEGER NOT NULL DEFAULT 0;
