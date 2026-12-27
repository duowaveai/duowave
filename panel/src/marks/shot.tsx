// The small picture of a mark: the one made on this screen while it waits to be sent, the hub's own after.

import { useEffect, useState } from 'preact/hooks';

import { fetchMarkSmall } from '../api';
import { useBlob } from '../ui/blob';
import { shotOf } from './drafts';

function Picture({ url }: { url: string | null }) {
    return (
        <span class="k-mk-shot" aria-hidden="true">
            {url && <img src={url} alt="" draggable={false} />}
        </span>
    );
}

/** Of a gathered one, by its key. Nothing while there is none. */
export function DraftShot({ of }: { of: string }) {
    const shot = shotOf(of);
    const [url, setUrl] = useState<string | null>(null);
    useEffect(() => {
        if (!shot) return setUrl(null);
        const made = URL.createObjectURL(shot);
        setUrl(made);
        return () => URL.revokeObjectURL(made);
    }, [shot]);
    return shot ? <Picture url={url} /> : null;
}

/** Of a sent one, by its message and number. */
export function SentShot({ line, n }: { line: number; n: number }) {
    const { url, failed } = useBlob(`m/${line}/${n}`, () => fetchMarkSmall(line, n));
    return failed ? null : <Picture url={url} />;
}
