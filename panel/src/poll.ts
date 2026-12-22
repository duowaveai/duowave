// Polling without overlaps (docs/plans/desk-after-station.md, A). Desk widgets read the station every few seconds, and
// before, `setInterval` did not wait for the previous answer, while every change in the panel (panel.version) restarted
// the polling: the way through to the station waited up to 20 s, and requests piled up, taking the few connections a
// browser gives one address. Here:
// - a new request does not start while the previous one is running;
// - leaving the desk or changing what is read (`deps`) aborts the running request;
// - a panel change reloads at most once per `settle` ms and does not restart the polling timer.

import { useEffect, useRef } from 'preact/hooks';

/** Reload on a panel change no more often than this. */
export const SETTLE_MS = 3000;

/** A read: `signal` aborts it; an answer after the abort is not needed, so check `signal.aborted`. */
export type Read = (signal: AbortSignal) => Promise<unknown>;

interface Runner {
    /** Read now; while a read is running, `queue` asks for one more after it, without it the call is skipped. */
    run: (queue: boolean) => void;
    /** Read, but not sooner than `settle` ms after the last start. */
    soon: () => void;
    stop: () => void;
}

function runner(read: Read, settle: number): Runner {
    const abort = new AbortController();
    let busy = false;
    let again = false;
    let startedAt = 0;
    let timer = 0;
    const run = (queue: boolean): void => {
        if (abort.signal.aborted) return;
        if (busy) {
            again ||= queue;
            return;
        }
        busy = true;
        again = false;
        startedAt = Date.now();
        void read(abort.signal)
            .catch(() => undefined)
            .finally(() => {
                busy = false;
                if (again) run(true);
            });
    };
    return {
        run,
        soon: () => {
            if (timer || abort.signal.aborted) return;
            const wait = startedAt + settle - Date.now();
            if (wait <= 0) return run(true);
            timer = window.setTimeout(() => {
                timer = 0;
                run(true);
            }, wait);
        },
        stop: () => {
            abort.abort();
            window.clearTimeout(timer);
        },
    };
}

export interface Poll {
    read: Read;
    /** When off, do not read at all. */
    on?: boolean;
    /** What is read (station, device): when it changes, the running read is aborted and a new one starts at once. */
    deps?: unknown[];
    /** Every this many ms; 0 means only on changes. */
    every?: number;
    /** The change counter (panel.version): when it grows, reload, at most once per `settle`. */
    version?: number;
    settle?: number;
}

/** Read at once, every `every` ms and on changes, without overlaps. Returns "read now" (for after your own action). */
export function usePoll({ read, on = true, deps = [], every = 0, version = 0, settle = SETTLE_MS }: Poll): () => void {
    const latest = useRef(read);
    latest.current = read;
    const control = useRef<Runner | null>(null);
    useEffect(() => {
        if (!on) return;
        const poll = runner((signal) => latest.current(signal), settle);
        control.current = poll;
        poll.run(true);
        return () => {
            poll.stop();
            if (control.current === poll) control.current = null;
        };
    }, [on, ...deps]);
    useEffect(() => {
        if (!on || !every) return;
        const id = window.setInterval(() => control.current?.run(false), every);
        return () => window.clearInterval(id);
    }, [on, every, ...deps]);
    const seen = useRef(version);
    useEffect(() => {
        if (seen.current === version) return;
        seen.current = version;
        control.current?.soon();
    }, [version]);
    return () => control.current?.run(true);
}
