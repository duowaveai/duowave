// A mark (docs/plans/file-marks.md, section 1): a place in a thing and what to do there. Its shape, its order and its
// number are the same here, in the hub (`duowave_files::files::mark`) and on a phone. No DOM and no words of the
// panel: panel-check runs this as it is.

/** A second of a film or a sound, or a stretch of it, and a spot of the frame in shares of it from 0 to 1. */
export interface TimePlace {
    at: number;
    to?: number;
    x?: number;
    y?: number;
    w?: number;
    h?: number;
}
/** A point or a part of a picture; `page` from 1 when it has pages. */
export interface SpotPlace {
    x: number;
    y: number;
    w?: number;
    h?: number;
    page?: number;
}
/** Words of a text, up to 40 characters before them, the paragraph's number from 0. */
export interface WordsPlace {
    quote: string;
    before?: string;
    block?: number;
}
/** Cells, as `B4` and `C5`. */
export interface CellsPlace {
    from: string;
    to?: string;
    sheet?: string;
}
/** A part of a page: what it says and its path there. */
export interface PartPlace {
    text: string;
    path: string;
}
export type MarkPlace = TimePlace | SpotPlace | WordsPlace | CellsPlace | PartPlace;

export type MarkState = 'wait' | 'done' | 'asks' | 'left' | 'said';

/** A mark that was sent, as the hub keeps it. */
export interface MarkView {
    n: number;
    result: string;
    version: number;
    title: string;
    /** How the thing opens: `film`, `picture`, `page`, `table`… */
    look: string;
    place?: MarkPlace;
    /** The place in words, by the hub. */
    where?: string;
    words: string;
    small?: boolean;
    /** The number of the mark whose question it answers. */
    answer?: number;
    state: MarkState;
    /** What was said of it: the answer, a question, why not. */
    said?: string;
    options?: string[];
    /** The version made by it, and where the place is there. */
    now?: { version: number; place?: MarkPlace };
}

/** A mark of an opened result, with the message it came in. */
export interface MarkOfResult extends MarkView {
    line: number;
}

/** A mark in the list, not sent yet. */
export interface Draft {
    key: string;
    result: string;
    version: number;
    title: string;
    look: string;
    place?: MarkPlace;
    words: string;
    answer?: number;
    /** The number the next one had when it was made: a list opened elsewhere counts on from it. */
    next?: number;
    /** When it was made. */
    at: number;
}

/** A mark as the hub takes it (`POST /api/v1/talk`). */
export interface MarkSent {
    result: string;
    version: number;
    place?: MarkPlace;
    words: string;
    answer?: number;
    shot?: string;
}

/** The hub takes no more (`duowave_files::files::mark`). */
export const MARKS_MOST = 50;
export const WORDS_MOST = 1000;
export const WORDS_ALL = 20_000;

export const isTime = (place?: MarkPlace): place is TimePlace => !!place && 'at' in place;
export const isWords = (place?: MarkPlace): place is WordsPlace => !!place && 'quote' in place;
export const isCells = (place?: MarkPlace): place is CellsPlace => !!place && 'from' in place;
export const isPart = (place?: MarkPlace): place is PartPlace => !!place && 'path' in place;
export const isSpot = (place?: MarkPlace): place is SpotPlace => !!place && 'x' in place && !('at' in place);

/** The spot of a place on what is drawn: of a picture, of a page of a PDF, of a film's frame. */
export function spotOf(place?: MarkPlace): SpotPlace | null {
    if (isSpot(place)) return place;
    return isTime(place) && place.x !== undefined && place.y !== undefined ? { x: place.x, y: place.y, w: place.w, h: place.h } : null;
}

// ─── Cells ───────────────────────────────────────────────────

/** `B4` of the second column (from 0) and the row 4. */
export function cellName(column: number, row: number): string {
    let letters = '';
    for (let left = column + 1; left > 0; left = Math.floor((left - 1) / 26)) letters = String.fromCharCode(65 + ((left - 1) % 26)) + letters;
    return `${letters}${row}`;
}

/** The column from 0 and the row of `B4`. */
export function cellAt(name: string): { column: number; row: number } | null {
    const read = /^([A-Z]{1,3})(\d{1,7})$/.exec(name.trim().toUpperCase());
    if (!read) return null;
    const column = [...read[1]].reduce((sum, letter) => sum * 26 + letter.charCodeAt(0) - 64, 0) - 1;
    return { column, row: Number(read[2]) };
}

/** Two corners as the hub names them: the upper left one first. */
export function cellsPlace(one: { column: number; row: number }, two: { column: number; row: number }, sheet?: string): CellsPlace {
    const from = cellName(Math.min(one.column, two.column), Math.min(one.row, two.row));
    const to = cellName(Math.max(one.column, two.column), Math.max(one.row, two.row));
    return { from, ...(to === from ? {} : { to }), ...(sheet ? { sheet } : {}) };
}

