// The desk's grid (docs/plans/desk-widgets.md, «Grid and sizes»): square cells, four sizes, a widget in its own cells.
// Holes are allowed and nothing moves by itself: a new widget takes the first free cells of its size from the top left,
// a moved one the cells it is dropped on, only if they are free. Pure functions without imports, so that node runs
// them in desk-cells.test.ts (`node --test`) and in scripts/panel-check.ts.

/** small 2×2, wide 4×2, tall 2×4, large 4×4 cells. */
export type CellSize = 'small' | 'wide' | 'tall' | 'large';

export const SIZES: CellSize[] = ['small', 'wide', 'tall', 'large'];

export interface Spot {
    col: number;
    row: number;
}

/** Where a widget stands: its top left cell and its size. */
export interface Cell extends Spot {
    size: CellSize;
}

export type Cells = Record<string, Cell>;

/** A cell's side and the gap between cells on a computer, in points. */
export const CELL = 76;
export const GAP = 16;

export const isSize = (value: unknown): value is CellSize => typeof value === 'string' && (SIZES as string[]).includes(value);

/** Columns and rows a size takes. */
export function spanOf(size: CellSize): { w: number; h: number } {
    return { w: size === 'wide' || size === 'large' ? 4 : 2, h: size === 'tall' || size === 'large' ? 4 : 2 };
}

/** A size's box in points: small 168×168, wide 352×168, tall 168×352, large 352×352 on a computer. */
export function boxOf(size: CellSize, cell = CELL, gap = GAP): { w: number; h: number } {
    const { w, h } = spanOf(size);
    return { w: w * cell + (w - 1) * gap, h: h * cell + (h - 1) * gap };
}

/** How many columns fit in `width` points; never fewer than `least`. */
export function columnsFor(width: number, least = 4, cell = CELL, gap = GAP): number {
    return Math.max(least, Math.floor((width + gap) / (cell + gap)));
}

function overlap(a: Cell, b: Cell): boolean {
    const one = spanOf(a.size);
    const two = spanOf(b.size);
    return a.col < b.col + two.w && b.col < a.col + one.w && a.row < b.row + two.h && b.row < a.row + one.h;
}

/** Whether `cell` stands inside `cols` columns over no other widget; `skip` — the one being moved or resized. */
export function fits(cells: Cells, cell: Cell, cols: number, skip?: string): boolean {
    const { w } = spanOf(cell.size);
    if (cell.col < 0 || cell.row < 0 || cell.col + w > cols) return false;
    for (const [key, other] of Object.entries(cells)) if (key !== skip && overlap(cell, other)) return false;
    return true;
}

/** The first row under every widget. */
export function bottomOf(cells: Cells): number {
    let bottom = 0;
    for (const cell of Object.values(cells)) bottom = Math.max(bottom, cell.row + spanOf(cell.size).h);
    return bottom;
}

/** The first column right of every widget: the window needs this many to show the cells as they are. */
export function rightOf(cells: Cells): number {
    let right = 0;
    for (const cell of Object.values(cells)) right = Math.max(right, cell.col + spanOf(cell.size).w);
    return right;
}

/** The first free spot of a size, row by row from the top left. A size wider than the columns starts at the left. */
export function firstFree(cells: Cells, size: CellSize, cols: number, skip?: string): Spot {
    const width = Math.max(cols, spanOf(size).w);
    const last = bottomOf(cells);
    for (let row = 0; row <= last; row += 1)
        for (let col = 0; col + spanOf(size).w <= width; col += 1) if (fits(cells, { col, row, size }, width, skip)) return { col, row };
    return { col: 0, row: last };
}

/**
 * The free spot of a size nearest to `want` (between their top left cells), the upper one and then the left one when
 * two are as near: where a dropped widget goes when its cells are taken, and where a changed size moves when it does not
 * fit (only when asked).
 */
