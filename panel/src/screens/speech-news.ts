// The live channel's news of who hears and who speaks (`speech.changed`, docs/plans/phone-live-voice.md, 2.5): the common
// list and the live talk are read again by it, not by the panel's other news.

import { useEffect, useState } from 'preact/hooks';

let turn = 0;
const listeners = new Set<() => void>();

/** From app.tsx. The channel opened anew: something may have changed meanwhile. */
export function noteSpeechNews(name: string): void {
    if (name !== 'speech.changed' && name !== 'hello') return;
    turn++;
    for (const listener of [...listeners]) listener();
}

/** Grows with every change of who hears, who speaks and with what. */
export function useSpeechNews(): number {
    const [seen, setSeen] = useState(turn);
    useEffect(() => {
        const update = (): void => setSeen(turn);
        update();
        listeners.add(update);
        return () => {
            listeners.delete(update);
        };
    }, []);
    return seen;
}
