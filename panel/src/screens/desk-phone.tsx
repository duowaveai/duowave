// The desk on a phone and in a narrow window (docs/plans/desk-widgets.md, «On the phone», stage 6): four columns, each
// cell's side from the screen, the widgets in the phone's own order and sizes, packed from the top left so that two
// small ones stand in a row. The order is the computer's reading order until the person reorders here, and a new widget
// goes first; each widget is one size smaller than on the computer until a size is picked here. Nothing here writes the
// computer's cells: a move writes `phone.order`, a size `phone.sizes`. The edit mode comes by «Изменить» or a long
// press: a widget dragged onto another takes its place, the ones between shift by one, as on a phone's home screen;
// «⋯» and the arrow keys move it a step. On the desk alone (`#/apps/desk?only=desk`, the phone apps) only the grid
// shows: the app around it has its own «+», and «Готово» shows while the edit mode is on.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { IconPlus } from '../icons';
import { tr } from '../i18n';
import { KCheck, KEdit } from '../kit/icons';
import { type DeskActions, type DeskLayout, type DeskWidget, type WidgetSize, landingSize } from '../shell/widgets';
import type { WidgetMenu } from '../ui/widget';
import { useVoiceAction } from '../voice/phrases';
import { type Cells, PHONE_COLS, PHONE_GAP, bottomOf, dropAt, movedTo, pack, phoneOrder, phoneSize, spanOf } from './desk-cells';
import { type CellExtra, HUB } from './desk-grid';

/** The dashed tile of a widget being made: where a new widget goes, as wide as the grid so that its words read. */
const DRAFT = '\u0000draft';
/** A finger resting this long on a widget turns the edit mode on. */
const HOLD_MS = 500;
/** In the edit mode a finger resting this long lifts the widget; one that moves sooner scrolls the desk. */
const LIFT_MS = 180;
/** A finger that moves this far is a scroll, not a press. */
const SLOP = 8;
/** A mouse drag starts after the pointer went this far. */
const DRAG_FROM = 4;
/** A widget dragged this near the top or bottom of the visible desk scrolls it. */
const EDGE = 56;
const SCROLL_STEP = 10;

interface Props {
    widgets: DeskWidget[];
    layout: DeskLayout;
    actions: DeskActions;
    /** The top line at its left: the switch of desks. */
    head?: ComponentChildren;
    /** Under the top line, the whole width: the hub's lines, what was just remembered, the shortcuts. */
    lines?: ComponentChildren;
    banner: ComponentChildren;
    /** The widget being made (its dashed tile), where a new widget goes. */
    draft?: ComponentChildren;
    /** «+»: none on the desk alone, whose app has its own. */
    onAdd?: () => void;
    /** Before «+» in the top line: «На рабочем столе» (float/list.tsx). */
    tools?: ComponentChildren;
    hint?: string;
    /** The desk alone: no «+» or «Изменить»; the edit mode comes by a long press. */
    only?: boolean;
    render: (widget: DeskWidget, menu: WidgetMenu, extra: CellExtra) => ComponentChildren;
}

/** A widget being dragged: how far it went and the widget it would take the place of. */
interface Drag {
    key: string;
    dx: number;
    dy: number;
    onto: string | null;
}

/** The nearest ancestor that scrolls up and down: the page around the desk. */
function scrollerOf(node: HTMLElement): HTMLElement | null {
    for (let at = node.parentElement; at; at = at.parentElement) {
        const { overflowY } = getComputedStyle(at);
        if ((overflowY === 'auto' || overflowY === 'scroll') && at.scrollHeight > at.clientHeight) return at;
    }
    return document.scrollingElement instanceof HTMLElement ? document.scrollingElement : null;
}