export function nearestFree(cells: Cells, size: CellSize, cols: number, want: Spot, skip?: string): Spot {
    const { w } = spanOf(size);
    const width = Math.max(cols, w);
    const last = Math.max(bottomOf(cells), want.row) + 1;
    let best: Spot | null = null;
    let distance = Infinity;
    for (let row = 0; row <= last; row += 1)
        for (let col = 0; col + w <= width; col += 1) {
            const away = (col - want.col) ** 2 + (row - want.row) ** 2;
            if (away < distance && fits(cells, { col, row, size }, width, skip)) {
                best = { col, row };
                distance = away;
            }
        }
    return best ?? firstFree(cells, size, cols, skip);
}

/** The widgets in reading order: rows top to bottom, then left to right. */
export function cellOrder(cells: Cells): string[] {
    return Object.keys(cells).sort((a, b) => cells[a].row - cells[b].row || cells[a].col - cells[b].col || (a < b ? -1 : a > b ? 1 : 0));
}

/** Widgets one after another at the first free cells of their sizes, in this order, around what `taken` holds already. */
export function pack(order: Array<{ key: string; size: CellSize }>, cols: number, taken: Cells = {}): Cells {
    const cells: Cells = { ...taken };
    for (const { key, size } of order) {
        if (cells[key]) continue;
        cells[key] = { ...firstFree(cells, size, cols), size };
    }
    return cells;
}

/**
 * Widgets that stand over one another (two windows wrote the desk at once, an older layout) apart: in reading order, a
 * widget over an earlier one, or out of the columns, goes to the nearest free cells. The others stay. Returns the same
 * object when nothing overlaps.
 */
export function untangle(cells: Cells, cols: number): Cells {
    const kept: Cells = {};
    let moved = false;
    for (const key of cellOrder(cells)) {
        const cell = cells[key];
        if (fits(kept, cell, Math.max(cols, spanOf(cell.size).w))) kept[key] = cell;
        else {
            kept[key] = { ...nearestFree(kept, cell.size, cols, cell), size: cell.size };
            moved = true;
        }
    }
    return moved ? kept : cells;
}

/** Of the sizes a widget takes, the one nearest to a box of `w`×`h` points (an old desk's widget as it was drawn). */
export function nearestSize(w: number, h: number, allowed: CellSize[], cell = CELL, gap = GAP): CellSize {
    const list = allowed.length > 0 ? allowed : SIZES;
    let best = list[0];
    let distance = Infinity;
    for (const size of list) {
        const box = boxOf(size, cell, gap);
        const away = Math.abs(box.w - w) + Math.abs(box.h - h);
        if (away < distance) {
            best = size;
            distance = away;
        }
    }
    return best;
}

/** A widget of an old desk for `convert`: where it stood on the free canvas, if it was placed, and its sizes. */
export interface OldWidget {
    key: string;
    /** Its place on the canvas, in points from the scene; none — it took the place the canvas gave it, as it comes. */
    place?: { x: number; y: number; w?: number; h?: number };
    /** The sizes it takes. */
    sizes: CellSize[];
    /** Its size when nothing says otherwise. */
    size: CellSize;
    /** Stands first at the top left (the hub). */
    first?: boolean;
}

/** The width of a column of the old canvas, when a place kept none (screens/desk-places.ts). */
const OLD_WIDTH = 300;

/**
 * An old desk (the free canvas, `places`) as cells, once (docs/plans/desk-widgets.md, «Desks and apps that already
 * exist»): the hub first at the top left, then the placed widgets in the reading order of their places, then the rest in
 * their order, each at the first free cells. A size is the nearest of its sizes to how it was drawn: the width it was
 * given (a column, if none) and the height it took (its own size's, if not known).
 */
