// Leaving with unsaved changes: a screen with something unsaved (a file in the workshop) asks before the panel leaves
// it, whether the window is closed (× and Esc), another section is picked in the dock, or the user goes elsewhere
// (app.tsx, go). The answer "stay" keeps the window and the edit as they were. The station's window on a helper is the
// station's panel in a frame, with its own questions: the helper's page asks it (frameMayLeave), and it asks about its
// own unsaved changes (exposeLeave).

import { useEffect, useRef } from 'preact/hooks';

type Ask = () => Promise<boolean>;

declare global {
    interface Window {
        /** The station's panel in the helper window's frame (via.ts): may we leave; it asks if something is unsaved. */
        duowaveMayLeave?: Ask;
    }
}

const guards = new Set<{ current: Ask }>();

/** While `active`, leaving first calls `ask`: true to leave, false to stay. */
export function useLeaveGuard(active: boolean, ask: Ask): void {
    const ref = useRef(ask);
    ref.current = ask;
    useEffect(() => {
        if (!active) return;
        guards.add(ref);
        return () => {
            guards.delete(ref);
        };
    }, [active]);
}

/** Whether anyone needs to ask: with nothing unsaved, navigation goes at once without waiting for an answer. */
export function leaving(): boolean {
    return guards.size > 0;
}

/** Whether we may leave: everyone with something unsaved agrees (asked one by one). */
export async function mayLeave(): Promise<boolean> {
    for (const guard of [...guards]) if (!(await guard.current())) return false;
    return true;
}

/**
 * The station's panel in a frame hands its question to the helper's page: its ×, dock and Esc ask about what is unsaved
 * here (the station's workshop) before closing the window. Returns a function that takes it back.
 */
export function exposeLeave(): () => void {
    const ask: Ask = () => (leaving() ? mayLeave() : Promise.resolve(true));
    window.duowaveMayLeave = ask;
    return () => {
        if (window.duowaveMayLeave === ask) delete window.duowaveMayLeave;
    };
}

/** Ask the station's panel in the frame whether we may leave. No answer (loading, another origin, error) means yes. */
export async function frameMayLeave(frame: HTMLIFrameElement | null): Promise<boolean> {
    try {
        const ask = frame?.contentWindow?.duowaveMayLeave;
        return typeof ask === 'function' ? await ask() : true;
    } catch {
        return true;
    }
}
