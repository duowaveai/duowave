// Files added at the chat's line (docs/plans/chat-attach.md, 3.1): each chat keeps its own chips until the message
// goes. A chip is a file going up to the gateway's holding place, or already held there. The cross removes it there
// too; sending takes the held ids into the message and leaves the files to the gateway, which places them.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, uploadTalkFile, type FileKindView, type HeldFile } from '../api';
import { tr } from '../i18n';
import { framesOf } from '../marks/kinds/shot';
import { gw } from '../via';
import { windowKey } from '../window-key';
import { goPlace } from './state';

/** At most this many files go with one message (the gateway says the same: brain `attach::MOST_FILES`). */
export const MOST_FILES = 5;

export interface Chip {
    key: number;
    name: string;
    size: number;
    kind: FileKindView;
    /** A local file's own address for its thumbnail; a dropped file has none and asks the gateway for one. */
    local?: string;
    /** How far the upload has gone, 0..1, while it runs. */
    part?: number;
    /** What the gateway holds; none while the upload runs. */
    held?: HeldFile;
    error?: string;
    /** The answer to «Отдать этот файл модели в облаке?» for a file of a closed home folder. */
    answer?: 'give' | 'keep';
    stop?: AbortController;
    /** The file itself, when it came from this browser: a phrase given up brings it back (`Taken.again`). */
    file?: File;
}

/** What a sent message carries: the ids, the ones given to a model in the cloud, and how the pending line shows them. */
export interface Taken {
    files: string[];
    given: string[];
    shown: { name: string; size: number; kind: FileKindView; local?: string; id: string }[];
    /** The files as they were added: the gateway holds one for one phrase, so the next phrase takes them up again. */
    again?: File[];
}

const chips = new Map<string, Chip[]>();
let next = 1;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

function set(place: string, list: Chip[]): void {
    chips.set(place, list);
    tell();
}

function list(place: string): Chip[] {
    return chips.get(place) ?? [];
}

/** The kind by the name, as the gateway names it (apps `client::attach::kind_of`): for the thumbnail before it answers. */
export function kindByName(name: string): FileKindView {
    const extension = /\.([^./]+)$/.exec(name)?.[1]?.toLowerCase() ?? '';
    if (['jpg', 'jpeg', 'png', 'gif', 'webp', 'heic', 'heif', 'bmp', 'tif', 'tiff', 'svg'].includes(extension)) return 'picture';
    if (['txt', 'md', 'markdown', 'csv', 'tsv', 'json', 'rtf', 'docx', 'xlsx', 'pdf', 'xls', 'doc', 'odt', 'pages', 'numbers', 'log'].includes(extension))
        return 'document';
    return 'other';
}

function change(place: string, key: number, apply: (chip: Chip) => Chip): void {
    set(
        place,
        list(place).map((chip) => (chip.key === key ? apply(chip) : chip)),
    );
}

/** Files from the browser's window, a paste or a drop. Returns the line's note when a sixth file was not added. */
export function addFiles(place: string, files: File[]): string | null {
    let note: string | null = null;
    const room = MOST_FILES - list(place).length;
    if (files.length > room) note = tr.chat.mostFiles(MOST_FILES);
    const added: Chip[] = [];
    for (const file of files.slice(0, Math.max(room, 0))) {
        const kind = kindByName(file.name);
        added.push({
            key: next++,
            name: file.name,
            size: file.size,
            kind,
            local: kind === 'picture' ? URL.createObjectURL(file) : undefined,
            part: 0,
            stop: new AbortController(),
            file,
        });
        upload(place, added[added.length - 1], file);
    }
    if (added.length > 0) set(place, [...list(place), ...added]);
    return note;
}

function upload(place: string, chip: Chip, file: File): void {
    uploadTalkFile(file, (part) => change(place, chip.key, (known) => ({ ...known, part })), chip.stop?.signal)
        .then((held) => framed(held, file))
        .then((held) => change(place, chip.key, (known) => ({ ...known, part: undefined, stop: undefined, held, kind: held.kind })))
        .catch((error) => {
            if (chip.stop?.signal.aborted) return;
            change(place, chip.key, (known) => ({ ...known, part: undefined, stop: undefined, error: problemOf(error) }));
        });
}

/** The frames of a film are made in this time, or it goes without the rest of them. */
const FRAMES_MS = 20_000;

/**
 * A film the hub has no way to cut (Windows or Linux with no ffmpeg) is cut here before it goes, so a model that sees
 * gets the same frames of it (docs/plans/chat-attach.md, section 9). Whatever fails, the film goes.
 */
async function framed(held: HeldFile, file?: File): Promise<HeldFile> {
    if (!held.frames?.length || !(file || held.film)) return held;
    const over = new AbortController();
    const timer = window.setTimeout(() => over.abort(), FRAMES_MS);
    const src = file ? URL.createObjectURL(file) : gw(held.film!);
    const given: Promise<unknown>[] = [];
    try {
        await framesOf(src, held.frames, (at, shot) => given.push(api.giveFrame(held.id, at, shot).catch(() => undefined)), over.signal);
        await Promise.all(given);
    } catch {
        // The model is told that it did not see the film.
    } finally {
        window.clearTimeout(timer);
        if (file) URL.revokeObjectURL(src);
    }
    return held;
}

/** Among the ids of `talk.dropped`: the hub's disk had no room for some of the files (brain `Chat::dropped`). */
const NO_ROOM = 'no-room';

/** Files the gateway already holds: dropped on the app's window (`talk.dropped`). */
export async function addDropped(place: string, ids: string[]): Promise<string | null> {
    const named = ids.filter((id) => id !== NO_ROOM);
    return addHeld(place, named.length > 0 ? await api.heldFiles(named) : [], named.length < ids.length);
}