export function convert(widgets: OldWidget[], cols: number, kept: Cells = {}): Cells {
    const first = widgets.filter((widget) => widget.first);
    const placed = widgets
        .filter((widget) => !widget.first && widget.place)
        .sort((a, b) => a.place!.y - b.place!.y || a.place!.x - b.place!.x);
    const rest = widgets.filter((widget) => !widget.first && !widget.place);
    const sized = (widget: OldWidget): CellSize => {
        if (!widget.place) return widget.size;
        const own = boxOf(widget.size);
        return nearestSize(widget.place.w ?? OLD_WIDTH, widget.place.h ?? own.h, widget.sizes.length > 0 ? widget.sizes : [widget.size]);
    };
    return without(
        pack(
            [...first, ...placed, ...rest].map((widget) => ({ key: widget.key, size: sized(widget) })),
            cols,
            kept,
        ),
        kept,
    );
}

/** The cells less those of `other`'s keys: what was only kept free for something else (`kept` of `convert`). */
export function without(cells: Cells, other: Cells): Cells {
    const out: Cells = {};
    for (const [key, cell] of Object.entries(cells)) if (!other[key]) out[key] = cell;
    return out;
}

/**
 * Cells kept free over a box at the top right of the grid (what floats over the desk, the Turbo card): small ones
 * covering it, under keys no widget has. New widgets and «Расставить заново» go around them; the widgets that stand
 * there already stay.
 */
export function keptFree(width: number, height: number, cols: number): Cells {
    const step = CELL + GAP;
    const across = Math.min(cols, Math.ceil((width + GAP) / step));
    const down = Math.ceil((height + GAP) / step);
    const out: Cells = {};
    const from = Math.max(0, cols - across);
    for (let row = 0; row < down; row += 2)
        for (let col = from; col < cols; col += 2) out[`#free:${col}:${row}`] = { col: Math.max(0, Math.min(col, cols - 2)), row, size: 'small' };
    return out;
}

/**
 * The cells as a window narrower than the layout shows them: in reading order, each at the next free cells after the one
 * before it (no widget goes back into a hole above), so the order reads as on the wide desk.
 */
export function flowed(cells: Cells, cols: number): Cells {
    const width = Math.max(cols, 4);
    const out: Cells = {};
    let from = 0;
    for (const key of cellOrder(cells)) {
        const size = cells[key].size;
        const { w } = spanOf(size);
        for (let at = from; ; at += 1) {
            const col = at % width;
            const row = Math.floor(at / width);
            if (col + w <= width && fits(out, { col, row, size }, width)) {
                out[key] = { col, row, size };
                from = at;
                break;
            }
        }
    }
    return out;
}

// ─── The phone (docs/plans/desk-widgets.md, «On the phone») ───

/** The phone's columns: four, each cell's side from the screen's width. */
export const PHONE_COLS = 4;
/** The gap between cells on a phone, in points. */
export const PHONE_GAP = 12;

/**
 * A widget's size on the phone: its own there once the person picked one, else one smaller than on the computer (wide
 * is small, large is wide, small and tall stay) when it takes that.
 */
export function phoneSize(size: CellSize, sizes: CellSize[], own?: CellSize): CellSize {
    if (own && sizes.includes(own)) return own;
    const smaller: CellSize = size === 'wide' ? 'small' : size === 'large' ? 'wide' : size;
    return sizes.includes(smaller) ? smaller : size;
}

/**
 * The phone's order of the widgets on the desk (`keys`): its own once the person reordered there (`own`), else the
 * computer's reading order. A widget in neither, new on the desk, goes first: after the hub (`first`) when the hub leads.
 */
export function phoneOrder(keys: string[], cells: Cells, own?: string[], first?: string): string[] {
    const on = new Set(keys);
    const known = [...new Set(own ?? cellOrder(cells))].filter((key) => on.has(key));
    const listed = new Set(known);
    const fresh = keys.filter((key) => !listed.has(key));
    const lead = first !== undefined && (known[0] === first || fresh.includes(first)) ? [first] : [];
    return [...lead, ...fresh.filter((key) => !lead.includes(key)), ...known.filter((key) => !lead.includes(key))];
}

