// The cards' part `file` (bus/cards.rs; docs/plans/own-agent/result-cards.md, «New card parts»): a file of the home's
// folders, drawn as the chat draws a file (kit/file-thumb.tsx), so a file looks the same both ways. A picture shows
// small; any other file shows its sheet, its name, its size and its kind in a word. «Открыть»: the computer opens it
// with its own program; where it cannot (a phone, the panel far from the computer) a picture opens in the panel's
// viewer. «Сохранить в «Документы»»: a copy in the home folder's `Documents`. The gateway checks both
// (client/files.rs): which files open, who may have them. A work's file sheet (screens/ask-sheet.tsx) is the same file
// view: it opens a file as this part does and says the same «Открыто» and «Сохранено в «Документы» как «…»» (the hand
// check of 11.12, finding 23).

import { useEffect, useState } from 'preact/hooks';

import { ApiError, type FileKindView, liveHeaders, problemOf } from '../api';
import { tr } from '../i18n';
import { FileThumb } from '../kit/file-thumb';
import { Button, CardActions } from '../kit/parts';
import { useMediaSrc } from '../media/links';
import { openMedia } from '../media/viewer';
import { gw } from '../via';

/** A card's file as the part gives it. */
export interface CardFile {
    address: string;
    title?: string;
    size?: number;
}

/** The file as the gateway finds it now: its name and size, and whether «Открыть» hands it to this computer. */
interface FileFacts {
    name: string;
    size: number;
    open: boolean;
}

/** A file in «Документы» already is not offered a copy there. */
const DOCUMENTS = 'files/home/Documents/';

/** The pictures a file's thumbnail shows, as every browser draws them. */
const PICTURES = ['jpg', 'jpeg', 'png', 'webp', 'gif'];

type KindWord = keyof typeof tr.cards.fileKinds;

/** A file's kind in a word by its extension; the first five are documents, shown as a sheet with their extension. */
const KINDS: Array<[KindWord, string[]]> = [
    ['pdf', ['pdf']],
    ['table', ['xlsx', 'xls', 'csv', 'tsv', 'ods', 'numbers']],
    ['document', ['docx', 'doc', 'odt', 'rtf', 'pages']],
    ['text', ['txt', 'md']],
    ['slides', ['pptx', 'ppt', 'odp', 'key']],
    ['archive', ['zip', 'rar', '7z', 'tar', 'gz', 'tgz']],
    ['sound', ['mp3', 'wav', 'm4a', 'ogg', 'opus', 'flac', 'aac']],
    ['video', ['mp4', 'mov', 'mkv', 'webm', 'avi']],
];
const DOCUMENT_KINDS: KindWord[] = ['pdf', 'table', 'document', 'text', 'slides'];

const extensionOf = (name: string): string => /\.([^./]{1,8})$/.exec(name)?.[1].toLowerCase() ?? '';

function kindWordOf(name: string): KindWord {
    const extension = extensionOf(name);
    return KINDS.find(([, extensions]) => extensions.includes(extension))?.[0] ?? 'file';
}

/** As the chat sorts its files: a picture shows itself, a document a sheet with its kind, any other file a plain sheet. */
function kindOf(name: string): FileKindView {
    if (PICTURES.includes(extensionOf(name))) return 'picture';
    return DOCUMENT_KINDS.includes(kindWordOf(name)) ? 'document' : 'other';
}

/**
 * A call to the gateway, through the pass when the panel looks at another home's centre: the answer's `message`, an
 * `ApiError` with the gateway's words otherwise.
 */
async function ask<T>(method: 'GET' | 'POST', path: string, body?: unknown): Promise<T> {
    const response = await fetch(gw(path), {
        method,
        headers: { ...liveHeaders(), ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}) },
        body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    return ((await response.json()) as { message: T }).message;
}

/**
 * «Открыть» a file of the home's folders as a card's file opens: the computer's own program when the panel is on it, a
 * picture in the panel's viewer from afar. A document from afar cannot open: said in words.
 */
