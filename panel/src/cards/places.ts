// The table of places (docs/architecture/cards.md, «The places»; docs/plans/landing-chat-tasks.md, stage 1): for every
// part of the card language and every place a card stands in, how the part is shown there. A part is drawn, or its
// words stand in its place. Inside an answer a part that does not fit sends the whole card under the answer. A part is
// never left out silently: panel-check fails on a part with no line for some place, and on a line for a part the kit
// does not have.
//
// The module is pure (no DOM, no words of the panel): panel-check runs it as it is, and `fitsInline` is checked there.

import type { CardData } from './parts';

/**
 * Every part of a card, as the gateway names them in `PARTS` (crates/duowave-apps/src/bus/cards.rs). panel-check reads
 * the gateway's list and fails when the two differ.
 */
export const PARTS: string[] = [
    'big',
    'delta',
    'cap',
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
    'input',
    'buttons',
    'choice',
    'toggle',
    'empty',
    'say',
    'look',
];

/**
 * The places of a card:
 * - `desk`: a widget on the desk, the only place its `look` is drawn;
 * - `inline`: inside an answer's bubble, at the inline size;
 * - `under`: under an answer, at the answer's width, in the theme's colours;
 * - `work`: an agent's card at its work, under the answer at its width (a small one goes inside as `inline`);
 * - `peek`: a question's peek, at the inline size, `items` too;
 * - `narrow`: a narrow window or a phone. The chat's places at the row's width, as `under` draws them. The desk on a
 *   phone draws as the desk;
 * - `voice`: a station, the voice and the search: words only.
 */
export type Place = 'desk' | 'inline' | 'under' | 'work' | 'peek' | 'narrow' | 'voice';

export const PLACES: Place[] = ['desk', 'inline', 'under', 'work', 'peek', 'narrow', 'voice'];

/**
 * How a part is shown in a place:
 * - `drawn`: the kit draws it there;
 * - `words`: its words stand instead (the card's `say` for the voice, words made from the part elsewhere);
 * - `under`: inside an answer only. The part does not fit there, and the whole card stands under the answer;
 * - `none`: nothing is shown. Only for the two parts that are not content: `look`, the desk's paint, and `say`, the
 *   voice's own words.
 */
export type Shown = 'drawn' | 'words' | 'under' | 'none';

type Line = Record<Place, Shown>;

/** A part drawn everywhere, the inside of an answer and the peek included: the parts of the inline sets. */
const SMALL: Line = { desk: 'drawn', inline: 'drawn', under: 'drawn', work: 'drawn', peek: 'drawn', narrow: 'drawn', voice: 'words' };
/** A part drawn at the answer's width: it sends a card under the answer, and its words stand in a peek. */
const WIDE: Line = { desk: 'drawn', inline: 'under', under: 'drawn', work: 'drawn', peek: 'words', narrow: 'drawn', voice: 'words' };

/** The table. One line a part, one value a place: the drawing of `40`–`55` (reports/landing-chat-tasks-screens). */
export const PLACE_TABLE: Record<string, Line> = {
    // A number
    big: SMALL,
    delta: SMALL,
    cap: SMALL,
    tiles: SMALL,
    // Over time: a small line at the right of the number inside an answer, the course at the width elsewhere
    line: SMALL,
    bars: WIDE,
    series: WIDE,
    // Shares
    shares: WIDE,
    donut: WIDE,
    // Time
    clocks: SMALL,
    rings: SMALL,
    // Lists: things are drawn in a peek too, at most two of them
    rows: SMALL,
    items: { ...WIDE, peek: 'drawn' },
    feed: WIDE,
    // A table to compare: at the width; a peek and the voice say the picked row, else the first ones
    table: WIDE,
    // Things: a 3D model turns only on the desk and in a window. In the chat its poster and its words stand instead
    picture: WIDE,
    file: WIDE,
    model3d: { desk: 'drawn', inline: 'under', under: 'words', work: 'words', peek: 'words', narrow: 'words', voice: 'words' },
    // Acts
    progress: SMALL,
    input: WIDE,
    buttons: WIDE,
    choice: WIDE,
    toggle: WIDE,
    // What a card says when it has nothing to show: drawn wherever the card is drawn
    empty: SMALL,
    // For the ear: the voice's own words, never drawn
    say: { desk: 'none', inline: 'none', under: 'none', work: 'none', peek: 'none', narrow: 'none', voice: 'words' },
    // For the desk: the widget's paint. In the chat a card always follows the theme
    look: { desk: 'drawn', inline: 'none', under: 'none', work: 'none', peek: 'none', narrow: 'none', voice: 'none' },
};

