// Agents' cards pinned on a desk (docs/plans/widgets-apps.md, §9 and stage 4), without the DOM: the widget key of a
// pinned card, the desk «Поставить на стол» puts it on, and a layout without a card that is gone. The gateway keeps the
// card (`/api/v1/desk/cards/<id>`) and adds `pinned.<id>` to the desk's layout; the panel draws it with the kit.
// scripts/panel-check.ts runs this module.

import type { DeskLayout } from './widgets';

/** The widget keys of pinned cards start so: `pinned.<id>`. */
export const PINNED = 'pinned.';

/** The desks a card is pinned on: the person's own (the hub's) or a project's, one for everyone who sees it. */
export type PinDesk = 'gateway' | `project:${string}`;

export function pinnedKey(id: string): string {
    return `${PINNED}${id}`;
}

/** The card's id of a widget key `pinned.<id>`; null for any other key, and for an empty id or one with a dot or slash. */
export function pinnedIdOf(key: string): string | null {
    if (!key.startsWith(PINNED)) return null;
    const id = key.slice(PINNED.length);
    return id && !/[./\s]/.test(id) ? id : null;
}

/** The pinned cards on a desk: their ids, in the order they were put there, each once. */
export function pinnedIdsOf(layout: Pick<DeskLayout, 'added'>): string[] {
    const ids: string[] = [];
    for (const key of layout.added) {
        const id = pinnedIdOf(key);
        if (id && !ids.includes(id)) ids.push(id);
    }
    return ids;
}

/** Where «Поставить на стол» puts an agent's card: in a project's chat on that project's desk, else on the person's. */
export function pinDeskOf(project?: string | null): PinDesk {
    return project ? `project:${project}` : 'gateway';
}

/**
 * The layout without a key: not put, not hidden, no place, no cells, no order, no «новый» mark. A pinned card taken off
 * the desk or gone (404) leaves nothing behind: it cannot come back from «+», and its cells are free for the next widget.
 */
export function withoutKey(layout: DeskLayout, key: string): DeskLayout {
    const used =
        layout.added.includes(key) ||
        layout.hidden.includes(key) ||
        layout.order.includes(key) ||
        key in layout.places ||
        key in (layout.fresh ?? {}) ||
        key in (layout.cells ?? {}) ||
        !!layout.phone?.order?.includes(key) ||
        key in (layout.phone?.sizes ?? {});
    if (!used) return layout;
    const drop = <T,>(record: Record<string, T> | undefined): Record<string, T> | undefined => {
        const kept = record && Object.fromEntries(Object.entries(record).filter(([entry]) => entry !== key));
        return kept && Object.keys(kept).length ? kept : undefined;
    };
    const phone = layout.phone && {
        ...(layout.phone.order ? { order: layout.phone.order.filter((entry) => entry !== key) } : {}),
        ...(drop(layout.phone.sizes) ? { sizes: drop(layout.phone.sizes) } : {}),
    };
    return {
        ...layout,
        added: layout.added.filter((entry) => entry !== key),
        hidden: layout.hidden.filter((entry) => entry !== key),
        order: layout.order.filter((entry) => entry !== key),
        places: Object.fromEntries(Object.entries(layout.places).filter(([entry]) => entry !== key)),
        fresh: drop(layout.fresh),
        cells: drop(layout.cells),
        phone: phone && Object.keys(phone).length ? phone : undefined,
    };
}

/**
 * The agent's name for the line under a pinned card's title: the work system's title when the panel knows it, else
 * its id in words (`claude-code` → «Claude Code», `bb` as it is), without a random tail.
 */
export function agentNameOf(agent: string, titles: ReadonlyMap<string, string>): string {
    const known = titles.get(agent);
    if (known) return known;
    // A system added by hand has a random tail (`agent-9d9a74338f5c`): the words are before it.
    return agent
        .replace(/-[0-9a-f]{8,}$/, '')
        .split(/[-_]/)
        .filter(Boolean)
        .map((word) => (word.length > 2 ? word[0].toUpperCase() + word.slice(1) : word))
        .join(' ');
}
