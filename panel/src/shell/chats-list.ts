// The ☰ list (docs/plans/simpler-hub.md, decision 2): «Найти», «Общий чат» and the projects. It slides in from the left
// over the page; from 900 points the pin keeps it at the chat's side, remembered for the person (shell/memory.ts).

import { useEffect, useState } from 'preact/hooks';

import { remember, useRecalled } from './memory';

const PINNED = 'chats-pinned';
/** From this width the list may stand at the chat's side. */
export const PIN_WIDTH = '(min-width: 900px)';

let open = false;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

export function openChatsList(): void {
    open = true;
    tell();
}

export function closeChatsList(): void {
    if (!open) return;
    open = false;
    tell();
}

export function setChatsPinned(pinned: boolean): void {
    remember(PINNED, pinned || undefined);
    if (pinned) closeChatsList();
}

/** Whether the list slides in now, and whether the person pinned it. */
export function useChatsList(): { open: boolean; pinned: boolean } {
    const [, tick] = useState(0);
    useEffect(() => {
        const listener = () => tick((n) => n + 1);
        listeners.add(listener);
        return () => void listeners.delete(listener);
    }, []);
    return { open, pinned: useRecalled<boolean>(PINNED) === true };
}

const WIDTH = 'chats-width';
/** The list's width: the person drags its edge between these, and it is remembered (owner 18.12). */
export const SIDE_MIN = 220;
export const SIDE_MAX = 420;
const SIDE_FIRST = 272;

const fit = (width: number): number => Math.round(Math.min(SIDE_MAX, Math.max(SIDE_MIN, width)));

/** The list's width as remembered. */
export function useSideWidth(): number {
    const kept = useRecalled<number>(WIDTH);
    return typeof kept === 'number' ? fit(kept) : SIDE_FIRST;
}

/**
 * A drag on the list's edge: the width follows the pointer at once through `--k-side-w` on the page, and is remembered
 * when the pointer lets go.
 */
export function dragSideWidth(start: PointerEvent, from: number): void {
    const grip = start.currentTarget as HTMLElement | null;
    grip?.setPointerCapture?.(start.pointerId);
    const root = document.documentElement;
    let width = from;
    const move = (event: PointerEvent) => {
        width = fit(from + event.clientX - start.clientX);
        root.style.setProperty('--k-side-w', `${width}px`);
    };
    const up = () => {
        window.removeEventListener('pointermove', move);
        window.removeEventListener('pointerup', up);
        window.removeEventListener('pointercancel', up);
        root.classList.remove('k-side-dragging');
        remember(WIDTH, width);
    };
    root.classList.add('k-side-dragging');
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', up);
    start.preventDefault();
}

/** A key on the edge moves the width by 16 points: the edge works without a pointer too. */
export function stepSideWidth(from: number, by: number): void {
    remember(WIDTH, fit(from + by));
}
