// «Новое» goes out when the person looks (docs/plans/task-threads.md, section 11). What a place was opened with is looked
// at once the window is on the screen and has the focus. What came while the place stood open is looked at by the
// person's next act there: a page left open, on another desktop or beside the chat, marks nothing as seen by itself.

import { useEffect, useRef } from 'preact/hooks';
import type { RefObject } from 'preact';

/** What a person does where they look: a press, a scroll, a key. */
const ACTS = ['pointerdown', 'wheel', 'keydown'] as const;

/** Runs `act` at every act of the person in this place, until told to stop. */
export function onActs(place: EventTarget, act: () => void): () => void {
    for (const name of ACTS) place.addEventListener(name, act, { capture: true, passive: true });
    return () => {
        for (const name of ACTS) place.removeEventListener(name, act, { capture: true });
    };
}

/** A place is at rest when nothing has moved it for this long. */
const AT_REST_MS = 150;

/**
 * What the person has before their eyes in a place that scrolls, as `read` finds it. `rest` is told when the place moves
 * or what stands in it changes. `seen`, at an act: what stood in sight when the place was last at rest and what stands
 * there now, because by the time a scroll is heard it has moved what the person was reading out of sight.
 */
export function useInSight<Key>(read: () => Key[]): { rest: () => void; seen: () => Set<Key> } {
    const at = useRef<{ keys: Key[]; timer?: number }>({ keys: [] });
    const reader = useRef(read);
    reader.current = read;
    useEffect(() => () => window.clearTimeout(at.current.timer), []);
    const place = useRef({
        rest: () => {
            window.clearTimeout(at.current.timer);
            at.current.timer = window.setTimeout(() => (at.current.keys = reader.current()), AT_REST_MS);
        },
        seen: () => new Set([...at.current.keys, ...reader.current()]),
    });
    return place.current;
}

/** Runs `act` once the window is on the screen and has the focus. A way to stop waiting. */
function onceSeen(act: () => void): () => void {
    const leave = () => {
        document.removeEventListener('visibilitychange', look);
        window.removeEventListener('focus', look);
    };
    const look = () => {
        if (document.visibilityState !== 'visible' || !document.hasFocus()) return;
        leave();
        act();
    };
    document.addEventListener('visibilitychange', look);
    window.addEventListener('focus', look);
    look();
    return leave;
}

/**
 * Runs `act` when the person looked, while there is news (`on`); `key`: what is new. Mount it with the place: news there
 * from the first is what the place was opened for. `place`: where an act counts for news that came later; none: the window.
 */
export function useLooked(on: boolean, key: string, act: () => void, place?: RefObject<HTMLElement>): void {
    const openedWith = useRef(on);
    useEffect(() => {
        if (!on) {
            openedWith.current = false;
            return;
        }
        if (openedWith.current)
            return onceSeen(() => {
                openedWith.current = false;
                act();
            });
        const leave = onActs(place?.current ?? window, () => {
            leave();
            act();
        });
        return leave;
    }, [on, key]);
}