export function PhoneGrid({ widgets, layout, actions, head, lines, banner, draft, onAdd, tools: before, hint, only, render }: Props) {
    const cells = layout.cells ?? {};
    /** Widgets that hide while empty and have said they have something: they stand in the grid now. */
    const [ready, setReady] = useState<ReadonlySet<string>>(() => new Set());
    const onEmptyOf = (key: string) => (empty: boolean) => {
        if (!empty) setReady((old) => (old.has(key) ? old : new Set([...old, key])));
    };
    const inGrid = widgets.filter((widget) => !widget.hideWhileEmpty || !!cells[widget.key] || ready.has(widget.key));
    const byKey = new Map(inGrid.map((widget) => [widget.key, widget]));
    // The order of all the desk's widgets, the waiting ones too: a move keeps their turn.
    const all = phoneOrder(
        widgets.map((widget) => widget.key),
        cells,
        layout.phone?.order,
        HUB,
    );
    const order = all.filter((key) => byKey.has(key));
    const sizeOf = (widget: DeskWidget): WidgetSize => {
        // Not on the computer's grid yet: the size «Примерка» marked, else its own.
        const marked = cells[widget.key] ? undefined : landingSize(widget.key);
        const there = cells[widget.key]?.size ?? (marked && widget.sizes.includes(marked) ? marked : widget.size);
        return phoneSize(there, widget.sizes, layout.phone?.sizes?.[widget.key]);
    };
    const lead = order[0] === HUB ? 1 : 0;
    const place = (key: string) => ({ key, size: sizeOf(byKey.get(key) as DeskWidget) });
    const shown: Cells = pack(
        [...order.slice(0, lead).map(place), ...(draft ? [{ key: DRAFT, size: 'wide' as WidgetSize }] : []), ...order.slice(lead).map(place)],
        PHONE_COLS,
    );
    const now = useRef({ shown, order, all });
    now.current = { shown, order, all };

    /** The edit mode: never saved, the desk always opens plain. */
    const [editing, setEditing] = useState(false);
    const [drag, setDrag] = useState<Drag | null>(null);
    useVoiceAction(onAdd ? tr.drafts.voice.newWidget : [], () => onAdd?.());
    useEffect(() => {
        if (!editing) return;
        const done = (event: KeyboardEvent) => {
            if (event.key === 'Escape') setEditing(false);
        };
        window.addEventListener('keydown', done);
        return () => window.removeEventListener('keydown', done);
    }, [editing]);

    /** `key` in the place of `onto` (none: where it is), the ones between shifting by one. */
    const moveOnto = (key: string, onto: string | null) => {
        const { all: list } = now.current;
        const next = movedTo(list, key, dropAt(list, key, onto));
        if (next.join('\n') !== list.join('\n')) actions.phoneOrder(next, key);
    };

    const grid = useRef<HTMLDivElement>(null);
    /** The next click opens nothing: it ends a long press or a drag. */
    const swallow = useRef(false);
    /** The widget under a point of the screen; below them all, the last one: a widget dropped there goes last. */
    const ontoAt = (x: number, y: number): string | null => {
        const node = grid.current;
        if (!node) return null;
        const box = node.getBoundingClientRect();
        const step = (box.width + PHONE_GAP) / PHONE_COLS;
        const col = Math.floor((x - box.left) / step);
        const row = Math.floor((y - box.top) / step);
        const { shown: placed, order: list } = now.current;
        if (col < 0 || col >= PHONE_COLS || row < 0) return null;
        if (row >= bottomOf(placed)) return list[list.length - 1] ?? null;
        for (const [key, cell] of Object.entries(placed)) {
            const span = spanOf(cell.size);
            if (key !== DRAFT && col >= cell.col && col < cell.col + span.w && row >= cell.row && row < cell.row + span.h) return key;
        }
        return null;
    };

    /** The edit mode: the widget follows the pointer and takes the place of the one it is dropped on. */
    const grip = (key: string) => (event: PointerEvent) => {
        if (!editing || event.button !== 0 || !grid.current) return;
        const touch = event.pointerType === 'touch';
        // A mouse selects no text on its way; a finger may still scroll until it rested.
        if (!touch) event.preventDefault();
        const start = { x: event.clientX, y: event.clientY };
        const scroller = scrollerOf(grid.current);
        const top = scroller?.scrollTop ?? 0;
        let last = start;
        let lifted = !touch;
        let moving = false;
        let onto: string | null = null;
        let frame = 0;
        const timer = touch ? window.setTimeout(() => (lifted = true), LIFT_MS) : 0;
        const show = () => {
            onto = ontoAt(last.x, last.y);
            setDrag({ key, dx: last.x - start.x, dy: last.y - start.y + ((scroller?.scrollTop ?? 0) - top), onto });
        };
        // Near the top or the bottom of the visible desk, the desk scrolls under the widget.
        const roll = () => {
            frame = 0;
            if (!moving || !scroller) return;
            const box = scroller === document.scrollingElement ? { top: 0, bottom: window.innerHeight } : scroller.getBoundingClientRect();
            const by = last.y < box.top + EDGE ? -SCROLL_STEP : last.y > box.bottom - EDGE ? SCROLL_STEP : 0;
            if (!by) return;
            const before = scroller.scrollTop;
            scroller.scrollTop += by;
            if (scroller.scrollTop !== before) show();
            frame = requestAnimationFrame(roll);
        };
        const stopScroll = (next: TouchEvent) => {
            if (lifted) next.preventDefault();
        };
        const onMove = (next: PointerEvent) => {
            last = { x: next.clientX, y: next.clientY };
            const far = Math.hypot(last.x - start.x, last.y - start.y);
            if (!lifted) {
                if (far > SLOP) end(false);
                return;
            }
            if (!moving && far < DRAG_FROM) return;
            moving = true;
            show();
            if (!frame) frame = requestAnimationFrame(roll);
        };
        const end = (drop: boolean) => {
            window.clearTimeout(timer);
            if (frame) cancelAnimationFrame(frame);
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', onUp);
            window.removeEventListener('pointercancel', onCancel);
            window.removeEventListener('touchmove', stopScroll);
            setDrag(null);
            // The click that ends a drag opens nothing and leaves the edit mode on.
            if (moving) swallow.current = true;
            if (drop && moving && onto !== key) moveOnto(key, onto);
        };
        const onUp = () => end(true);
        const onCancel = () => end(false);
        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onUp);
        window.addEventListener('pointercancel', onCancel);
        window.addEventListener('touchmove', stopScroll, { passive: false });
    };

    // A long press on a widget turns the edit mode on, as on a phone's home screen. The tap that ends it opens nothing.
    const press = useRef<{ timer: number; x: number; y: number } | null>(null);
    const touched = useRef(false);
    const unpress = () => {
        if (press.current) window.clearTimeout(press.current.timer);
        press.current = null;
    };
    useEffect(() => unpress, []);
    const onDown = (event: PointerEvent) => {
        touched.current = event.pointerType !== 'mouse';
        swallow.current = false;
        unpress();
        if (editing || !touched.current || !(event.target as Element).closest('.desk-cell[data-widget]')) return;
        const timer = window.setTimeout(() => {
            press.current = null;
            swallow.current = true;
            setEditing(true);
        }, HOLD_MS);
        press.current = { timer, x: event.clientX, y: event.clientY };
    };
    const onMovePress = (event: PointerEvent) => {
        if (press.current && Math.hypot(event.clientX - press.current.x, event.clientY - press.current.y) > SLOP) unpress();
    };

    const menuOf = (widget: DeskWidget): WidgetMenu => {
        const at = shown[widget.key];
        const index = order.indexOf(widget.key);
        return {
            hide: () => actions.hide(widget.key),
            // «⋯» → size: here only, the computer's stays. Any size fits: the phone's widgets stand one after another.
            sizes:
                at && widget.sizes.length > 1
                    ? {
                          now: at.size,
                          list: widget.sizes,
                          pick: (size) => {
                              if (size !== at.size) actions.phoneSize(widget.key, size);
                          },
                      }
                    : undefined,
            earlier: index > 0 ? () => moveOnto(widget.key, order[index - 1]) : undefined,
            later: index >= 0 && index < order.length - 1 ? () => moveOnto(widget.key, order[index + 1]) : undefined,
        };
    };

    /** The arrow keys in the edit mode: the focused widget a step earlier or later. */
    const step = (key: string, event: KeyboardEvent) => {
        const by = ({ ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 } as Record<string, number>)[event.key];
        const index = order.indexOf(key);
        const other = by ? order[index + by] : undefined;
        if (!other) return;
        event.preventDefault();
        moveOnto(key, other);
    };

    const target = drag?.onto && drag.onto !== drag.key ? shown[drag.onto] : null;
    const tools = (
        <div class="desk-grid-tools">
            {!only && before}
            {onAdd && !only && (
                <button type="button" class="desk-grid-btn" aria-label={tr.drafts.newWidget} title={tr.drafts.newWidget} onClick={onAdd}>
                    <IconPlus size={14} />
                    {tr.desk.addWidget}
                </button>
            )}
            {(!only || editing) && (
                <button type="button" class="desk-grid-btn desk-edit" aria-pressed={editing} onClick={() => setEditing(!editing)}>
                    {editing ? <KCheck size={14} /> : <KEdit size={14} />}
                    {editing ? tr.desk.editDone : tr.desk.editGrid}
                </button>
            )}
        </div>
    );
    return (
        <div class={`desk-phone${editing ? ' is-editing' : ''}${only ? ' is-only' : ''}`}>
            {(head || !only || editing) && (
                <div class="desk-grid-top">
                    <div class="desk-grid-head">{head}</div>
                    {tools}
                </div>
            )}
            {lines}
            {banner && <div class="desk-grid-banner">{banner}</div>}
            <div
                class="desk-phone-area"
                onClick={(event) => {
                    // A tap beside the widgets ends the edit mode.
                    if (editing && !(event.target as Element).closest('.desk-cell')) setEditing(false);
                }}
            >
                <div
                    ref={grid}
                    class={`desk-grid${editing ? ' is-editing' : ''}`}
                    role="list"
                    aria-label={tr.desk.gridLabel}
                    onPointerDown={(event) => onDown(event as PointerEvent)}
                    onPointerMove={(event) => onMovePress(event as PointerEvent)}
                    onPointerUp={unpress}
                    onPointerCancel={unpress}
                    onClickCapture={(event) => {
                        if (!swallow.current) return;
                        swallow.current = false;
                        event.preventDefault();
                        event.stopPropagation();
                    }}
                    onContextMenu={(event) => {
                        // A long press is the edit mode here, not the system's menu.
                        if (touched.current) event.preventDefault();
                    }}
                >
                    {widgets.map((widget) => {
                        const cell = shown[widget.key];
                        const moving = drag?.key === widget.key;
                        const extra: CellExtra = {
                            handle: editing ? grip(widget.key) : undefined,
                            placed: !!cell,
                            onEmpty: widget.hideWhileEmpty ? onEmptyOf(widget.key) : undefined,
                            size: cell?.size,
                        };
                        // Hidden while empty and not yet in the grid: drawn out of sight, it reads its data and says when it has some.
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
                    {draft && shown[DRAFT] && (
                        <div
                            key="draft"
                            class="desk-cell is-draft"
                            style={{
                                gridColumn: `${shown[DRAFT].col + 1} / span ${spanOf(shown[DRAFT].size).w}`,
                                gridRow: `${shown[DRAFT].row + 1} / span ${spanOf(shown[DRAFT].size).h}`,
                            }}
                        >
                            {draft}
                        </div>
                    )}
                    {drag && target && (
                        <i
                            key="target"
                            class="desk-grid-target"
                            aria-hidden="true"
                            style={{
                                gridColumn: `${target.col + 1} / span ${spanOf(target.size).w}`,
                                gridRow: `${target.row + 1} / span ${spanOf(target.size).h}`,
                            }}
                        />
                    )}
                </div>
                {hint && <p class="desk-empty-hint">{hint}</p>}
            </div>
        </div>
    );
}
