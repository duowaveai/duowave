// Going to a line of the chat from outside it (docs/plans/landing-chat-tasks.md, §9): the top bar's chip leads to the
// row of the work that goes, or to the sheet that waits. The chat scrolls to the line once it is drawn and forgets the
// wish; a wish older than a few seconds is dropped, so a later visit does not jump.

import { useEffect, useState } from 'preact/hooks';

/** What to show: a work's row (`work`) or a work's waiting sheet (`sheet`). */
export interface Sought {
    work: string;
    sheet?: boolean;
    at: number;
}

const FRESH_MS = 8_000;

let sought: Sought | null = null;
const listeners = new Set<() => void>();

export function seekInChat(work: string, sheet?: boolean): void {
    sought = { work, sheet, at: Date.now() };
    for (const listener of [...listeners]) listener();
}

/** The wish, while it is fresh. */
export function useSought(): Sought | null {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((tick) => tick + 1);
        listeners.add(listener);
        return () => {
            listeners.delete(listener);
        };
    }, []);
    return sought && Date.now() - sought.at < FRESH_MS ? sought : null;
}

/** The line was shown: the wish is done. */
export function foundInChat(): void {
    sought = null;
}
