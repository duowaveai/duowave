// A result's bytes for an `<img>`: they come with the panel's key, which an address in `src` cannot carry, so they are
// fetched once and kept as an object address. The oldest go once there are many.

import { useEffect, useState } from 'preact/hooks';

import { fetchResultBytes, fetchResultSmall, type ResultView } from '../api';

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
function useBlob(key: string | null, read: () => Promise<Blob>): { url: string | null; failed: boolean } {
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

/** A version of a result, and when it was made: a run writes its own version anew, and that is another picture. */
type Of = Pick<ResultView, 'id' | 'at'> | null;

/** The gateway's small picture of a version, `size` px at its longer side; `of` null: nothing is asked. */
export const useSmallPicture = (of: Of, version: number, size: number) =>
    useBlob(of && `s/${of.id}/${version}/${of.at}/${size}`, () => fetchResultSmall(of!.id, version, size, of!.at));

/** A version's file as it is. */
export const useWholePicture = (of: Of, version: number) => useBlob(of && `b/${of.id}/${version}/${of.at}`, () => fetchResultBytes(of!.id, version));
