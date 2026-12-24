// The edge of a column that the person drags: the list of chats at the left, an open task beside its chat. The width goes
// to the page as a style property at once and is remembered for the person (shell/memory.ts). Until they drag it the
// styles say how wide the column is, and they never let it take more than there is room for.

import { useLayoutEffect, useRef, useState } from 'preact/hooks';

import { remember, useRecalled } from './memory';

export interface Edge {
    /** Its name in the person's memory. */
    key: string;
    /** The style property that carries the width. */
    style: string;
    min: number;
    max: number;
    /** Where the column stands: it grows away from that side of the window. */
    side: 'left' | 'right';
}

/** An arrow moves the edge by this: it works without a pointer too. */
const STEP = 16;

const fit = (edge: Edge, width: number): number => Math.round(Math.min(edge.max, Math.max(edge.min, width)));

const show = (edge: Edge, width: number): void => document.documentElement.style.setProperty(edge.style, `${width}px`);

/** The column an edge stands on: what it is placed by. */
const columnOf = (grip: HTMLElement): number => Math.round((grip.offsetParent ?? grip).getBoundingClientRect().width);

export function ColumnEdge({ edge, label }: { edge: Edge; label: string }) {
    const grip = useRef<HTMLDivElement>(null);
    const kept = useRecalled<number>(edge.key);
    const width = typeof kept === 'number' ? fit(edge, kept) : null;
    const [now, setNow] = useState(width ?? edge.min);
    useLayoutEffect(() => {
        if (width !== null) show(edge, width);
        if (grip.current) setNow(columnOf(grip.current));
    }, [width]);
    /** Remembered as it came to stand: a narrow window gives it less than was asked. */
    const settle = () => {
        const stands = grip.current && columnOf(grip.current);
        if (!stands) return;
        show(edge, stands);
        remember(edge.key, stands);
    };
    const towards = edge.side === 'left' ? 1 : -1;
    const drag = (start: PointerEvent) => {
        const held = grip.current;
        if (!held) return;
        start.preventDefault();
        held.setPointerCapture(start.pointerId);
        const from = columnOf(held);
        const move = (event: PointerEvent) => show(edge, fit(edge, from + towards * (event.clientX - start.clientX)));
        const up = () => {
            held.removeEventListener('pointermove', move);
            held.removeEventListener('pointerup', up);
            held.removeEventListener('pointercancel', up);
            document.documentElement.classList.remove('k-edge-dragging');
            settle();
        };
        document.documentElement.classList.add('k-edge-dragging');
        held.addEventListener('pointermove', move);
        held.addEventListener('pointerup', up);
        held.addEventListener('pointercancel', up);
    };
    const step = (event: KeyboardEvent) => {
        const by = event.key === 'ArrowRight' ? STEP : event.key === 'ArrowLeft' ? -STEP : 0;
        if (!by || !grip.current) return;
        event.preventDefault();
        show(edge, fit(edge, columnOf(grip.current) + towards * by));
        settle();
    };
    return (
        <div
            ref={grip}
            class={`k-edge is-${edge.side}`}
            role="separator"
            aria-orientation="vertical"
            aria-label={label}
            aria-valuemin={edge.min}
            aria-valuemax={edge.max}
            aria-valuenow={now}
            tabIndex={0}
            onPointerDown={drag}
            onKeyDown={step}
        />
    );
}
