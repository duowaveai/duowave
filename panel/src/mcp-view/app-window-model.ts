// An app's HTML window (docs/plans/widgets-apps.md, stage 6), without the DOM: what a part's `window` brings into the
// panel (a screen, a desk tile), where each tool of the page goes, and the answers in MCP's shape. app-window.tsx
// draws it, plugins/loader.ts registers it, scripts/panel-check.ts runs this module.

import type { PanelPart, PanelWindow } from '../api';

/** The tile's id among the app's desk widgets: its desk key is `package.<id>.window`. */
export const WINDOW_TILE = 'window';

/** The tools the panel answers itself; any other name is one of the app's own calls. */
const PANEL_TOOLS = { duowave_file: 'file', duowave_theme: 'theme', duowave_language: 'language' } as const;

export type ToolRoute = 'file' | 'theme' | 'language' | 'app';

export interface WindowSection {
    id: string;
    title: string;
    icon?: string;
    nav: 'link';
}

type TileSize = 'small' | 'wide' | 'tall' | 'large';

export interface WindowTile {
    id: string;
    title: string;
    icon?: string;
    /** The size it lands in (docs/plans/desk-widgets.md, «Grid and sizes»). */
    size: TileSize;
    /** The sizes it takes. */
    sizes: TileSize[];
    initial: boolean;
}

const TILE_SIZES: readonly string[] = ['small', 'wide', 'tall', 'large'];

/** A tile's size as the manifest says it: one of the four, else large (the old default). */
export function tileSize(size: unknown): TileSize {
    return typeof size === 'string' && TILE_SIZES.includes(size) ? (size as TileSize) : 'large';
}

/**
 * The sizes a tile takes: its manifest's list, else the old three (small, wide and large: an old tile scrolls inside a
 * wide box, it was never drawn tall). Its own size is always one of them.
 */
export function tileSizes(size: unknown, sizes: unknown): TileSize[] {
    const own = tileSize(size);
    const listed = Array.isArray(sizes) ? [...new Set(sizes.filter((entry): entry is TileSize => typeof entry === 'string' && TILE_SIZES.includes(entry)))] : [];
    const list = listed.length ? listed : (['small', 'wide', 'large'] as TileSize[]);
    return list.includes(own) ? list : [own, ...list];
}

/** A tool's answer as MCP gives it. */
export interface ToolResult {
    content: Array<{ type: 'text'; text: string } | { type: 'image'; data: string; mimeType: string }>;
    structuredContent?: Record<string, unknown>;
    isError?: boolean;
}

/** What a part's window brings: a screen (`app-<id>`, opened by a link) and a desk tile. No window: nothing. */
export function windowContributions(part: Pick<PanelPart, 'id' | 'title' | 'window'>): { section?: WindowSection; tile?: WindowTile } {
    const window = part.window;
    if (!window || typeof window.page !== 'string' || !window.page) return {};
    const icon = window.icon || undefined;
    return {
        ...(window.screen ? { section: { id: `app-${part.id}`, title: part.title, icon, nav: 'link' as const } } : {}),
        ...(window.tile
            ? { tile: { id: WINDOW_TILE, title: part.title, icon, size: tileSize(window.tile.size), sizes: tileSizes(window.tile.size, window.tile.sizes), initial: !!window.tile.initial } }
            : {}),
    };
}

/** Where a page's `tools/call` goes: the three extras to the panel, any other name to the app's own function. */
export function toolRoute(name: string): ToolRoute {
    return Object.prototype.hasOwnProperty.call(PANEL_TOOLS, name) ? PANEL_TOOLS[name as keyof typeof PANEL_TOOLS] : 'app';
}

/** A value as a tool's answer: its JSON as text, and the value itself when it is an object. */
export function asToolResult(value: unknown): ToolResult {
    const text = JSON.stringify(value === undefined ? null : value);
    const structured = value !== null && typeof value === 'object' && !Array.isArray(value);
    return { content: [{ type: 'text', text }], ...(structured ? { structuredContent: value as Record<string, unknown> } : {}) };
}

/** A tool that did not run, with why. */
export function refusal(text: string): ToolResult {
    return { isError: true, content: [{ type: 'text', text }] };
}

/**
 * A draft's window from its manifest's `contributes.panel.window` (`true` or `{icon, screen, tile, prefersBorder}`),
 * read as the gateway reads it: `screen` true unless said, a tile `large` and not on the desk at once unless said.
 */
export function windowOfManifest(field: unknown, app: string, page: string): PanelWindow | null {
    if (field !== true && (field === null || typeof field !== 'object' || Array.isArray(field))) return null;
    const spec = (field === true ? {} : field) as { icon?: unknown; screen?: unknown; tile?: unknown; prefersBorder?: unknown };
    const tile = spec.tile && typeof spec.tile === 'object' ? (spec.tile as { size?: unknown; sizes?: unknown; initial?: unknown }) : null;
    return {
        uri: `ui://${app}/window.html`,
        page,
        ...(typeof spec.icon === 'string' && spec.icon ? { icon: spec.icon } : {}),
        screen: spec.screen !== false,
        ...(tile ? { tile: { size: tileSize(tile.size), sizes: tileSizes(tile.size, tile.sizes), initial: tile.initial === true } } : {}),
        ...(typeof spec.prefersBorder === 'boolean' ? { prefersBorder: spec.prefersBorder } : {}),
    };
}
