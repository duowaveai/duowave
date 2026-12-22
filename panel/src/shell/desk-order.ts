// The order of «Расставить заново» (docs/plans/widgets-apps.md, stage 2): numbers first, then charts, then lists, the
// rest last, and within each kind the person's own order, as the desk reads top to bottom and left to right. A widget's
// kind is cheap: a builtin says it (`SlotContribution.kind`), an app's card is known by the parts it last drew (the
// registry below, filled by cards/card.tsx), anything else is «other». No DOM here: scripts/panel-check.ts runs it.

export type WidgetKind = 'number' | 'chart' | 'list' | 'other';

const RANK: Record<WidgetKind, number> = { number: 0, chart: 1, list: 2, other: 3 };

/**
 * The kind of a card by its parts: a number when it has `big` (the first of the kit's parts), else a chart when it has
 * `series`, `line` or `bars`, else a list when it has `rows`, `items` or `feed`, else other.
 */
export function kindOfParts(keys: readonly string[]): WidgetKind {
    const has = (...parts: string[]) => parts.some((part) => keys.includes(part));
    if (has('big')) return 'number';
    if (has('series', 'line', 'bars')) return 'chart';
    if (has('rows', 'items', 'feed')) return 'list';
    return 'other';
}

/** Where the parts are kept in the browser, and how many cards at most. */
const KEPT = 'desk-card-parts';
const KEPT_MOST = 80;

/** The browser's storage; none under node (scripts/panel-check.ts). */
const store = (): Storage | null => (typeof window === 'undefined' ? null : window.localStorage);

function kept(): Array<[string, string[]]> {
    try {
        const raw = store()?.getItem(KEPT) ?? null;
        const read = raw ? (JSON.parse(raw) as unknown) : null;
        if (!read || typeof read !== 'object') return [];
        return Object.entries(read as Record<string, unknown>).filter((entry): entry is [string, string[]] => Array.isArray(entry[1]) && entry[1].every((part) => typeof part === 'string'));
    } catch {
        return [];
    }
}

/**
 * The parts each app card on the desk last drew, by its widget key (`package.<app>.card.<id>`). Kept in the browser
 * too, so the next open draws a card's skeleton by its parts while it loads (docs/plans/desk-widgets.md, «Loading,
 * empty, error»).
 */
const parts = new Map<string, string[]>(kept());

/** A card was read: its parts, for the kind and the skeleton. */
export function noteCardParts(key: string, keys: string[]): void {
    const had = parts.get(key);
    parts.delete(key);
    parts.set(key, keys);
    if (had && had.join() === keys.join()) return;
    while (parts.size > KEPT_MOST) parts.delete(parts.keys().next().value as string);
    try {
        store()?.setItem(KEPT, JSON.stringify(Object.fromEntries(parts)));
    } catch {
        // A full or closed storage: the skeleton is by size until the card is read.
    }
}

/** The parts a card last drew; null when it was not read in this panel or this browser. */
export function cardParts(key: string): string[] | null {
    return parts.get(key) ?? null;
}

/** The kind of a widget: the builtin's own, else its card's parts, else other (windows and unread cards). */
export function kindOf(widget: { key: string; kind?: WidgetKind }): WidgetKind {
    if (widget.kind) return widget.kind;
    const drawn = cardParts(widget.key);
    return drawn ? kindOfParts(drawn) : 'other';
}

/**
 * Keys by kind: numbers, charts, lists, others; within a kind in the given order (stable). A full-width widget counts by
 * its kind like any other (the plan's literal rule). Moving full widgets first would be one more rank here.
 */
export function orderByKind(keys: readonly string[], kind: (key: string) => WidgetKind): string[] {
    return keys
        .map((key, at) => ({ key, at, rank: RANK[kind(key)] }))
        .sort((a, b) => a.rank - b.rank || a.at - b.at)
        .map((entry) => entry.key);
}

/**
 * The person's own order on the free desk: top to bottom, and left to right among those whose tops lie within
 * `tolerance` points of the row's first.
 */
export function readingOrder(spots: ReadonlyArray<{ key: string; x: number; y: number }>, tolerance = 24): string[] {
    const byTop = [...spots].sort((a, b) => a.y - b.y || a.x - b.x);
    const rows: Array<typeof byTop> = [];
    for (const spot of byTop) {
        const row = rows[rows.length - 1];
        if (row && spot.y - row[0].y <= tolerance) row.push(spot);
        else rows.push([spot]);
    }
    return rows.flatMap((row) => [...row].sort((a, b) => a.x - b.x || a.y - b.y).map((spot) => spot.key));
}