/** Whether the system's own window picks files here: known before the press, asked once. */
let picks: Promise<void> | null = null;
let systemPicks = false;
let picking = false;

/** The «+» will be pressed: the browser lets its window open only within the press itself, so this is asked before. */
export function readyToPick(): void {
    if (!windowKey()) return;
    picks ??= api.filesRoom().then(
        (room) => void (systemPicks = room.pick),
        () => void (picks = null),
    );
}

/**
 * The «+»: in the app's window on the hub's own computer the system's window opens and the files are taken by their
 * paths, of any size and with no upload. Elsewhere `browser` opens the browser's.
 */
export async function pickFiles(place: string, browser: () => void): Promise<string | null> {
    if (!systemPicks) {
        browser();
        return null;
    }
    // One window at a time: a second press while it stands does nothing.
    if (picking) return null;
    picking = true;
    try {
        const { held, noRoom } = await api.pickFiles();
        return addHeld(place, held, noRoom);
    } finally {
        picking = false;
    }
}

function addHeld(place: string, held: HeldFile[], noRoom: boolean): string | null {
    const room = MOST_FILES - list(place).length;
    const kept = held.slice(0, Math.max(room, 0));
    for (const extra of held.slice(kept.length)) api.forgetHeldFile(extra.id).catch(() => undefined);
    const taken: Chip[] = kept.map((file) => ({ key: next++, name: file.name, size: file.size, kind: file.kind, held: file, part: file.frames?.length ? 1 : undefined }));
    if (taken.length > 0) set(place, [...list(place), ...taken]);
    for (const chip of taken.filter((chip) => chip.part !== undefined)) void framed(chip.held!).then(() => change(place, chip.key, (known) => ({ ...known, part: undefined })));
    if (held.length > kept.length) return tr.chat.mostFiles(MOST_FILES);
    return noRoom ? tr.chat.noRoomForFile : null;
}

function letGo(chip: Chip): void {
    if (chip.local) URL.revokeObjectURL(chip.local);
}

/** The chip's cross: the upload stops, or the gateway forgets the file. */
export function removeChip(place: string, key: number): void {
    const chip = list(place).find((known) => known.key === key);
    if (!chip) return;
    chip.stop?.abort();
    if (chip.held) api.forgetHeldFile(chip.held.id).catch(() => undefined);
    letGo(chip);
    set(
        place,
        list(place).filter((known) => known.key !== key),
    );
}

/** «Да» or «Не отдавать» on a chip of a closed home folder. */
export function answerChip(place: string, key: number, give: boolean): void {
    change(place, key, (chip) => ({ ...chip, answer: give ? 'give' : 'keep' }));
}

/** Whether a chip still waits: its upload runs, or its question is not answered. */
export const waiting = (chip: Chip) => chip.part !== undefined || (!!chip.held?.ask && !chip.answer);

/** Whether the line may send now: every chip is held (or failed), every question answered. */
export function chipsReady(place: string): boolean {
    return !list(place).some(waiting);
}

/** The files that would go now, and those of them given to a model in the cloud. */
export function heldFiles(place: string): Pick<Taken, 'files' | 'given'> {
    const held = list(place).filter((chip) => chip.held);
    return { files: held.map((chip) => chip.held!.id), given: held.filter((chip) => chip.answer === 'give').map((chip) => chip.held!.id) };
}

/** Sending: the held files go with the message, the failed ones are dropped, the chips leave the line. */
export function takeChips(place: string): Taken {
    const held = list(place).filter((chip) => chip.held);
    const going = heldFiles(place);
    for (const chip of list(place)) if (!chip.held) letGo(chip);
    chips.delete(place);
    tell();
    return {
        ...going,
        shown: held.map((chip) => ({ name: chip.name, size: chip.size, kind: chip.kind, local: chip.local, id: chip.held!.id })),
        again: held.flatMap((chip) => (chip.file ? [chip.file] : [])),
    };
}

/** A sent message's local thumbnails are let go once the gateway's line takes its place. */
export function letGoShown(taken: Taken['shown']): void {
    for (const file of taken) if (file.local) URL.revokeObjectURL(file.local);
}

/** This chat's chips, kept fresh. */
export function useChips(place: string): Chip[] {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((tick) => tick + 1);
        listeners.add(listener);
        return () => {
            listeners.delete(listener);
        };
    }, []);
    return list(place);
}

// ─── Dropped on the app's window ────────────────────────────

/** The lines that take dropped files (screens/chat.tsx `TalkLine`, screens/give-task.tsx), the one used last at the end. */
const lines: ((ids: string[]) => void)[] = [];
/** Files dropped while no line stood: the general chat opens and its line takes them. */
let waitingDrop: string[] = [];

/** This line takes the files from now on, with what was dropped before it stood; returns the way to leave. */
export function onDropped(take: (ids: string[]) => void): () => void {
    lines.push(take);
    if (waitingDrop.length > 0) {
        const ids = waitingDrop;
        waitingDrop = [];
        take(ids);
    }
    return () => {
        lines.splice(lines.indexOf(take), 1);
    };
}

/**
 * The desktop app's window took files (`talk.dropped`, subject: the held ids): the chat that is open shows them as
 * chips; with no chat open, the general chat opens with them.
 */
export function noteDropped(name: string, subject?: string): void {
    if (name !== 'talk.dropped' || !subject) return;
    const ids = subject.split(',').filter(Boolean);
    if (ids.length === 0) return;
    const line = lines[lines.length - 1];
    if (line) return line(ids);
    waitingDrop = [...waitingDrop, ...ids];
    goPlace('chat');
}
