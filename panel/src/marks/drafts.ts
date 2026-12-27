// What is gathered and not sent (docs/plans/file-marks.md, section 2). It stays on this device, by the talk it will go
// to: a closed window or a restart loses nothing. The small pictures are held in memory alone and are made anew by the
// thing itself (kinds/shot.ts).

import { useEffect, useState } from 'preact/hooks';

import type { Draft, MarkPlace } from './model';

const KEY = 'duowave.marks';
/** A list nobody came back to goes after this long. */
const STAYS_MS = 60 * 24 * 60 * 60_000;

/** By the talk they go to: a task's id, else a chat's (`talkOf`). */
let lists: Record<string, Draft[]> = read();
const shots = new Map<string, Blob>();
const listeners = new Set<() => void>();
let made = 0;

/** Where the marks of a thing gather: those of one task go in one message, and so do those of a chat outside a task. */
export const talkOf = (at: { task?: string; thread?: string }): string => at.task ?? `chat:${at.thread ?? 'main'}`;

function read(): Record<string, Draft[]> {
    try {
        const kept = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Record<string, Draft[]>;
        const fresh = Date.now() - STAYS_MS;
        const good = (draft: Draft) => typeof draft?.key === 'string' && typeof draft.words === 'string' && draft.at > fresh;
        return Object.fromEntries(
            Object.entries(kept)
                .map(([talk, list]) => [talk, Array.isArray(list) ? list.filter(good) : []] as const)
                .filter(([, list]) => list.length > 0),
        );
    } catch {
        return {};
    }
}

function put(talk: string, list: Draft[]): void {
    const { [talk]: _, ...others } = lists;
    lists = list.length > 0 ? { ...others, [talk]: list } : others;
    try {
        localStorage.setItem(KEY, JSON.stringify(lists));
    } catch {
        // No room or no storage: the list is whole while the window is open.
    }
    for (const listener of [...listeners]) listener();
}

const list = (talk: string): Draft[] => lists[talk] ?? [];

/** A talk's list as it is at this moment: right after a mark was added, before the screen is drawn anew. */
export const draftsOf = list;

export function addDraft(talk: string, draft: Omit<Draft, 'key' | 'at'>, shot?: Blob | null): Draft {
    const whole: Draft = { ...draft, key: `d${Date.now().toString(36)}${(made++).toString(36)}`, at: Date.now() };
    if (shot) shots.set(whole.key, shot);
    // One answer to a question: the later one.
    put(talk, [...list(talk).filter((known) => draft.answer === undefined || known.answer !== draft.answer || known.result !== draft.result), whole]);
    return whole;
}

export function changeDraft(talk: string, key: string, change: Partial<Pick<Draft, 'words' | 'place' | 'version'>>): void {
    put(
        talk,
        list(talk).map((draft) => (draft.key === key ? { ...draft, ...change } : draft)),
    );
}

export function dropDraft(talk: string, key: string): void {
    shots.delete(key);
    put(
        talk,
        list(talk).filter((draft) => draft.key !== key),
    );
}

/** These leave to be sent: one that came into the list meanwhile stays. */
export function takeDrafts(talk: string, keys: string[]): void {
    put(
        talk,
        list(talk).filter((draft) => !keys.includes(draft.key)),
    );
}

/** Nothing was sent after all: it is as it was, before what was gathered since. */
export function giveBack(talk: string, drafts: Draft[]): void {
    const known = new Set(list(talk).map((draft) => draft.key));
    put(talk, [...drafts.filter((draft) => !known.has(draft.key)), ...list(talk)]);
}

/** A talk's list, kept fresh. */
export function useDrafts(talk: string): Draft[] {
    const [, draw] = useState(0);
    useEffect(() => {
        const listener = () => draw((count) => count + 1);
        listeners.add(listener);
        return () => void listeners.delete(listener);
    }, []);
    return list(talk);
}

// ─── Small pictures ──────────────────────────────────────────

export const shotOf = (key: string): Blob | undefined => shots.get(key);

export function keepShot(key: string, shot: Blob): void {
    shots.set(key, shot);
    for (const listener of [...listeners]) listener();
}

/** Of what was sent: the bubble needed them until the hub's own came. */
export const letGoShots = (drafts: Draft[]): void => drafts.forEach((draft) => shots.delete(draft.key));

/** Which places of this thing have no small picture yet: `read` makes one of what is on the screen. */
export function missingShots(drafts: Draft[], result: string, version: number, has: (place: MarkPlace) => boolean): Draft[] {
    return drafts.filter((draft) => draft.result === result && draft.version === version && !!draft.place && has(draft.place) && !shots.has(draft.key));
}