/** The order with `key` moved to stand at `to`, counted in the order without it. */
export function movedTo(order: string[], key: string, to: number): string[] {
    const rest = order.filter((entry) => entry !== key);
    const at = Math.max(0, Math.min(rest.length, to));
    return [...rest.slice(0, at), key, ...rest.slice(at)];
}

/**
 * Where a widget dragged onto another lands in the order: in that one's place, the ones between shifting by one (like
 * the phone's home screen). Onto itself or nothing: where it was.
 */
export function dropAt(order: string[], key: string, onto: string | null): number {
    const from = order.indexOf(key);
    const to = onto === null ? -1 : order.indexOf(onto);
    if (from < 0 || to < 0 || onto === key) return Math.max(0, from);
    return to;
}

/** A widget on the desk for `settle`: its own size and the sizes it takes; `want` where a new one asks to stand. */
export interface GridItem {
    key: string;
    size: CellSize;
    sizes: CellSize[];
    /** Where a new one asks to stand: where its dashed tile stood (a widget just made). */
    want?: Spot;
}

/** No bound on the columns: kept cells right of a narrow window stay where they are. */
const ANY = Number.MAX_SAFE_INTEGER;

/**
 * The cells of the widgets on a desk now (docs/plans/desk-widgets.md, «On the computer»). A widget with cells keeps
 * them. One that no longer takes its size gets the nearest size it takes, in place if that fits. One written over an
 * earlier one in reading order (two windows wrote the desk at once) goes to the nearest free cells. A new one takes the
 * cells it asks for, else the nearest free ones to them, else the first free cells of its size. `moved`: what to write.
 */
export function settle(items: GridItem[], kept: Cells, cols: number, free: Cells = {}): { cells: Cells; moved: Cells } {
    const cells: Cells = {};
    const moved: Cells = {};
    const byKey = new Map(items.map((item) => [item.key, item]));
    const placed: Cells = {};
    for (const item of items) if (kept[item.key]) placed[item.key] = kept[item.key];
    for (const key of cellOrder(placed)) {
        const item = byKey.get(key)!;
        const was = placed[key];
        const size = item.sizes.includes(was.size) ? was.size : nearestSize(boxOf(was.size).w, boxOf(was.size).h, item.sizes);
        let cell: Cell = { col: was.col, row: was.row, size };
        if (!fits(cells, cell, ANY)) cell = { ...nearestFree(cells, size, Math.max(cols, rightOf(cells)), was), size };
        cells[key] = cell;
        if (cell.col !== was.col || cell.row !== was.row || cell.size !== was.size) moved[key] = cell;
    }
    for (const item of items) {
        if (cells[item.key]) continue;
        const want = item.want;
        // A new one goes around the cells kept free (`keptFree`); the ones that stand there already stay.
        const around = { ...free, ...cells };
        const spot = want ? (fits(around, { ...want, size: item.size }, cols) ? want : nearestFree(around, item.size, cols, want)) : firstFree(around, item.size, cols);
        cells[item.key] = { col: spot.col, row: spot.row, size: item.size };
        moved[item.key] = cells[item.key];
    }
    return { cells, moved };
}

/**
 * The cells kept free (`keptFree`) that a widget may not go onto: all of them but those it stands on already, so a
 * widget that stood there before the card came stays, shrinks or moves out, and no widget goes in.
 */
export function closed(free: Cells, at?: Cell): Cells {
    if (!at) return free;
    return Object.fromEntries(Object.entries(free).filter(([, spot]) => !overlap(spot, at)));
}

/**
 * A size for a widget where it stands: the size, if it fits in place; null if the cells next to it are taken or kept
 * free («Не помещается: рядом занято.»).
 */
export function resized(cells: Cells, key: string, size: CellSize, cols: number, free: Cells = {}): Cell | null {
    const at = cells[key];
    if (!at) return null;
    const cell: Cell = { col: at.col, row: at.row, size };
    // Never past the window's right edge: the desk would turn into the narrow order.
    return fits({ ...cells, ...closed(free, at) }, cell, cols, key) ? cell : null;
}
