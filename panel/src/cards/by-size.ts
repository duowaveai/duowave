// What a card shows in each of the desk's four sizes (docs/plans/desk-widgets.md, stage 3; the agent's hints are
// `BY_SIZE` in crates/duowave-apps/src/bus/cards.rs): small the head and the first part, wide the head and the first
// two parts side by side, tall the head, the first part and a list under it, large all of them. The head is the big
// number, its change and the caption. Pure, with no imports: node --test runs it (by-size.test.ts).

export type CardSize = 'small' | 'wide' | 'tall' | 'large';

/** A card's parts in the order they are drawn, after the head. */
export const PARTS = [
    'line',
    'bars',
    'series',
    'tiles',
    'picture',
    'model3d',
    'clocks',
    'rings',
    'shares',
    'donut',
    'rows',
    'feed',
    'items',
    'table',
    'file',
    'progress',
    'choice',
    'toggle',
    'input',
    'buttons',
] as const;

export type PartName = (typeof PARTS)[number];

/** The parts that are lists: a tall card keeps one under its first part. */
export const LISTS: readonly PartName[] = ['rows', 'feed', 'items', 'table'];

/** How many rows a list shows in each size; what does not fit fades out at the frame's bottom. */
export const ROWS: Record<CardSize, number> = { small: 2, wide: 3, tall: 7, large: 8 };

/** What a size shows: the head, the parts in the first column, the parts beside them (wide only), a list's rows. */
export interface Shown {
    head: boolean;
    first: PartName[];
    beside: PartName[];
    rows: number;
}

/** What a card with these parts (`present`, in any order) and maybe a head shows in `size`. */
export function shownAt(present: readonly string[], head: boolean, size: CardSize): Shown {
    const parts = PARTS.filter((part) => present.includes(part));
    const rows = ROWS[size];
    if (size === 'large') return { head, first: parts, beside: [], rows };
    const [one, two] = parts;
    if (size === 'small') return { head, first: one ? [one] : [], beside: [], rows };
    if (size === 'wide') return { head, first: one ? [one] : [], beside: two ? [two] : [], rows };
    // Tall: the first part and a list under it; with no list after it, the next part.
    const list = parts.find((part) => part !== one && LISTS.includes(part));
    const under = list ?? two;
    return { head, first: [one, under].filter((part): part is PartName => !!part), beside: [], rows };
}
