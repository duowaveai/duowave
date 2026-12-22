// Bus changes for the panel (docs/plans/bus.md): the live channel sends `bus.changed` (links, modes, answers),
// `bus.asked` (an app is waiting for a "yes") and `bus.news` (an app told some news). The «Links» screens and the "yes"
// sheet reload their data by their own counter, not on every change in the panel.

import { useEffect, useState } from 'preact/hooks';

let version = 0;
const listeners = new Set<() => void>();

/** A change the live channel reported: if it is about the bus, whoever is on screen reloads. */
export function noteBusChange(name: string): void {
    if (name !== 'hello' && name !== 'bus.changed' && name !== 'bus.asked') return;
    version += 1;
    for (const listener of [...listeners]) listener();
}

/** Report a change yourself, after your own answer or edit, without waiting for the channel. */
export function busChanged(): void {
    noteBusChange('bus.changed');
}

/** The bus change counter: the component re-renders when it grows. */
export function useBusVersion(): number {
    const [seen, setSeen] = useState(version);
    useEffect(() => {
        const update = (): void => setSeen(version);
        listeners.add(update);
        update();
        return () => {
            listeners.delete(update);
        };
    }, []);
    return seen;
}
