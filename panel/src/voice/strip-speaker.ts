// «Показывать, что слышит колонка» (owner's hand check 01.12, off by default): the island over the windows shows a
// speaker's question and its answer while the computer's own ear is quiet. A choice of this computer, kept in its
// browser storage: the panel's window sets it, the strip's window hears the change by the `storage` event.

import { useEffect, useState } from 'preact/hooks';

const KEY = 'duowave-strip-speaker';

function read(): boolean {
    try {
        return localStorage.getItem(KEY) === '1';
    } catch {
        return false;
    }
}

export function setStripSpeaker(on: boolean): void {
    try {
        if (on) localStorage.setItem(KEY, '1');
        else localStorage.removeItem(KEY);
    } catch {
        // Storage closed: the island keeps to the computer's own ear.
    }
    window.dispatchEvent(new Event('duowave-strip-speaker'));
}

export function useStripSpeaker(): boolean {
    const [on, setOn] = useState(read);
    useEffect(() => {
        const update = () => setOn(read());
        window.addEventListener('storage', update);
        window.addEventListener('duowave-strip-speaker', update);
        return () => {
            window.removeEventListener('storage', update);
            window.removeEventListener('duowave-strip-speaker', update);
        };
    }, []);
    return on;
}
