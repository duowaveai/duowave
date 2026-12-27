// Cells of a table: a press on one, or a pull across several. The table is drawn by whoever has it, with the letters of
// its columns and the numbers of its rows (`data-cell="B4"`).

import { Fragment, type ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { cellAt, cellName, cellsPlace, isCells, type CellsPlace } from '../model';
import { GHOST, allOf, isNow, type Layer } from './layer';

interface Drawn {
    key: string;
    n: number;
    words: string;
    left: number;
    top: number;
    width: number;
    height: number;
}

const cellOf = (target: Element | null): string | null => target?.closest?.('[data-cell]')?.getAttribute('data-cell') ?? null;

/** `sheet`: the name of the sheet on the screen when the book has several. */
export function MarkedCells({ layer, sheet, children }: { layer: Layer; sheet?: string; children: ComponentChildren }) {
    const box = useRef<HTMLDivElement>(null);
    const from = useRef<string | null>(null);
    const [pull, setPull] = useState<CellsPlace | null>(null);
    const [drawn, setDrawn] = useState<Drawn[]>([]);
    const [wide, setWide] = useState(0);
    const cells = allOf(layer).flatMap((mark) => (isCells(mark.place) && (mark.place.sheet ?? sheet) === sheet ? [{ ...mark, place: mark.place }] : []));
    const shown = pull ? [...cells.filter((mark) => mark.key !== GHOST), { key: GHOST, n: 0, words: '', place: pull }] : cells;
    useEffect(() => {
        const table = box.current?.querySelector('table');
        if (!table) return;
        const watch = new ResizeObserver(() => setWide((count) => count + 1));
        watch.observe(table);
        return () => watch.disconnect();
    }, []);
    useLayoutEffect(() => {
        const node = box.current;
        if (!node) return;
        const seen = node.getBoundingClientRect();
        const rectOf = (name?: string) => {
            const cell = name && cellAt(name);
            return cell ? node.querySelector(`[data-cell="${cellName(cell.column, cell.row)}"]`)?.getBoundingClientRect() : undefined;
        };
        setDrawn(
            shown.flatMap(({ key, n, words, place }) => {
                const first = rectOf(place.from);
                const last = rectOf(place.to) ?? first;
                if (!first || !last) return [];
                return [{ key, n, words, left: first.left - seen.left, top: first.top - seen.top, width: last.right - first.left, height: last.bottom - first.top }];
            }),
        );
    }, [shown.map((mark) => `${mark.key}:${mark.n}:${JSON.stringify(mark.place)}`).join('|'), sheet, wide]);
    const looked = drawn.find((mark) => mark.key !== GHOST && isNow(layer, mark.key));
    useEffect(() => {
        if (looked) box.current?.querySelector('[data-now]')?.scrollIntoView({ block: 'center', inline: 'center', behavior: 'smooth' });
    }, [looked?.key, layer.looked]);
    const placeTo = (event: PointerEvent): CellsPlace | null => {
        const [one, two] = [from.current, cellOf(document.elementFromPoint(event.clientX, event.clientY)) ?? from.current];
        const [first, last] = [one && cellAt(one), two && cellAt(two)];
        return first && last ? cellsPlace(first, last, sheet) : null;
    };
    return (
        <div
            ref={box}
            class={`k-mk-cells${layer.on ? ' is-on' : ''}`}
            onPointerDown={(event) => {
                if (!layer.on || event.button || (event.target as Element).closest('button')) return;
                from.current = cellOf(event.target as Element);
                // A finger that moves scrolls the table: a pull across cells is the mouse's and the pen's.
                if (from.current && event.pointerType !== 'touch') box.current?.setPointerCapture(event.pointerId);
            }}
            onPointerMove={(event) => from.current && event.pointerType !== 'touch' && setPull(placeTo(event))}
            onPointerUp={(event) => {
                if (!from.current) return;
                const place = placeTo(event);
                from.current = null;
                setPull(null);
                if (place) layer.pick(place);
            }}
            onPointerCancel={() => {
                from.current = null;
                setPull(null);
            }}
        >
            {children}
            {drawn.map((mark) => {
                const now = isNow(layer, mark.key);
                const at = { left: `${mark.left}px`, top: `${mark.top}px`, width: `${mark.width}px`, height: `${mark.height}px` };
                return (
                    <Fragment key={mark.key}>
                        <i class={`k-mk-words${now ? ' is-now' : ''}`} style={at} />
                        <div class={`k-mk-area is-cells${now ? ' is-now' : ''}`} data-now={(now && mark.key !== GHOST) || undefined} style={at}>
                            {mark.n > 0 && (
                                <button type="button" aria-label={tr.marks.mark(mark.n, mark.words)} title={mark.words || undefined} onClick={() => layer.press(mark.key)}>
                                    {mark.n}
                                </button>
                            )}
                        </div>
                    </Fragment>
                );
            })}
        </div>
    );
}
