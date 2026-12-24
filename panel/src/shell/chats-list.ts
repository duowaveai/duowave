// The ☰ list (docs/plans/simpler-hub.md, decision 2): «Найти», «Общий чат» and the projects. It slides in from the left
// over the page; from 900 points the pin keeps it at the chat's side, remembered for the person (shell/memory.ts).

import { useEffect, useState } from 'preact/hooks';

import type { Edge } from './edge';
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

/** The list's edge: the person drags its width, and it is remembered (owner 18.12). */
export const LIST_EDGE: Edge = { key: 'chats-width', style: '--k-side-w', min: 220, max: 420, side: 'left' };
