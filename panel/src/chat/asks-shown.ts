// Which question this window shows (docs/plans/dangerous-yes.md, «When it counts»): a yes by voice to the most dangerous
// counts only while the question is seen whole on this computer. The hub forgets it in five seconds, so a screen says it
// again while it is true: a closed page leaves nothing on.

import { type RefObject } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { ApiError, api } from '../api';

/** Said again this often: twice within the hub's five seconds. */
const AGAIN_MS = 2_000;
/** So much of a sheet in sight is the whole of it (its edges are its padding), or so much of the window taken by it. */
const SEEN = 0.95;
/** This window among the others of the computer. */
const WINDOW = `window-${Math.random().toString(36).slice(2, 10)}`;
/** The hub does not take it from this page (it is not on the hub's own computer): asked once, not again. */
let refused = false;

/** Says that `screen` shows the question `q`, whole or not, until it is told otherwise. Null: it shows none. */
export function useAsksShown(screen: string, q: string | null, whole: boolean): void {
    useEffect(() => {
        if (!q) return;
        const say = (shown: string | null) => {
            if (refused) return;
            api.asksShown(screen, shown, whole).catch((error: unknown) => {
                if (error instanceof ApiError && error.status === 403) refused = true;
            });
        };
        const again = () => {
            if (document.visibilityState === 'visible') say(q);
        };
        // Hidden: it is not seen from this very moment.
        const turned = () => say(document.visibilityState === 'visible' ? q : null);
        again();
        const timer = window.setInterval(again, AGAIN_MS);
        document.addEventListener('visibilitychange', turned);
        return () => {
            window.clearInterval(timer);
            document.removeEventListener('visibilitychange', turned);
            say(null);
        };
    }, [screen, q, whole]);
}

/** The same for a sheet of the page: seen while it stands whole in the window's sight. */
export function useSheetShown(sheet: RefObject<HTMLElement>, q: string | null, whole: boolean): void {
    const [seen, setSeen] = useState(false);
    useEffect(() => {
        if (!q || !sheet.current || typeof IntersectionObserver === 'undefined') return;
        const observer = new IntersectionObserver(
            (records) => {
                const last = records[records.length - 1];
                const window = last.rootBounds?.height ?? 0;
                setSeen(last.intersectionRatio >= SEEN || (window > 0 && last.intersectionRect.height >= window * SEEN));
            },
            { threshold: [0, 0.25, 0.5, 0.75, 0.9, SEEN, 1] },
        );
        observer.observe(sheet.current);
        return () => {
            observer.disconnect();
            setSeen(false);
        };
    }, [q]);
    useAsksShown(`${WINDOW}-${q ?? ''}`, seen ? q : null, whole);
}
