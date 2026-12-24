// The home's MCP connections by id, for the words of an app's right to call one (docs/plans/widgets-apps.md, §7):
// «Звать подключение «Notion»», «Звать «search» у подключения «Notion»». The list is read once per panel and again
// when a sheet asks after a change; until it comes, or for a connection it does not have, the id stands for the title.

import { useEffect, useState } from 'preact/hooks';

import { api } from '../api';
import { tr } from '../i18n';
import { mcpAddressOf } from './mcp-address';

interface Known {
    title: string;
    /** It is reached over the internet: what the app sends it leaves the home. */
    cloud: boolean;
}

let known: Map<string, Known> | null = null;
let reading: Promise<void> | null = null;
const listeners = new Set<() => void>();

/** Read the connections' list once (more callers wait for the same read). Refused (no right): ids stay as they are. */
export function loadMcpTitles(again = false): Promise<void> {
    if (reading && !again) return reading;
    reading = api
        .mcp()
        .then((view) => {
            known = new Map(view.servers.map((server) => [server.id, { title: server.title, cloud: server.cloud }]));
        })
        .catch(() => {
            known ??= new Map();
        })
        .finally(() => {
            for (const listener of [...listeners]) listener();
        });
    return reading;
}

/** Does any of these rights call an MCP connection: then its title is worth reading. */
export function hasMcpRight(rights: readonly string[]): boolean {
    return rights.some((right) => mcpAddressOf(right) !== null);
}

/** Wait for the connections' titles when these rights need them (a question asked as text, once). */
export async function mcpTitlesFor(rights: readonly string[]): Promise<void> {
    if (!known && hasMcpRight(rights)) await loadMcpTitles();
}

/**
 * A component that shows these rights: when one calls an MCP connection, the connections' list is read once, and the
 * component is drawn again when the titles come.
 */
export function useMcpTitles(rights: readonly string[]): void {
    const [, rerender] = useState(0);
    const needed = hasMcpRight(rights);
    useEffect(() => {
        if (!needed) return;
        const update = () => rerender((n) => n + 1);
        listeners.add(update);
        if (!known) void loadMcpTitles();
        return () => {
            listeners.delete(update);
        };
    }, [needed]);
}

/**
 * A right to call an MCP connection in words, or null for any other right. `out`: something leaves the home, drawn
 * amber like the cloud voice: a connection over the internet, or one the panel does not know yet.
 */
export function mcpRightWords(right: string): { title: string; name: string; out: boolean } | null {
    const address = mcpAddressOf(right);
    if (!address) return null;
    const entry = known?.get(address.server);
    const title = entry?.title || address.server;
    return {
        title: address.tool ? tr.bus.mcpToolRight(address.tool, title) : tr.bus.mcpRight(title),
        name: title,
        out: entry ? entry.cloud : true,
    };
}

/** The connection's title for a bus address `mcp/<id>[/<tool>]`, or null for any other address. */
export function mcpPatternTitle(pattern: string): string | null {
    const address = mcpAddressOf(pattern);
    if (!address) return null;
    const title = known?.get(address.server)?.title || address.server;
    return address.tool ? tr.bus.mcpToolPattern(address.tool, title) : tr.bus.mcpPattern(title);
}
