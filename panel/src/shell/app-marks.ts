// What an app's row shows beside its name (docs/plans/app-places.md): its own picture from the catalog and how many new
// things wait in it. Both come with the list of the apps' parts and may change while the app stays as it is, so they are
// kept apart from the registry: a new one draws the rows anew, not the app's page.

import { useEffect, useState } from 'preact/hooks';

import { whoIsIn } from './memory';

export interface AppMark {
    /** The address of its picture on the hub. */
    picture?: string;
    /** How many new things wait in it for whoever is signed in. Zero: the app counts, nothing waits; none: it does not count. */
    badge?: number;
}

let marks = new Map<string, AppMark>();
/** Whose they are: a count may be one person's, and is not for the next one who signs in here. */
let whose: string | null = null;
const listeners = new Set<() => void>();

/** The marks as the hub's list of parts says them now for this person, by the package's id. */
export function setMarks(who: string, next: Map<string, AppMark>): void {
    if (who === whose && JSON.stringify([...next]) === JSON.stringify([...marks])) return;
    marks = next;
    whose = who;
    for (const listener of [...listeners]) listener();
}

/** The marks now; draws the component anew when they change. */
export function useMarks(): (id: string) => AppMark {
    const [, tick] = useState(0);
    useEffect(() => {
        const listener = () => tick((n) => n + 1);
        listeners.add(listener);
        return () => void listeners.delete(listener);
    }, []);
    return markOf;
}

export function markOf(id: string): AppMark {
    const mark = marks.get(id) ?? {};
    return whose === whoIsIn() ? mark : { picture: mark.picture };
}