/**
 * The parts by family, in the order of cards.md («The parts»): the kit's page shows them so. panel-check fails when a
 * part has no family, or two.
 */
export const PART_FAMILIES: Record<string, string[]> = {
    number: ['big', 'cap', 'delta', 'tiles'],
    time: ['line', 'bars', 'series'],
    shares: ['shares', 'donut'],
    clock: ['clocks', 'rings'],
    lists: ['rows', 'items', 'feed', 'table'],
    things: ['picture', 'model3d', 'file'],
    acts: ['progress', 'choice', 'buttons', 'toggle', 'input'],
    more: ['empty', 'say', 'look'],
};

/** How a part is shown in a place; null for a name that is not a part. */
export function placeOf(part: string, place: Place): Shown | null {
    return Object.hasOwn(PLACE_TABLE, part) ? PLACE_TABLE[part][place] : null;
}

/** The parts a card holds: the names of `PARTS` with a value. Other keys (the version `v`) are not parts. */
export function partsOf(card: CardData): string[] {
    if (!card || typeof card !== 'object' || Array.isArray(card)) return [];
    const fields = card as Record<string, unknown>;
    return PARTS.filter((part) => fields[part] !== undefined && fields[part] !== null);
}

// ─── Inside an answer (cards.md, «Inside an answer») ─────────────────────────────────────────────────────────────────

/** The sets of parts that go inside an answer. A card goes inside when every part it holds is in one of them. */
export const INLINE_SETS: string[][] = [['big', 'delta', 'line'], ['big', 'cap', 'tiles'], ['rings'], ['clocks'], ['rows'], ['progress']];

/** How many of a list go inside an answer: more, and the card stands under it. */
export const INLINE_MOST: Record<string, number> = { tiles: 3, rings: 3, clocks: 2, rows: 3 };

/** How many things a peek shows before «и ещё N». */
export const PEEK_ITEMS = 2;

/** A card over this many bytes of JSON is not inline. */
export const INLINE_BYTES = 2048;

/** Parts that never decide where a card goes: the voice's words, the desk's paint, the words for nothing to show. */
const ASIDE = ['say', 'look', 'empty'];

/** The size of a card's JSON in bytes (UTF-8): a Cyrillic letter is two. */
export function cardBytes(card: CardData): number {
    return new TextEncoder().encode(JSON.stringify(card)).length;
}

/**
 * Whether a card goes inside the answer's bubble: every part it holds (but `say`, `look` and `empty`) is in one inline
 * set, no list is longer than inside an answer holds, and its JSON is at most 2 KB. Else the whole card stands under the
 * answer. A card with nothing of an inline set is not inline either.
 */
export function fitsInline(card: CardData): boolean {
    const parts = partsOf(card).filter((part) => !ASIDE.includes(part));
    if (parts.length === 0) return false;
    if (!INLINE_SETS.some((set) => parts.every((part) => set.includes(part)))) return false;
    const fields = card as Record<string, unknown>;
    for (const [part, most] of Object.entries(INLINE_MOST)) {
        const list = fields[part];
        if (Array.isArray(list) && list.length > most) return false;
    }
    return cardBytes(card) <= INLINE_BYTES;
}
