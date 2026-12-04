// A file's look, one for every place a file shows (docs/plans/chat-attach.md, 3.1): the chips over the chat's line,
// the sent message in the chat and the cards' part `file` (cards/file-part.tsx). A picture shows itself; a document
// shows a sheet with its kind on it (PDF, DOCX, XLSX, CSV, TXT); any other file a plain sheet.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import type { FileKindView } from '../api';
import { tr } from '../i18n';
import { formatNumber } from '../i18n/format';

/** Size in words: «18 ГБ», «340 КБ». */
export function sizeWords(bytes: number): string {
    const units = tr.folders.sizeUnits;
    let value = bytes;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
        value /= 1024;
        unit += 1;
    }
    return `${value >= 10 || unit === 0 ? Math.round(value) : formatNumber(value, { maximumFractionDigits: 1 })} ${units[unit]}`;
}

/** «отчёт.pdf» → «PDF»: the word on a document's sheet; none for a name without a short extension. */
export function extensionOf(name: string): string | null {
    const found = /\.([^./]{1,5})$/.exec(name);
    return found ? found[1].toUpperCase() : null;
}

/** Where a picture comes from: a ready address (a local file's object URL) or a call that brings its blob. */
export type PictureSource = string | (() => Promise<Blob>);

/**
 * The picture's address while the thumbnail stands; null until it is loaded or when it cannot be. A call is made once
 * per `key`: a new arrow function on each render does not fetch again.
 */
function usePicture(source: PictureSource | undefined, key: string): string | null {
    const [url, setUrl] = useState<string | null>(typeof source === 'string' ? source : null);
    const latest = useRef(source);
    latest.current = source;
    const shape = typeof source === 'string' ? source : source ? key : '';
    useEffect(() => {
        const source = latest.current;
        if (!source) return setUrl(null);
        if (typeof source === 'string') return setUrl(source);
        let alive = true;
        let made: string | null = null;
        source()
            .then((blob) => {
                if (!alive) return;
                made = URL.createObjectURL(blob);
                setUrl(made);
            })
            .catch(() => alive && setUrl(null));
        return () => {
            alive = false;
            if (made) URL.revokeObjectURL(made);
        };
    }, [shape]);
    return url;
}

/** The small square: the picture, or a sheet with the file's kind on it. */
function Face({ name, size, kind, picture }: { name: string; size?: number; kind: FileKindView; picture?: PictureSource }) {
    const url = usePicture(kind === 'picture' ? picture : undefined, `${name}:${size ?? ''}`);
    const [broken, setBroken] = useState(false);
    if (url && !broken) return <img class="k-file-pic" src={url} alt="" onError={() => setBroken(true)} />;
    const word = kind === 'document' ? extensionOf(name) : null;
    return (
        <span class={`k-file-pic is-sheet${kind === 'picture' ? ' is-picture' : ''}`} aria-hidden="true">
            {word && <b>{word}</b>}
        </span>
    );
}

/**
 * One file: the thumbnail, the name and the size (or how far its upload has gone). `onOpen` makes it a button (a sent
 * file opens in «Папки»); `children` stand at its end (the chip's cross). A size not known yet (a card's file that
 * gave none) leaves the note alone.
 */
export function FileThumb({
    name,
    size,
    kind,
    picture,
    part,
    note,
    onOpen,
    children,
}: {
    name: string;
    size?: number;
    kind: FileKindView;
    picture?: PictureSource;
    /** The upload's share, 0..1, while it runs. */
    part?: number;
    /** A word under the name instead of the size: «Картинку модель пока не видит», an error. */
    note?: string;
    onOpen?: () => void;
    children?: ComponentChildren;
}) {
    const going = part !== undefined;
    const said = [size !== undefined ? sizeWords(size) : null, note].filter(Boolean).join(' · ');
    const body = (
        <>
            <Face name={name} size={size} kind={kind} picture={picture} />
            <span class="k-file-main">
                <span class="k-file-name" title={name}>
                    {name}
                </span>
                <span class="k-file-size">{going ? tr.chat.fileGoing(Math.round(part * 100)) : said}</span>
            </span>
            {going && <span class="k-file-progress" style={{ width: `${Math.round(part * 100)}%` }} aria-hidden="true" />}
        </>
    );
    if (onOpen)
        return (
            <button type="button" class="k-file is-open" aria-label={tr.chat.openFile(name)} onClick={onOpen}>
                {body}
            </button>
        );
    return (
        <span class="k-file">
            {body}
            {children}
        </span>
    );
}