export async function openHomeFile(address: string, title?: string): Promise<void> {
    const facts = await ask<FileFacts>('GET', `/api/v1/cards/file?${new URLSearchParams({ address })}`);
    if (facts.open) {
        await ask('POST', '/api/v1/cards/file/open', { address });
        return;
    }
    if (kindOf(facts.name) !== 'picture') throw new Error(tr.cards.fileOpensHere);
    await openMedia([{ address, title }]);
}

/**
 * The part `file`: the file as a chip, its title above when it has its own, and its two buttons. `asker`: the app its
 * picture is asked for, none for the person (a card of the chat and of «Сейчас»).
 */
export function FilePart({ file, asker }: { file: CardFile; asker?: string }) {
    const name = file.address.split('/').pop() || file.address;
    const [facts, setFacts] = useState<FileFacts | null>(null);
    const [gone, setGone] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState<'open' | 'save' | null>(null);
    const [saved, setSaved] = useState<string | null>(null);
    const [opened, setOpened] = useState(false);
    useEffect(() => {
        let alive = true;
        setFacts(null);
        setGone(false);
        setProblem(null);
        setSaved(null);
        setOpened(false);
        ask<FileFacts>('GET', `/api/v1/cards/file?${new URLSearchParams({ address: file.address })}`)
            .then((found) => alive && setFacts(found))
            .catch((error) => {
                if (!alive) return;
                if (error instanceof ApiError && error.status === 404) setGone(true);
                else setProblem(problemOf(error));
            });
        return () => {
            alive = false;
        };
    }, [file.address]);
    const shownName = facts?.name ?? name;
    const kind = kindOf(shownName);
    const { src } = useMediaSrc(kind === 'picture' && !gone ? file.address : null, { app: asker, size: 160 });
    const open = (): void => {
        setProblem(null);
        if (!facts?.open) {
            // Not this computer, or a picture asked from afar: the panel's own viewer shows it.
            openMedia([{ address: file.address, title: file.title }], { app: asker }).catch((error: unknown) => setProblem(error instanceof Error ? error.message : problemOf(error)));
            return;
        }
        setBusy('open');
        ask('POST', '/api/v1/cards/file/open', { address: file.address })
            .then(() => setOpened(true))
            .catch((error: unknown) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    const save = (): void => {
        setProblem(null);
        setBusy('save');
        ask<{ address: string; name: string }>('POST', '/api/v1/cards/file/save', { address: file.address })
            .then((kept) => setSaved(kept.name))
            .catch((error: unknown) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    const opens = !!facts && (facts.open || kind === 'picture');
    const saves = !!facts && !saved && !file.address.startsWith(DOCUMENTS);
    const note = gone ? tr.cards.fileGone : kind === 'picture' ? undefined : tr.cards.fileKinds[kindWordOf(shownName)];
    return (
        <div class="k-cards-file">
            {file.title && file.title !== shownName && <p class="k-cards-file-title">{file.title}</p>}
            <FileThumb name={shownName} size={gone ? undefined : (facts?.size ?? file.size)} kind={kind} picture={src ?? undefined} note={note} />
            {(opens || saves) && (
                <CardActions>
                    {opens && (
                        <Button size="sm" busy={busy === 'open'} disabled={busy !== null} onClick={open}>
                            {tr.cards.open}
                        </Button>
                    )}
                    {saves && (
                        <Button size="sm" busy={busy === 'save'} disabled={busy !== null} onClick={save}>
                            {tr.cards.saveToDocuments}
                        </Button>
                    )}
                </CardActions>
            )}
            {(saved || opened) && (
                <p class="k-small" role="status">
                    {saved ? tr.cards.fileSaved(saved) : tr.cards.fileOpened}
                </p>
            )}
            {problem && (
                <p class="k-small k-cards-error" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}
