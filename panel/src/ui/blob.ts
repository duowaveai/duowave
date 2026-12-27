// Bytes for an `<img>`: they come with the panel's key, which an address in `src` cannot carry, so they are fetched once
// and kept as an object address. The oldest go once there are many.

import { useEffect, useState } from 'preact/hooks';

const MOST = 160;
const kept = new Map<string, Promise<string>>();

function addressOf(key: string, read: () => Promise<Blob>): Promise<string> {
    const known = kept.get(key);
    if (known) {
        // Asked again: the newest among the kept.
        kept.delete(key);
        kept.set(key, known);
        return known;
    }
    const made = read().then((blob) => URL.createObjectURL(blob));
    kept.set(key, made);
    made.catch(() => kept.delete(key));
    for (const [old, address] of kept) {
        if (kept.size <= MOST) break;
        kept.delete(old);
        // An image drawn already keeps its bytes; the address alone goes.
        void address.then((url) => URL.revokeObjectURL(url)).catch(() => undefined);
    }
    return made;
}

/** An object address of what `read` brings; `failed` once it could not be brought. `key` null: nothing is asked. */
export function useBlob(key: string | null, read: () => Promise<Blob>): { url: string | null; failed: boolean } {
    const [state, setState] = useState<{ url: string | null; failed: boolean }>({ url: null, failed: false });
    useEffect(() => {
        setState({ url: null, failed: false });
        if (!key) return;
        let alive = true;
        addressOf(key, read)
            .then((url) => alive && setState({ url, failed: false }))
            .catch(() => alive && setState({ url: null, failed: true }));
        return () => {
            alive = false;
        };
    }, [key]);
    return state;
}
