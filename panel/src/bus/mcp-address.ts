// An app's right to call a home's MCP connection (docs/plans/widgets-apps.md, §7): `call:mcp/<connection>` for all of
// its tools, `call:mcp/<connection>/<tool>` for one. No DOM and no words here: scripts/panel-check.ts runs it; the
// words are in bus/mcp-titles.ts.

export interface McpAddress {
    /** The connection's id (`mcp_servers.id`). */
    server: string;
    /** One tool of it; none: all of its tools. */
    tool?: string;
}

/**
 * The connection and tool a right or a bus address names: `call:mcp/notion`, `call:mcp/notion/search`, `mcp/notion/*`.
 * Anything else, null.
 */
export function mcpAddressOf(right: string): McpAddress | null {
    const address = right.replace(/^(see|listen|call|edit):/, '');
    const match = /^mcp\/([^/\s]+)(?:\/([^/\s]+))?$/.exec(address);
    if (!match) return null;
    const [, server, tool] = match;
    if (server === '*') return null;
    return tool && tool !== '*' ? { server, tool } : { server };
}
