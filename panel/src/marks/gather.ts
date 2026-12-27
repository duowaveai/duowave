// Marking one opened thing: what is shown, what is looked at, what the words of the line become. The screen gives the
// thing, the marks it had and the talk they go to, and draws the rest by what comes back.

import { useEffect, useMemo, useRef, useState } from 'preact/hooks';

import { addDraft, changeDraft, dropDraft, keepShot, missingShots, useDrafts } from './drafts';
import { newSeconds, type Layer } from './kinds/layer';
import { keyOf, noRoom, numbered, openQuestions, standing, type Draft, type MarkOfResult, type MarkPlace, type Shown } from './model';

/** The thing on the screen. */
export interface Marked {
    result: string;
    version: number;
    title: string;
    /** How it opens: `film`, `picture`, `page`, `table`… */
    look: string;
}

/** These have seconds: words with no place are about the one it stands at. */
const timed = (look: string): boolean => look === 'film' || look === 'sound';
/** These show no places of their own: words are about all of it. */
const PLACED = ['film', 'sound', 'picture', 'first', 'pdf', 'page', 'text', 'markdown', 'document', 'message', 'table'];

export interface Marking {
    on: boolean;
    start: () => void;
    stop: () => void;
    layer: Layer;
    /** What waits, with the numbers they will get: of this thing and of the others of the same talk. */
    drafts: Array<{ n: number; draft: Draft }>;
    /** One that waits and is looked at: its words stand in the line. */
    draft?: { n: number; draft: Draft };
    /** One that was sent and is looked at. */
    mark?: MarkOfResult;
    look: (key: string | null) => void;
    drop: (draft: Draft) => void;
    /** The place being shown, and whether the words are about all of it. */
    place?: MarkPlace;
    whole: boolean;
    /** The second or all of a film; the spot is taken back. */
    turn: () => void;
    /** The place shown is taken back. */
    unpick: () => void;
    timed: boolean;
    /** Whether its places can be shown at all. */
    placed: boolean;
    /** Words of the line become a mark; what stops it, if something does. */
    take: (words: string) => 'many' | 'long' | 'all' | null;
    /** The first letter: a film stops at its second. */
    typing: () => void;
    /** An answer to the question looked at. */
    answer: (mark: MarkOfResult, words: string) => { ready: boolean };
}

export function useMarking({ thing, sent, next, talk, asked, go }: { thing: Marked; sent: MarkOfResult[]; next: number; talk: string; asked: { on?: boolean; key?: string }; go: (version: number) => void }): Marking {
    const { result, version, title, look } = thing;
    const [on, setOn] = useState(!!asked.on);
    const [looked, setLooked] = useState<{ key: string | null; times: number }>({ key: asked.key ?? null, times: 0 });
    const [ghost, setGhost] = useState<{ place: MarkPlace; shot?: Promise<Blob | null> } | null>(null);
    const [whole, setWhole] = useState(false);
    const list = useDrafts(talk);
    const seconds = useMemo(newSeconds, [result, version]);
    const drafts = numbered(list, next);
    const draft = drafts.find((one) => one.draft.key === looked.key);
    const mark = sent.find((one) => keyOf(one.line, one.n) === looked.key);
    const at = useRef(version);
    // A place shown belongs to the version it was shown in.
    useEffect(() => {
        if (at.current === version) return;
        at.current = version;
        setGhost(null);
    }, [version]);
    // Opened at a mark by an address: also once more, at another one.
    useEffect(() => {
        if (asked.key) setLooked((now) => ({ key: asked.key!, times: now.times + 1 }));
        if (asked.on) setOn(true);
    }, [asked.key, asked.on]);
    const clear = () => {
        setGhost(null);
        setWhole(false);
    };
    const see = (key: string | null) => {
        clear();
        setLooked((now) => ({ key, times: now.times + 1 }));
        const waits = list.find((one) => one.key === key);
        if (waits) setOn(true);
        if (waits?.result === result && waits.version !== version) go(waits.version);
    };
    const shown: Shown[] = [
        ...standing(sent, version, looked.key),
        ...drafts.filter((one) => one.draft.result === result && one.draft.version === version && one.draft.answer === undefined).map((one) => ({ key: one.draft.key, n: one.n, place: one.draft.place, words: one.draft.words, draft: true })),
    ];
    const add = (more: Pick<Draft, 'words' | 'place' | 'answer'>, shot?: Promise<Blob | null>) => {
        const made = addDraft(talk, { result, version, title, look, next, ...more });
        void shot?.then((picture) => picture && keepShot(made.key, picture));
    };
    const pick: Layer['pick'] = (place, shot) => {
        setWhole(false);
        setGhost({ place, shot });
        // The place of one that is changed is shown anew; anything else begins a new one.
        if (!draft || draft.draft.answer !== undefined) setLooked((now) => ({ key: null, times: now.times }));
    };
    return {
        on,
        start: () => {
            clear();
            setOn(true);
        },
        stop: () => {
            clear();
            setOn(false);
            if (draft) setLooked((now) => ({ key: null, times: now.times }));
        },
        layer: {
            on,
            shown,
            now: looked.key,
            looked: looked.times,
            ghost: ghost?.place,
            pick,
            press: see,
            bare: (has) => missingShots(list, result, version, has),
            give: keepShot,
            seconds,
        },
        drafts,
        draft,
        mark,
        look: see,
        drop: (gone) => {
            dropDraft(talk, gone.key);
            if (gone.key === looked.key) see(null);
        },
        place: ghost?.place,
        whole,
        turn: () => {
            setGhost(null);
            if (timed(look)) setWhole(!whole);
        },
        unpick: () => setGhost(null),
        timed: timed(look),
        placed: PLACED.includes(look),
        take: (words) => {
            const problem = noRoom(list, words, draft?.draft.key);
            if (problem) return problem;
            if (draft) {
                changeDraft(talk, draft.draft.key, { words, ...(ghost ? { place: ghost.place, version } : {}) });
                void ghost?.shot?.then((picture) => picture && keepShot(draft.draft.key, picture));
                see(null);
                return null;
            }
            const stopped = !ghost && !whole ? seconds.stop?.() : undefined;
            add({ words, place: ghost?.place ?? stopped?.place }, ghost?.shot ?? stopped?.shot);
            see(null);
            return null;
        },
        typing: () => {
            if (!on || ghost || whole || draft) return;
            const stopped = seconds.stop?.();
            if (stopped) setGhost(stopped);
        },
        answer: (question, words) => {
            addDraft(talk, { result, version, title, look, next, words, answer: question.n });
            const others = list.some((one) => one.answer === undefined);
            const left = openQuestions(
                sent.filter((one) => one.n !== question.n),
                list,
            );
            if (left.length > 0) see(keyOf(left[0].line, left[0].n));
            else see(null);
            return { ready: !others && left.length === 0 };
        },
    };
}
