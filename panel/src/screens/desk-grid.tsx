// The desk on a grid (docs/plans/desk-widgets.md, stage 2): square cells, four sizes, each widget in its own cells,
// holes allowed and nothing moving by itself, like the Mac's desktop. «Изменить» in the desk's top line turns on the edit
// mode: a widget is dragged onto free cells (the target outlined, taken cells red) or moved a cell by the arrow keys,
// and «Расставить заново» lays the desk out again by kind, with «Вернуть как было» for ten seconds. «⋯» changes a
// widget's size where it stands, in and out of the edit mode. «+» stands in the same top line and never moves. A widget
// being made shows at once as a dashed tile in the first free cells, and the made widget lands in them. A window
// narrower than the layout shows the widgets in reading order, without editing. The first open after the update puts
// the old canvas (`places`) on the grid, once. What floats over the desk at the grid's top right (the Turbo card) the
// scene puts there itself (`useDeskFloat`); new widgets and «Расставить заново» keep its cells free.

import type { ComponentChildren } from 'preact';
import { createContext } from 'preact';
import { useContext, useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { IconGrid, IconPlus, IconUndo } from '../icons';
import { tr } from '../i18n';
import { KCheck, KEdit } from '../kit/icons';
import { kindOf, orderByKind } from '../shell/desk-order';
import {
    type DeskActions,
    type DeskBefore,
    type DeskKey,
    type DeskLayout,
    type DeskWidget,
    type WidgetSize,
    isFresh,
    landed,
    landingSize,
} from '../shell/widgets';
import type { WidgetMenu } from '../ui/widget';
import { useVoiceAction } from '../voice/phrases';
import {
    CELL,
    type Cells,
    GAP,
    type GridItem,
    type OldWidget,
    SIZES,
    type Spot,
    cellOrder,
    closed,
    columnsFor,
    convert,
    firstFree,
    fits,
    flowed,
    keptFree,
    pack,
    resized,
    rightOf,
    settle,
    spanOf,
    without,
} from './desk-cells';

/** The hub's widget (screens/hub-widget.tsx): first at the top left when a desk is put on the grid. */
export const HUB = 'core.hub';
/** The dashed tile of a widget being made: wide, the size a made card lands in unless it says another. */
const DRAFT_SIZE: WidgetSize = 'wide';
/** The dashed tile's key among the widgets' cells when a narrow window flows them: no widget's key starts with a space. */
const DRAFT_KEY = ' draft';

/** The flowed cells without the dashed tile's. */
function withoutDraft(cells: Cells): Cells {
    const { [DRAFT_KEY]: _draft, ...rest } = cells;
    return rest;
}
/** The old canvas is put on the grid with at most this many columns: a laptop shows them all. */
const CONVERT_COLS = 12;
/** …and once nothing has changed for this long: the apps' widgets come in their own time. */
const CONVERT_AFTER = 1200;
/** «Вернуть как было» stays this long after «Расставить заново». */
const UNDO_MS = 10_000;
/** A line said over the desk («Здесь занято.») stays this long. */
const SAY_MS = 3000;
/** A drag starts after the pointer went this far. */
const DRAG_FROM = 4;

/**
 * Место над сеткой у её правого края — для того, что висит поверх неё (карточка Турбо): new widgets go around it, the
 * ones that stand there stay. Нет сетки (лента, столбец) — null: сцена рисует своё у себя.
 */
const DeskFloat = createContext<HTMLElement | null>(null);

export function useDeskFloat(): HTMLElement | null {
    return useContext(DeskFloat);
}

/**
 * Where the dashed tile of the widget being made stands on each desk: the made widget lands there (the fitting and a
 * voice landing call `land(id)` with no place). Kept while the panel is open.
 */
const draftSpots = new Map<DeskKey, Spot>();

/** What the desk gives the frame of each widget it draws. */
export interface CellExtra {
    /** The edit mode: the whole widget is the handle (ui/widget.tsx draws it over the widget, under «⋯»). */
    handle?: (event: PointerEvent) => void;
    /** It stands in its cells: it shows even when it has nothing to show (it never hides itself again). */
    placed?: boolean;
    /** A widget that hides while it is empty says when it has something: then it gets its cells. */
    onEmpty?: (empty: boolean) => void;
    /** The size it stands in. */
    size?: WidgetSize;
}

interface Props {
    desk: DeskKey;
    /** The widgets on the desk, in order: a new one takes cells in this order. */
    widgets: DeskWidget[];
    layout: DeskLayout;
    actions: DeskActions;
    /** The desk's top line, at its left: the switch of desks, a project's top lines. */
    head?: ComponentChildren;
    /** Over the grid, under the top line: «Готовлю слух», a stick put in, a desk the gateway did not take. */
    banner: ComponentChildren;
    /** The widget being made (its dashed tile), in its cells. */
    draft?: ComponentChildren;
    /** «+»: the widgets to put on the desk. */
    onAdd: () => void;
    /** Before «+» in the top line: «На рабочем столе» (float/list.tsx). */
    tools?: ComponentChildren;
    /** Under an empty project desk: what to say to fill it. */
    hint?: string;
    render: (widget: DeskWidget, menu: WidgetMenu, extra: CellExtra) => ComponentChildren;
}

/** A widget being dragged: where the pointer took it and the cells it would land in. */
interface Drag {
    key: string;
    dx: number;
    dy: number;
    target: Spot;
    ok: boolean;
}

export function DeskGrid({ desk, widgets, layout, actions, head, banner, draft, onAdd, tools, hint, render }: Props) {
    const area = useRef<HTMLDivElement>(null);
    const [width, setWidth] = useState(0);
    useLayoutEffect(() => {
        const node = area.current;
        if (!node) return;
        const measure = () => setWidth(node.clientWidth);
        measure();
        const sizes = new ResizeObserver(measure);
        sizes.observe(node);
        return () => sizes.disconnect();
    }, []);
    // No width yet (a hidden tab, a window folded away): nothing is given cells by a guess.
    const measured = width >= CELL * 4;
    const cols = columnsFor(width);

    // What floats over the grid's top right (the Turbo card): its size, to keep its cells free.
    const [host, setHost] = useState<HTMLDivElement | null>(null);
    const [over, setOver] = useState<{ w: number; h: number } | null>(null);
    useLayoutEffect(() => {
        if (!host) return;
        const measure = () => {
            const w = host.offsetWidth;
            const h = host.offsetHeight;
            setOver((old) => (w > 0 && h > 0 ? (old?.w === w && old.h === h ? old : { w, h }) : null));
        };
        measure();
        const sizes = new ResizeObserver(measure);
        sizes.observe(host);
        const kids = new MutationObserver(measure);
        kids.observe(host, { childList: true });
        return () => {
            sizes.disconnect();
            kids.disconnect();
        };
    }, [host]);
    const free = over && measured ? keptFree(over.w, over.h, cols) : {};

    /** Widgets that hide while empty and have said they have something: they take cells now. */
    const [ready, setReady] = useState<ReadonlySet<string>>(() => new Set());
    const onEmptyOf = (key: string) => (empty: boolean) => {
        if (!empty) setReady((old) => (old.has(key) ? old : new Set([...old, key])));
    };

    // The old canvas, put on the grid once: its places in their reading order, the hub first. Until it is written, the
    // grid shows it as it will be written.
    const kept = layout.cells ?? {};
    const converting = layout.grid !== 1 && Object.keys(layout.places).length > 0;
    const inGrid = widgets.filter(
        (widget) => !widget.hideWhileEmpty || !!kept[widget.key] || ready.has(widget.key) || (converting && !!layout.places[widget.key]),
    );
    const known = new Set(widgets.map((widget) => widget.key));
    const converted: Cells = converting
        ? convert(
              [
                  ...inGrid.map((widget): OldWidget => ({
                      key: widget.key,
                      place: layout.places[widget.key],
                      sizes: widget.sizes,
                      size: widget.size,
                      first: widget.key === HUB,
                  })),
                  // A widget whose app has not come yet keeps its turn: its cells wait for it.
                  ...Object.keys(layout.places)
                      .filter((key) => !known.has(key) && !layout.hidden.includes(key))
                      .map((key): OldWidget => ({ key, place: layout.places[key], sizes: SIZES, size: 'wide' })),
              ],
              Math.min(cols, CONVERT_COLS),
              free,
          )
        : {};
    const base: Cells = converting ? { ...converted, ...kept } : kept;

    // A widget just made lands where its dashed tile stood.
    const landing = draftSpots.get(desk);
    const items: GridItem[] = inGrid.map((widget) => {
        // Landed from «Примерка» in the size it marked.
        const marked = base[widget.key] ? undefined : landingSize(widget.key);
        return {
            key: widget.key,
            size: marked && widget.sizes.includes(marked) ? marked : widget.size,
            sizes: widget.sizes,
            want: !base[widget.key] && landing && isFresh(layout, widget.key) ? landing : undefined,
        };
    });
    const { cells, moved } = settle(items, base, cols, free);
    // The dashed tile: where it stood while that is free, else the first free cells of its size.
    const around = { ...free, ...cells };
    const draftCell = draft
        ? {
              ...(landing && fits(around, { ...landing, size: DRAFT_SIZE }, cols) ? landing : firstFree(around, DRAFT_SIZE, cols)),
              size: DRAFT_SIZE,
          }
        : null;
    useEffect(() => {
        if (draftCell) draftSpots.set(desk, { col: draftCell.col, row: draftCell.row });
    }, [desk, draftCell?.col, draftCell?.row]);

    // What the grid gave by itself goes into the layout. Each widget at most once while the desk is open: two windows
    // writing at once do not move a widget back and forth without end. A widget taken off the desk is forgotten, so
    // when it is put back (from «Примерка», in the size marked there) its new cells are written again.
    const gave = useRef(new Set<string>());
    const shownKey = inGrid.map((widget) => widget.key).join('\n');
    useEffect(() => {
        const shown = new Set(inGrid.map((widget) => widget.key));
        for (const key of [...gave.current]) if (!shown.has(key)) gave.current.delete(key);
    }, [shownKey]);
    const wanted = converting ? base : moved;
    const wantedKey = JSON.stringify(wanted);
    useEffect(() => {
        if (!measured || document.visibilityState === 'hidden') return;
        if (converting) {
            const id = window.setTimeout(() => actions.cells(wanted, true), CONVERT_AFTER);
            return () => window.clearTimeout(id);
        }
        const next: Cells = {};
        for (const [key, cell] of Object.entries(wanted)) {
            if (gave.current.has(key)) continue;
            gave.current.add(key);
            next[key] = cell;
        }
        if (Object.keys(next).length === 0) return;
        // The landing spot is used up once the made widget stands in it, and so is its marked size.
        if (landing && Object.keys(next).some((key) => isFresh(layout, key))) draftSpots.delete(desk);
        for (const key of Object.keys(next)) landed(key);
        actions.cells(next);
    }, [wantedKey, converting, measured]);

    // A window narrower than the layout: the widgets in reading order, editing off. The dashed tile flows with them from
    // the cells it holds: in its old cells it lay on a widget that had flowed there (21.12), and so the made widget comes
    // where it stood.
    const narrow = measured && rightOf(cells) > cols;
    const flow = narrow ? flowed(draftCell ? { ...cells, [DRAFT_KEY]: draftCell } : cells, cols) : null;
    const shownCells = flow ? withoutDraft(flow) : cells;
    const shownDraft = flow ? (flow[DRAFT_KEY] ?? null) : draftCell;
    const now = useRef({ cells, cols, free });
    now.current = { cells, cols, free };

    /** The edit mode: never saved, the desk always opens plain. */
    const [editing, setEditing] = useState(false);
    useEffect(() => {
        if (narrow) setEditing(false);
    }, [narrow]);
    const [drag, setDrag] = useState<Drag | null>(null);
    const [said, setSaid] = useState<{ text: string; at: number } | null>(null);
    const say = (text: string) => setSaid({ text, at: Date.now() });
    useEffect(() => {
        if (!said) return;
        const id = window.setTimeout(() => setSaid(null), SAY_MS);
        return () => window.clearTimeout(id);
    }, [said?.at]);
    useVoiceAction(tr.drafts.voice.newWidget, onAdd);

    const grip = (key: string) => (event: PointerEvent) => {
        if (!editing || event.button !== 0) return;
        const from = now.current.cells[key];
        if (!from) return;
        event.preventDefault();
        const start = { x: event.clientX, y: event.clientY };
        const step = CELL + GAP;
        const span = spanOf(from.size);
        let last: Drag | null = null;
        const onMove = (next: PointerEvent) => {
            const dx = next.clientX - start.x;
            const dy = next.clientY - start.y;
            if (!last && Math.hypot(dx, dy) < DRAG_FROM) return;
            const { cells: all, cols: across, free: kept } = now.current;
            const target = {
                col: Math.min(Math.max(0, from.col + Math.round(dx / step)), Math.max(0, across - span.w)),
                row: Math.max(0, from.row + Math.round(dy / step)),
            };
            // Not under the Turbo card: its cells are kept free (but for those the widget stood on).
            last = { key, dx, dy, target, ok: fits({ ...all, ...closed(kept, from) }, { ...target, size: from.size }, across, key) };
            setDrag(last);
        };
        const onUp = () => {
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', onUp);
            window.removeEventListener('pointercancel', onUp);
            setDrag(null);
            const done = last;
            if (!done || (done.target.col === from.col && done.target.row === from.row)) return;
            if (done.ok) actions.place(key, { ...done.target, size: from.size });
            else say(tr.desk.cellsTaken);
        };
        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onUp);
        window.addEventListener('pointercancel', onUp);
    };

    /** The arrow keys in the edit mode: the focused widget a cell that way, if those cells are free. */
    const step = (key: string, event: KeyboardEvent) => {
        if (event.key === 'Escape') {
            setEditing(false);
            return;
        }
        const by = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[
            event.key
        ];
        const at = cells[key];
        if (!by || !at) return;
        event.preventDefault();
        const next = { col: at.col + by[0], row: at.row + by[1], size: at.size };
        if (fits({ ...cells, ...closed(free, at) }, next, cols, key)) actions.place(key, next);
        else say(tr.desk.cellsTaken);
    };

    const menuOf = (widget: DeskWidget): WidgetMenu => {
        const at = cells[widget.key];
        return {
            hide: () => actions.hide(widget.key),
            // «⋯» → size: only where it stands, if the cells around it are free. Not while the window shows the order.
            sizes:
                at && !narrow && widget.sizes.length > 1
                    ? {
                          now: at.size,
                          list: widget.sizes,
                          pick: (size) => {
                              if (size === at.size) return;
                              const next = resized(cells, widget.key, size, cols, free);
                              if (next) actions.size(widget.key, next);
                              else say(tr.desk.noRoom);
                          },
                      }
                    : undefined,
        };
    };

    /** «Вернуть как было»: the desk before the first press of «Расставить заново», while the pill is up. */
    const [undo, setUndo] = useState<{ before: DeskBefore; at: number } | null>(null);
    useEffect(() => {
        if (!undo) return;
        const id = window.setTimeout(() => setUndo(null), UNDO_MS);
        return () => window.clearTimeout(id);
    }, [undo?.at]);
    /** «Расставить заново»: the hub first, then numbers, charts, lists, the rest, each kind in the reading order. */
    const rearrange = () => {
        const byKey = new Map(widgets.map((widget) => [widget.key, widget]));
        const read = cellOrder(cells);
        const order = [
            ...read.filter((key) => key === HUB),
            ...orderByKind(
                read.filter((key) => key !== HUB),
                (key) => kindOf(byKey.get(key) ?? { key }),
            ),
        ];
        const before: DeskBefore = { cells: kept, order: layout.order, shown: Object.keys(cells) };
        setUndo((old) => ({ before: old?.before ?? before, at: Date.now() }));
        gave.current.clear();
        actions.reset(
            without(
                pack(
                    order.map((key) => ({ key, size: cells[key].size })),
                    cols,
                    free,
                ),
                free,
            ),
            order,
        );
    };

    const rows = Math.max(
        ...Object.values(shownCells).map((cell) => cell.row + spanOf(cell.size).h),
        shownDraft ? shownDraft.row + spanOf(shownDraft.size).h : 0,
        2,
    );
    const dragged = drag ? cells[drag.key] : null;
    // The edit mode shows the free cells only: a see-through widget (or the Turbo card) would show the ones under it.
    const taken = new Set<number>();
    if (editing)
        for (const cell of [...Object.values(shownCells), ...(shownDraft ? [shownDraft] : []), ...Object.values(free)]) {
            const span = spanOf(cell.size);
            for (let row = cell.row; row < cell.row + span.h; row += 1)
                for (let col = cell.col; col < cell.col + span.w; col += 1) taken.add(row * cols + col);
        }
    return (
        <>
            <div class={`desk-grid-page${editing ? ' is-editing' : ''}`} style={{ '--cols': String(cols) }}>
                <div class="desk-grid-top">
                    <div class="desk-grid-head">{head}</div>
                    <div class="desk-grid-tools">
                        {editing && (
                            <button type="button" class="desk-grid-btn" onClick={rearrange}>
                                <IconGrid size={14} />
                                {tr.desk.rearrange}
                            </button>
                        )}
                        {tools}
                        <button
                            type="button"
                            class="desk-grid-btn"
                            aria-label={tr.drafts.newWidget}
                            title={tr.drafts.newWidget}
                            onClick={onAdd}
                        >
                            <IconPlus size={14} />
                            {tr.desk.addWidget}
                        </button>
                        {!narrow && (
                            <button
                                type="button"
                                class="desk-grid-btn desk-edit"
                                aria-pressed={editing}
                                onClick={() => setEditing(!editing)}
                            >
                                {editing ? <KCheck size={14} /> : <KEdit size={14} />}
                                {editing ? tr.desk.editDone : tr.desk.editGrid}
                            </button>
                        )}
                    </div>
                </div>
                {banner && <div class="desk-grid-banner">{banner}</div>}
                {narrow && <p class="desk-grid-narrow">{tr.desk.narrowOrder}</p>}
                <DeskFloat.Provider value={host}>
                    <div ref={area} class="desk-grid-area">
                        {/* At the grid's right edge, over its first rows. */}
                        <div ref={setHost} class="desk-float" style={{ right: `${Math.max(0, width - (cols * (CELL + GAP) - GAP))}px` }} />
                        <div class={`desk-grid${editing ? ' is-editing' : ''}`} role="list" aria-label={tr.desk.gridLabel}>
                            {editing &&
                                Array.from({ length: cols * (rows + 2) }, (_, at) =>
                                    taken.has(at) ? null : (
                                        <i
                                            key={`cell-${at}`}
                                            class="desk-grid-cell"
                                            aria-hidden="true"
                                            style={{ gridColumn: `${(at % cols) + 1}`, gridRow: `${Math.floor(at / cols) + 1}` }}
                                        />
                                    ),
                                )}
                            {widgets.map((widget) => {
                                const cell = shownCells[widget.key];
                                const moving = drag?.key === widget.key;
                                const extra: CellExtra = {
                                    handle: editing && !narrow ? grip(widget.key) : undefined,
                                    placed: !!cell,
                                    onEmpty: widget.hideWhileEmpty ? onEmptyOf(widget.key) : undefined,
                                    size: cell?.size,
                                };
                                // Hidden while empty and not yet in its cells: drawn out of sight, it reads its data and says when it has some.
                                if (!cell)
                                    return (
                                        <div key={widget.key} class="desk-cell is-waiting" aria-hidden="true">
                                            {render(widget, menuOf(widget), extra)}
                                        </div>
                                    );
                                const span = spanOf(cell.size);
                                return (
                                    <div
                                        key={widget.key}
                                        role="listitem"
                                        data-widget={widget.key}
                                        class={`desk-cell is-${cell.size}${moving ? ' is-moving' : ''}`}
                                        style={{
                                            gridColumn: `${cell.col + 1} / span ${span.w}`,
                                            gridRow: `${cell.row + 1} / span ${span.h}`,
                                            ...(moving && drag ? { transform: `translate(${drag.dx}px, ${drag.dy}px)` } : {}),
                                        }}
                                        tabIndex={editing ? 0 : undefined}
                                        onKeyDown={editing ? (event) => step(widget.key, event as KeyboardEvent) : undefined}
                                    >
                                        {render(widget, menuOf(widget), extra)}
                                    </div>
                                );
                            })}
                            {draft && shownDraft && (
                                <div
                                    key="draft"
                                    class="desk-cell is-draft"
                                    style={{
                                        gridColumn: `${shownDraft.col + 1} / span ${spanOf(shownDraft.size).w}`,
                                        gridRow: `${shownDraft.row + 1} / span ${spanOf(shownDraft.size).h}`,
                                    }}
                                >
                                    {draft}
                                </div>
                            )}
                            {drag && dragged && (
                                <i
                                    key="target"
                                    class={`desk-grid-target${drag.ok ? '' : ' is-bad'}`}
                                    aria-hidden="true"
                                    style={{
                                        gridColumn: `${drag.target.col + 1} / span ${spanOf(dragged.size).w}`,
                                        gridRow: `${drag.target.row + 1} / span ${spanOf(dragged.size).h}`,
                                    }}
                                />
                            )}
                        </div>
                        {hint && <p class="desk-empty-hint">{hint}</p>}
                    </div>
                </DeskFloat.Provider>
            </div>
            {/* Over the page, not in it: it does not scroll away with the widgets. */}
            {(undo || said) && (
                <div class="desk-undo" role="status">
                    {said && <span class="desk-said">{said.text}</span>}
                    {undo && (
                        <button
                            type="button"
                            class="desk-undo-btn"
                            onClick={() => {
                                gave.current.clear();
                                actions.restore(undo.before);
                                setUndo(null);
                            }}
                        >
                            <IconUndo size={14} />
                            {tr.desk.undo}
                        </button>
                    )}
                </div>
            )}
        </>
    );
}