// ─── Time ────────────────────────────────────────────────────

/** `0:06`, `1:07`, `1:02:03`. */
export function clock(seconds: number): string {
    const whole = Math.max(0, Math.floor(seconds));
    const two = (value: number) => String(value).padStart(2, '0');
    const [hours, minutes, rest] = [Math.floor(whole / 3600), Math.floor((whole % 3600) / 60), whole % 60];
    return hours > 0 ? `${hours}:${two(minutes)}:${two(rest)}` : `${minutes}:${two(rest)}`;
}

// ─── Order and numbers ───────────────────────────────────────

/** Where a place stands along its thing; places with no order of their own are equal and stay as they were made. */
function along(place: MarkPlace | undefined): [string, number, number] {
    if (isTime(place)) return ['', Math.floor(place.at * 1000), 0];
    if (isWords(place)) return ['', place.block ?? Number.MAX_SAFE_INTEGER, 0];
    if (isSpot(place)) return ['', place.page ?? 0, 0];
    if (isCells(place)) {
        const cell = cellAt(place.from);
        return [place.sheet ?? '', cell?.row ?? 0, cell?.column ?? 0];
    }
    return ['', 0, 0];
}

/** The marks of one message in the order of their numbers: thing by thing, in a thing by the place, about all of it last. */
export function inOrder<T extends { result: string; place?: MarkPlace }>(marks: T[]): T[] {
    const things = [...new Set(marks.map((mark) => mark.result))];
    return marks
        .map((mark, made) => ({ mark, made, thing: things.indexOf(mark.result), whole: mark.place ? 0 : 1, at: along(mark.place) }))
        .sort((one, two) => {
            const sheet = one.at[0] < two.at[0] ? -1 : one.at[0] > two.at[0] ? 1 : 0;
            return one.thing - two.thing || one.whole - two.whole || sheet || one.at[1] - two.at[1] || one.at[2] - two.at[2] || one.made - two.made;
        })
        .map(({ mark }) => mark);
}

/** The gathered ones with the numbers the hub will give them: an answer has its question's, the rest go on from `next`. */
export function numbered(drafts: Draft[], known = 1): Array<{ n: number; draft: Draft }> {
    const next = Math.max(known, ...drafts.map((draft) => draft.next ?? 1));
    const answers = drafts.filter((draft) => draft.answer !== undefined).map((draft) => ({ n: draft.answer!, draft }));
    const rest = inOrder(drafts.filter((draft) => draft.answer === undefined)).map((draft, at) => ({ n: next + at, draft }));
    return [...answers, ...rest];
}

/** Why one more mark, or longer words, would not go; none: there is room. */
export function noRoom(drafts: Draft[], words: string, over?: string): 'many' | 'long' | 'all' | null {
    const others = drafts.filter((draft) => draft.key !== over);
    if (others.length >= MARKS_MOST) return 'many';
    if ([...words].length > WORDS_MOST) return 'long';
    if (others.reduce((sum, draft) => sum + [...draft.words].length, [...words].length) > WORDS_ALL) return 'all';
    return null;
}

// ─── What stands on the thing ────────────────────────────────

/** The one that is looked at: a mark sent, by its line and number, or one in the list. */
export const keyOf = (line: number, n: number): string => `${line}.${n}`;

/** A mark as it stands on a thing. */
export interface Shown {
    key: string;
    n: number;
    place?: MarkPlace;
    /** What the mark says, for a screen reader. */
    words: string;
    /** It waits to be sent. */
    draft?: boolean;
}

/**
 * What of the sent ones stands on the version on the screen: those nobody answered yet and the questions, at the version
 * they were made on, and the one looked at, at either of its two versions. A mark done is not drawn over the thing.
 */
export function standing(sent: MarkOfResult[], version: number, looked: string | null): Shown[] {
    return sent.flatMap((mark) => {
        const key = keyOf(mark.line, mark.n);
        const open = mark.state === 'wait' || mark.state === 'asks';
        const answered = mark.answer !== undefined;
        if (key !== looked && (!open || answered)) return [];
        const later = mark.now?.version === version && mark.version !== version;
        if (!later && mark.version !== version) return [];
        return [{ key, n: mark.n, place: later ? (mark.now!.place ?? mark.place) : mark.place, words: mark.words }];
    });
}

/** The questions nobody answered yet: a later mark with the same number and `answer` is the answer. */
export function openQuestions(sent: MarkOfResult[], drafts: Draft[]): MarkOfResult[] {
    return sent.filter((mark) => mark.state === 'asks' && !drafts.some((draft) => draft.answer === mark.n));
}
